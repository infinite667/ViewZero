// Many files in one encrypted file. ViewZero keeps the cache of the web engine this way between
// two starts, on Windows and on Linux.
#[cfg(windows)]
use crate::platform::cipher::{seal, unseal, Key};
#[cfg(target_os = "linux")]
use crate::platform::vault::store::Key;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "linux")]
fn seal(key: &Key, about: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    crate::platform::vault::store::seal(key, about, data).ok()
}
#[cfg(target_os = "linux")]
fn unseal(key: &Key, about: &[u8], data: &[u8]) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    crate::platform::vault::store::unseal(key, about, data).ok()
}
pub fn list(folder: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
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
pub fn save(place: &Path, root: &Path, files: &[PathBuf], key: &Key) -> Option<()> {
    let temp = place.with_extension("new");
    let write = || -> Option<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(&temp).ok()?);
        let mut put = |n: u64, plain: &[u8]| -> Option<()> {
            let part = seal(key, &n.to_le_bytes(), plain)?;
            out.write_all(&(part.len() as u64).to_le_bytes()).ok()?;
            out.write_all(&part).ok()
        };
        let mut plain = zeroize::Zeroizing::new(vec![]);
        for (n, file) in files.iter().enumerate() {
            let name = file.strip_prefix(root).ok()?.to_str()?;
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
    if write().is_none() || fs::rename(&temp, place).is_err() {
        let _ = fs::remove_file(&temp);
        return None;
    }
    Some(())
}
pub fn load(place: &Path, root: &Path, key: &Key, most: u64) -> Option<()> {
    let mut file = std::io::BufReader::with_capacity(1 << 20, fs::File::open(place).ok()?);
    let mut made = std::collections::HashSet::new();
    for n in 0u64.. {
        let mut size = [0u8; 8];
        file.read_exact(&mut size).ok()?;
        let size = u64::from_le_bytes(size);
        if size > most {
            return None;
        }
        let mut part = vec![0u8; size as usize];
        file.read_exact(&mut part).ok()?;
        let plain = unseal(key, &n.to_le_bytes(), &part)?;
        if plain.is_empty() {
            return Some(());
        }
        let (len, rest) = plain.split_at_checked(4)?;
        let (name, body) = rest.split_at_checked(u32::from_le_bytes(len.try_into().ok()?) as usize)?;
        let name = Path::new(std::str::from_utf8(name).ok()?);
        if !name.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        let to = root.join(name);
        let folder = to.parent()?;
        if made.insert(folder.to_owned()) {
            fs::create_dir_all(folder).ok()?;
        }
        fs::write(&to, body).ok()?;
    }
    None
}
