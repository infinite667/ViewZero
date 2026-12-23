// The cache of the web engine makes the first pages after a start fast, but it holds pages and
// addresses that anyone could read. So between two starts it is one encrypted file. The first
// window opens it in the background, long before most people have typed an address.
use super::*;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
const FOLDERS: [&str; 2] = ["Cache", "Code Cache"];
// A larger one would take longer than it saves. The engine is told to stay below this.
pub const MOST: u64 = 128 << 20;
fn place(engine: &Path) -> PathBuf {
    engine.join("cache.sealed")
}
fn wipe(data: &Path) {
    for f in FOLDERS {
        let _ = fs::remove_dir_all(data.join(f));
    }
}
fn list(folder: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in fs::read_dir(folder)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            list(&e.path(), out)?;
        } else {
            out.push(e.path());
        }
    }
    Ok(())
}
// Every part is one file. Its number is protected too, so parts cannot be left out or moved.
fn save(engine: &Path, data: &Path, key: &cipher::Key) -> Option<()> {
    let mut files = vec![];
    for f in FOLDERS {
        if data.join(f).exists() {
            list(&data.join(f), &mut files).ok()?;
        }
    }
    let total: u64 = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    if files.is_empty() || total > MOST * 2 {
        return None;
    }
    let temp = engine.join("cache.new");
    let write = || -> Option<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(&temp).ok()?);
        let mut put = |n: u64, plain: &[u8]| -> Option<()> {
            let part = cipher::seal(key, &n.to_le_bytes(), plain)?;
            out.write_all(&(part.len() as u64).to_le_bytes()).ok()?;
            out.write_all(&part).ok()
        };
        let mut plain = zeroize::Zeroizing::new(vec![]);
        for (n, file) in files.iter().enumerate() {
            let name = file.strip_prefix(data).ok()?.to_str()?;
            plain.clear();
            plain.extend((name.len() as u32).to_le_bytes());
            plain.extend(name.as_bytes());
            fs::File::open(file).ok()?.read_to_end(&mut plain).ok()?;
            put(n as u64, &plain)?;
        }
        // An empty part is the end.
        put(files.len() as u64, b"")?;
        out.flush().ok()
    };
    if write().is_none() || fs::rename(&temp, place(engine)).is_err() {
        let _ = fs::remove_file(&temp);
        return None;
    }
    Some(())
}
fn load(engine: &Path, data: &Path, key: &cipher::Key) -> Option<()> {
    let mut file = std::io::BufReader::with_capacity(1 << 20, fs::File::open(place(engine)).ok()?);
    let mut made = std::collections::HashSet::new();
    for n in 0u64.. {
        let mut size = [0u8; 8];
        file.read_exact(&mut size).ok()?;
        let size = u64::from_le_bytes(size);
        if size > MOST * 2 {
            return None;
        }
        let mut part = vec![0u8; size as usize];
        file.read_exact(&mut part).ok()?;
        let plain = cipher::unseal(key, &n.to_le_bytes(), &part)?;
        if plain.is_empty() {
            return Some(());
        }
        let (len, rest) = plain.split_at_checked(4)?;
        let (name, body) = rest.split_at_checked(u32::from_le_bytes(len.try_into().ok()?) as usize)?;
        let name = Path::new(std::str::from_utf8(name).ok()?);
        if !name.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            return None;
        }
        let to = data.join(name);
        let folder = to.parent()?;
        if made.insert(folder.to_owned()) {
            fs::create_dir_all(folder).ok()?;
        }
        fs::write(&to, body).ok()?;
    }
    None
}
fn close(engine: &Path, data: &Path, key: Option<cipher::Key>) {
    if key.and_then(|k| save(engine, data, &k)).is_none() {
        let _ = fs::remove_file(place(engine));
    }
    // Without the encrypted copy the next start is slower, but nothing stays readable.
    wipe(data);
}
fn open(engine: &Path, data: &Path, key: Option<cipher::Key>) {
    if !place(engine).exists() {
        // After a crash the cache is still here, and good.
        return;
    }
    // What lies beside a complete copy is a rest of an interrupted start or end.
    wipe(data);
    if key.and_then(|k| load(engine, data, &k)).is_none() {
        wipe(data);
    }
    let _ = fs::remove_file(place(engine));
}

