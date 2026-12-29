// The files that say something about the person: history, bookmarks, open tabs, downloads and the
// choices for sites. Each is encrypted with AES-256-GCM, as on Windows. The key is kept by the
// keyring of the system when one is open, and otherwise in a file that only this user can read.
use super::*;
use std::{path::PathBuf, sync::{mpsc, OnceLock}, time::Duration};
use vault::store::{put, random, seal, unseal, Key};

use zeroize::Zeroizing;
const MAGIC: &[u8] = b"VZFILE1\0";
pub const NAMES: [&str; 11] = ["bookmark-icons.txt", "logins.txt", "history.txt", "visits.txt", "bookmarks.txt", "bookmark-titles.txt", "tabs.txt", "downloads.txt", "permissions.txt", "torrents.txt", "torrents_done.txt"];
// None when the keyring did not give the key back. Nothing is written then, so nothing is lost.
static KEY: OnceLock<Option<Key>> = OnceLock::new();

pub fn path(name: &str) -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero").join(name)
}

// ---- The keyring. It is part of every desktop that WebKitGTK runs on, but is loaded only here.
extern "C" {
    fn dlopen(file: Str, how: i32) -> P;
    fn dlsym(library: P, name: Str) -> P;
}
#[repr(C)]
struct Schema {
    name: Str,
    flags: i32,
    attributes: [(Str, i32); 32],
    reserved: [P; 8],
}
type Store = unsafe extern "C" fn(*const Schema, Str, Str, Str, P, P, ...) -> i32;
type Lookup = unsafe extern "C" fn(*const Schema, P, P, ...) -> *mut c_char;
unsafe fn symbol(name: &str) -> Option<P> {
    let library = dlopen(c"libsecret-1.so.0".as_ptr(), 2);
    Some(library).filter(|l| !l.is_null()).map(|l| dlsym(l, c(name).as_ptr())).filter(|s| !s.is_null())
}
fn schema() -> Schema {
    let mut attributes = [(std::ptr::null(), 0); 32];
    attributes[0] = (c"store".as_ptr(), 0);
    Schema { name: c"io.github.infinite667.ViewZero".as_ptr(), flags: 0, attributes, reserved: [NIL; 8] }
}
unsafe fn lookup(id: &str) -> Option<Zeroizing<String>> {
    let find: Lookup = std::mem::transmute(symbol("secret_password_lookup_sync")?);
    let found = find(&schema(), NIL, NIL, c"store".as_ptr(), c(id).as_ptr(), NIL);
    if found.is_null() {
        return None;
    }
    let text = Zeroizing::new(string(found));
    g_free(found.cast());
    Some(text)
}
// Only a keyring that is open already is used, so that no password is asked for without a reason.
unsafe fn keep(id: &str, secret: &str) -> bool {
    let (Some(service), Some(collection), Some(locked), Some(store)) = (
        symbol("secret_service_get_sync"),
        symbol("secret_collection_for_alias_sync"),
        symbol("secret_collection_get_locked"),
        symbol("secret_password_store_sync"),
    ) else {
        return false;
    };
    let service: unsafe extern "C" fn(i32, P, P) -> P = std::mem::transmute(service);
    let collection: unsafe extern "C" fn(P, Str, i32, P, P) -> P = std::mem::transmute(collection);
    let locked: unsafe extern "C" fn(P) -> i32 = std::mem::transmute(locked);
    let store: Store = std::mem::transmute(store);
    let s = service(0, NIL, NIL);
    if s.is_null() {
        return false;
    }
    let ring = collection(s, c"default".as_ptr(), 0, NIL, NIL);
    let open = !ring.is_null() && locked(ring) == 0;
    open && store(&schema(), c"default".as_ptr(), c"ViewZero browsing data".as_ptr(), c(secret).as_ptr(), NIL, NIL, c"store".as_ptr(), c(id).as_ptr(), NIL) != 0
        && lookup(id).is_some_and(|back| *back == secret)
}
// The keyring answers through another program, which may hang.
fn patiently<T: Send + 'static>(seconds: u64, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(work()));
    receive.recv_timeout(Duration::from_secs(seconds)).ok()
}

