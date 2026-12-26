// Between two starts, the cache and the cookies of the web engine are encrypted files. The cache
// holds pages and addresses, and the cookies hold the sign-ins. The first window of a profile opens
// them before the engine starts. After the last one has closed, a small helper encrypts them again,
// because the engine still writes for a moment.
use super::*;
use crate::sealed;
use std::{fs, os::unix::process::CommandExt, path::{Path, PathBuf}, time::{Duration, Instant}};
use vault::store::{seal, unseal, Key};
const HELPER: &str = "--seal";
// The newest part of a larger cache is kept, so that a start never takes long.
const MOST: u64 = 64 << 20;
const COOKIES: &[u8] = b"cookies.sqlite";

// Where the engine keeps its things, and where the encrypted copies are.
#[derive(Clone)]
struct Places {
    cache: PathBuf,
    data: PathBuf,
}
impl Places {
    fn here() -> Self {
        let cache = PathBuf::from(unsafe { string(g_get_user_cache_dir()) }).join("viewzero");
        Self { cache, data: files::path("") }
    }
    fn pages(&self) -> PathBuf {
        self.cache.join("WebKitCache")
    }
    fn sealed(&self) -> PathBuf {
        self.cache.join("cache.sealed")
    }
    fn cookies(&self) -> PathBuf {
        self.data.join("cookies.sqlite")
    }
    fn sealed_cookies(&self) -> PathBuf {
        self.data.join("cookies.sealed")
    }
}
fn newest(folder: &Path, most: u64) -> Vec<PathBuf> {
    let mut all = vec![];
    let _ = sealed::list(folder, &mut all);
    // The blobs are second names of files that are in the list already.
    let mut all: Vec<_> = all
        .into_iter()
        .filter(|f| !f.components().any(|c| c.as_os_str() == "Blobs"))
        .filter_map(|f| f.metadata().ok().map(|m| (f, m)))
        .collect();
    // The engine cannot read anything without its small "salt" file.
    all.sort_by_key(|(f, m)| (!f.ends_with("salt"), std::cmp::Reverse(m.modified().ok())));
    let mut total = 0;
    all.into_iter()
        .take_while(|(_, m)| {
            total += m.len();
            total <= most
        })
        .map(|(f, _)| f)
        .collect()
}
fn close(p: &Places, key: Option<&Key>) {
    let files = newest(&p.pages(), MOST);
    let kept = !files.is_empty() && key.and_then(|k| sealed::save(&p.sealed(), &p.cache, &files, k)).is_some();
    if !kept {
        let _ = fs::remove_file(p.sealed());
    }
    // Without the encrypted copy the next start is slower, but nothing stays readable.
    let _ = fs::remove_dir_all(p.pages());
    // Nobody may lose a sign-in, so the cookies stay as they are unless the copy is complete.
    // A second file beside them means that the engine was stopped while it was writing.
    let writing = ["-journal", "-wal"].iter().any(|end| p.data.join(format!("cookies.sqlite{end}")).exists());
    if p.sealed_cookies().exists() || writing {
        return;
    }
    let done = key.zip(fs::read(p.cookies()).ok()).and_then(|(k, plain)| {
        let sealed = seal(k, COOKIES, &zeroize::Zeroizing::new(plain)).ok()?;
        vault::store::put(&p.sealed_cookies(), &sealed).ok()
    });
    if done.is_some() {
        let _ = fs::remove_file(p.cookies());
    }
}
fn open(p: &Places, key: Option<&Key>) {
    // Without an encrypted copy, a crash left the cache as it was, and that is good. What lies
    // beside a complete copy is a rest of an interrupted start or end.
    if p.sealed().exists() {
        let _ = fs::remove_dir_all(p.pages());
        if key.and_then(|k| sealed::load(&p.sealed(), &p.cache, k, MOST * 2)).is_none() {
            let _ = fs::remove_dir_all(p.pages());
        }
        let _ = fs::remove_file(p.sealed());
    }
    // While the keyring is locked, the copy waits for a start with the key.
    let (Ok(sealed), Some(k)) = (fs::read(p.sealed_cookies()), key) else { return };
    match unseal(k, COOKIES, &sealed) {
        Ok(plain) => {
            if vault::store::put(&p.cookies(), &plain).is_ok() {
                let _ = fs::remove_file(p.sealed_cookies());
            }
        }
        // Damaged, or from a key that is gone. It can never be read again.
        Err(_) => {
            let _ = fs::remove_file(p.sealed_cookies());
        }
    }
}