type Work = std::thread::JoinHandle<()>;
thread_local! {static OPENING: Cell<Option<Work>> = const { Cell::new(None) };}
fn turn() -> vault::Turn {
    vault::Turn::take(windows::core::w!("Local\\ViewZeroCache"))
}
// Call this when the window of this program is marked as one of the profile.
pub fn begin() {
    let profiles::Me::One(id) = profiles::me() else { return };
    if profiles::opened(id) {
        return;
    }
    let engine = profiles::folder().join("WebView2");
    OPENING.set(Some(std::thread::spawn(move || {
        let _turn = turn();
        open(&engine, &traces::data(&engine), store::file_key());
    })));
}
// The engine must not start before this is done.
pub fn wait() {
    if let Some(work) = OPENING.take() {
        let _ = work.join();
    }
}
// The engine has ended, and no window of this profile is left.
pub fn end(engine: &Path, data: &Path) {
    let _turn = turn();
    close(engine, data, store::file_key());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "writes 128 MB"]
    fn a_full_cache_opens_quickly() {
        let engine = std::env::temp_dir().join(format!("vz-full-{}", std::process::id()));
        let data = engine.join("Default");
        fs::create_dir_all(data.join("Cache")).unwrap();
        for i in 0..1000 {
            fs::write(data.join(format!("Cache/f_{i:06}")), vec![i as u8; 128 << 10]).unwrap();
        }
        let key = || Some(zeroize::Zeroizing::new([7u8; 32]));
        let begin = std::time::Instant::now();
        close(&engine, &data, key());
        println!("speed: sealed in {:?}", begin.elapsed());
        let begin = std::time::Instant::now();
        open(&engine, &data, key());
        println!("speed: opened in {:?}", begin.elapsed());
        assert_eq!(fs::read_dir(data.join("Cache")).unwrap().count(), 1000);
        fs::remove_dir_all(engine).unwrap();
    }
    #[test]
    fn keeps_the_cache_unreadable() {
        let engine = std::env::temp_dir().join(format!("vz-cache-{}", std::process::id()));
        let data = engine.join("Default");
        let key = || Some(zeroize::Zeroizing::new([7u8; 32]));
        let fill = || {
            for (name, text) in [("Cache/Cache_Data/data_1", "https://secret.example/"), ("Cache/empty", ""), ("Code Cache/js/ab_0", "secret")] {
                let f = data.join(name);
                fs::create_dir_all(f.parent().unwrap()).unwrap();
                fs::write(f, text).unwrap();
            }
        };
        let sealed = || fs::read(place(&engine)).unwrap();
        fill();
        close(&engine, &data, key());
        assert!(!data.join("Cache").exists() && !data.join("Code Cache").exists());
        assert!(!sealed().windows(6).any(|w| w == b"secret") && !sealed().windows(5).any(|w| w == b"Cache"));
        let good = sealed();
        open(&engine, &data, key());
        assert_eq!(fs::read(data.join("Cache/Cache_Data/data_1")).unwrap(), b"https://secret.example/");
        assert_eq!(fs::read(data.join("Code Cache/js/ab_0")).unwrap(), b"secret");
        assert!(data.join("Cache/empty").exists() && !place(&engine).exists());
        // A changed or cut file, or another key, gives an empty cache and not a broken one.
        let mut bad = good.clone();
        bad[60] ^= 1;
        for (file, k) in [(bad, key()), (good[..good.len() - 40].to_vec(), key()), (good, Some(zeroize::Zeroizing::new([8u8; 32])))] {
            fs::write(place(&engine), file).unwrap();
            open(&engine, &data, k);
            assert!(!data.join("Cache").exists() && !data.join("Code Cache").exists() && !place(&engine).exists());
        }
        // Without a key nothing is kept.
        fill();
        close(&engine, &data, None);
        assert!(!data.join("Cache").exists() && !place(&engine).exists());
        fs::remove_dir_all(engine).unwrap();
    }
}