// ---- The key
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn bytes(s: &str) -> Option<Key> {
    let s = s.trim();
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut key = Zeroizing::new([0u8; 32]);
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(key)
}
fn find() -> Option<Key> {
    let file = path("store.key");
    let _ = std::fs::create_dir_all(file.parent()?);
    // Two windows that start together must not make two keys.
    let lock = std::fs::File::create(path("store.lock")).ok()?;
    let _ = lock.lock();
    if let Ok(text) = std::fs::read_to_string(&file) {
        return match text.trim().split_once(' ')? {
            ("file", key) => bytes(key),
            // A locked keyring asks for its password now.
            ("ring", id) => {
                let id = id.to_owned();
                bytes(&patiently(120, move || unsafe { lookup(&id) })??)
            }
            _ => None,
        };
    }
    let key: Key = Zeroizing::new(random().ok()?);
    let secret = Zeroizing::new(hex(&key[..]));
    let id = hex(&random::<8>().ok()?);
    let (name, copy) = (id.clone(), secret.clone());
    let kept = patiently(4, move || unsafe { keep(&name, &copy) }) == Some(true);
    let text = Zeroizing::new(if kept { format!("ring {id}\n") } else { format!("file {}\n", *secret) });
    put(&file, text.as_bytes()).ok()?;
    Some(key)
}
pub fn key() -> Option<&'static Key> {
    KEY.get_or_init(find).as_ref()
}
// True when there is a key and the keyring kept it from us.
pub fn locked() -> bool {
    path("store.key").exists() && key().is_none()
}

// ---- Files. The name is part of the seal, so one file cannot stand in for another.
fn open(name: &str, data: Vec<u8>) -> Option<String> {
    match data.strip_prefix(MAGIC) {
        Some(sealed) => String::from_utf8(unseal(key()?, name.as_bytes(), sealed).ok()?.to_vec()).ok(),
        // From before 0.5.8.
        None => String::from_utf8(data).ok(),
    }
}
pub fn read(name: &str) -> String {
    std::fs::read(path(name)).ok().and_then(|d| open(name, d)).unwrap_or_default()
}
// In one step, so that a crash cannot leave half a file. Waiting for the disk each time would be slow.
fn replace(file: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let new = file.with_extension(format!("new{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
    std::io::Write::write_all(&mut f, data)?;
    std::fs::rename(new, file)
}
fn save(name: &str, text: &str) -> bool {
    let Some(sealed) = key().and_then(|k| seal(k, name.as_bytes(), text.as_bytes()).ok()) else { return false };
    replace(&path(name), &[MAGIC, &sealed].concat()).is_ok()
}
// Changes a file while no other window can. False when it could not be saved.
pub fn change(name: &str, f: impl FnOnce(&str) -> String) -> bool {
    if key().is_none() {
        return false;
    }
    let lock = std::fs::File::create(path("store.lock"));
    let _ = lock.as_ref().map(|l| l.lock());
    let old = read(name);
    let new = f(&old);
    old == new && path(name).exists() || save(name, &new)
}
pub fn write(name: &str, text: &str) -> bool {
    change(name, |_| text.into())
}
pub fn remove(name: &str) {
    let _ = std::fs::remove_file(path(name));
}
// Encrypts what an older version left behind.
pub fn begin() {
    for name in NAMES {
        if std::fs::read(path(name)).is_ok_and(|d| !d.starts_with(MAGIC)) {
            save(name, &read(name));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_sealed() {
        let key: Key = Zeroizing::new([7; 32]);
        assert_eq!(bytes(&hex(&key[..])).as_deref(), Some(&*key));
        assert!(bytes("zz").is_none());
        let _ = KEY.set(Some(key));
        let sealed = [MAGIC, &seal(&Zeroizing::new([7; 32]), b"a.txt", b"https://x.example/").unwrap()].concat();
        assert!(!sealed.windows(9).any(|w| w == b"x.example"));
        assert_eq!(open("a.txt", sealed.clone()).unwrap(), "https://x.example/");
        assert!(open("b.txt", sealed).is_none());
        assert_eq!(open("a.txt", b"old text".to_vec()).unwrap(), "old text");
    }
}