// ---- The turn. Every window of a profile holds the lock together with the others.
fn lock(p: &Places) -> Option<fs::File> {
    let _ = fs::create_dir_all(&p.cache);
    fs::File::create(p.data.join("engine.lock")).ok()
}
fn enter(p: &Places, key: impl Fn() -> Option<&'static Key>) -> Option<fs::File> {
    let lock = lock(p)?;
    loop {
        if lock.try_lock().is_ok() {
            open(p, key());
            let _ = lock.unlock();
            lock.lock_shared().ok()?;
            return Some(lock);
        }
        // Another window opens the files, or the helper of the last one still encrypts them.
        lock.lock_shared().ok()?;
        if !p.sealed().exists() && (!p.sealed_cookies().exists() || p.cookies().exists()) {
            return Some(lock);
        }
        let _ = lock.unlock();
        std::thread::sleep(Duration::from_millis(5));
    }
}
type Work = std::thread::JoinHandle<Option<fs::File>>;
thread_local! {
    static OPENING: Cell<Option<Work>> = const { Cell::new(None) };
    static HELD: Cell<Option<fs::File>> = const { Cell::new(None) };
}
pub fn begin() {
    if !private() {
        let places = Places::here();
        OPENING.set(Some(std::thread::spawn(move || enter(&places, files::key))));
    }
}
// The engine must not start before this is done.
pub fn wait() {
    if let Some(work) = OPENING.take() {
        HELD.set(work.join().ok().flatten());
    }
}
// The programs of the engine that this window started.
fn children() -> Vec<String> {
    let me = std::process::id().to_string();
    let parent = |id: &str| {
        let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        text.rsplit_once(')')?.1.split_whitespace().nth(1).map(str::to_owned)
    };
    // Another helper of ViewZero may work for a while, and does not write there.
    let ours = |id: &str| fs::read_link(format!("/proc/{id}/exe")).ok() == std::env::current_exe().ok();
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|e| e.file_name().into_string().ok()).filter(|id| parent(id).as_ref() == Some(&me) && !ours(id)).collect()
}
// After the last window has closed. The helper waits until this program and its engine are gone.
pub fn end() {
    wait();
    if private() || HELD.take().is_none() {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    let mut helper = std::process::Command::new(me);
    helper.arg(HELPER).arg(std::process::id().to_string()).args(children());
    // In a group of its own, so that closing a terminal does not stop it.
    helper.process_group(0).current_dir("/");
    let _ = helper.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}
pub fn helper() -> bool {
    std::env::args_os().nth(1).is_some_and(|a| a == HELPER)
}
pub fn work() {
    let begin = Instant::now();
    for id in std::env::args().skip(2).filter(|a| a.parse::<u32>().is_ok()) {
        while Path::new("/proc").join(&id).exists() {
            if begin.elapsed() > Duration::from_secs(20) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let p = Places::here();
    // Another window of this profile is open. Its own helper will do this.
    let Some(lock) = lock(&p).filter(|l| l.try_lock().is_ok()) else { return };
    close(&p, files::key());
    drop(lock);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> Option<&'static Key> {
        static K: std::sync::OnceLock<Key> = std::sync::OnceLock::new();
        Some(K.get_or_init(|| zeroize::Zeroizing::new([7; 32])))
    }
    fn fresh(name: &str) -> Places {
        let root = std::env::temp_dir().join(format!("vz-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let p = Places { cache: root.join("cache"), data: root.join("data") };
        fs::create_dir_all(p.pages().join("Version 17/Records")).unwrap();
        fs::create_dir_all(p.pages().join("Version 17/Blobs")).unwrap();
        fs::create_dir_all(&p.data).unwrap();
        fs::write(p.pages().join("Version 17/salt"), "salt").unwrap();
        fs::write(p.pages().join("Version 17/Records/a"), "https://secret.example/").unwrap();
        fs::write(p.pages().join("Version 17/Blobs/b"), "secret picture").unwrap();
        fs::write(p.cookies(), "secret cookie").unwrap();
        p
    }
    #[test]
    fn keeps_cache_and_cookies_unreadable() {
        let p = fresh("safe");
        close(&p, key());
        assert!(!p.pages().exists() && !p.cookies().exists());
        for f in [p.sealed(), p.sealed_cookies()] {
            assert!(!fs::read(f).unwrap().windows(6).any(|w| w == b"secret"));
        }
        open(&p, key());
        assert_eq!(fs::read(p.pages().join("Version 17/Records/a")).unwrap(), b"https://secret.example/");
        assert_eq!(fs::read(p.pages().join("Version 17/salt")).unwrap(), b"salt");
        assert_eq!(fs::read(p.cookies()).unwrap(), b"secret cookie");
        assert!(!p.sealed().exists() && !p.sealed_cookies().exists() && !p.pages().join("Version 17/Blobs").exists());
        fs::remove_dir_all(p.data.parent().unwrap()).unwrap();
    }
    #[test]
    fn never_loses_a_sign_in() {
        let p = fresh("signin");
        // Without a key the cookies stay as they are, and the cache goes.
        close(&p, None);
        assert_eq!(fs::read(p.cookies()).unwrap(), b"secret cookie");
        assert!(!p.pages().exists() && !p.sealed().exists());
        // The engine was stopped while it was writing.
        fs::write(p.data.join("cookies.sqlite-journal"), "x").unwrap();
        close(&p, key());
        assert!(p.cookies().exists() && !p.sealed_cookies().exists());
        fs::remove_file(p.data.join("cookies.sqlite-journal")).unwrap();
        // A locked keyring at the next start: the copy waits, also through the end of that window.
        close(&p, key());
        open(&p, None);
        assert!(p.sealed_cookies().exists() && !p.cookies().exists());
        fs::write(p.cookies(), "new and empty").unwrap();
        close(&p, None);
        open(&p, key());
        assert_eq!(fs::read(p.cookies()).unwrap(), b"secret cookie");
        fs::remove_dir_all(p.data.parent().unwrap()).unwrap();
    }
    #[test]
    fn windows_wait_for_each_other() {
        let p = fresh("turn");
        close(&p, key());
        let first = enter(&p, key).unwrap();
        assert!(p.cookies().exists());
        let second = enter(&p, key).unwrap();
        // The helper of a closed window does nothing while another one is open.
        drop(first);
        assert!(lock(&p).unwrap().try_lock().is_err());
        drop(second);
        assert!(lock(&p).unwrap().try_lock().is_ok());
        fs::remove_dir_all(p.data.parent().unwrap()).unwrap();
    }
    #[test]
    fn a_large_cache_keeps_its_newest_part() {
        let p = fresh("large");
        let some = newest(&p.pages(), 10);
        assert_eq!(some.len(), 1);
        assert!(some[0].ends_with("salt"));
        assert_eq!(newest(&p.pages(), 1000).len(), 2);
        fs::remove_dir_all(p.data.parent().unwrap()).unwrap();
    }
}
