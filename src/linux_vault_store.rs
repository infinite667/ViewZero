// The encrypted file with saved passwords, in the same format as on Windows (VZVAULT1).
//
// The master password goes through Argon2id with 256 MB of memory, together with a random
// secret kept in a second file that only this Linux user may read. The result opens a random
// key, and that key encrypts the passwords with AES-256-GCM. The master password is not stored.
use aes_gcm::{aead::AeadInPlace, Aes256Gcm, KeyInit, Nonce, Tag};
use argon2::{Algorithm, Argon2, Params, Version};
use std::{
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use zeroize::{Zeroize, Zeroizing};

const MAGIC: &[u8; 8] = b"VZVAULT1";
// Says that the secret is in the file next to the Vault.
const HERE: &[u8] = b"linux-file";
const MEMORY: u32 = 256 * 1024;
const PASSES: u32 = 3;
const STEP: usize = 4096;
pub type Key = Zeroizing<[u8; 32]>;

#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub site: String,
    pub user: String,
    pub pass: String,
    pub changed: u64,
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.pass.zeroize();
        self.user.zeroize();
    }
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Fault {
    // A wrong master password, or a changed file. They look the same on purpose.
    Wrong,
    // Made on another PC or account, or the secret file is gone.
    Account,
    // Another window changed the file's key.
    Stale,
    Disk,
}
pub type Done<T> = Result<T, Fault>;

pub fn random<const N: usize>() -> Done<[u8; N]> {
    let mut b = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|_| Fault::Disk)?;
    Ok(b)
}
// Nonce, tag, text: the layout that Windows uses.
pub fn seal(key: &Key, about: &[u8], data: &[u8]) -> Done<Vec<u8>> {
    let nonce = random::<12>()?;
    let mut text = Zeroizing::new(data.to_vec());
    let tag = Aes256Gcm::new_from_slice(&key[..])
        .map_err(|_| Fault::Disk)?
        .encrypt_in_place_detached(Nonce::from_slice(&nonce), about, &mut text)
        .map_err(|_| Fault::Disk)?;
    Ok([&nonce[..], &tag, &text].concat())
}
pub fn unseal(key: &Key, about: &[u8], data: &[u8]) -> Done<Zeroizing<Vec<u8>>> {
    if data.len() < 28 {
        return Err(Fault::Wrong);
    }
    let mut text = Zeroizing::new(data[28..].to_vec());
    Aes256Gcm::new_from_slice(&key[..])
        .map_err(|_| Fault::Disk)?
        .decrypt_in_place_detached(Nonce::from_slice(&data[..12]), about, &mut text, Tag::from_slice(&data[12..28]))
        .map_err(|_| Fault::Wrong)?;
    Ok(text)
}
#[derive(Clone, PartialEq)]
struct Head {
    memory: u32,
    passes: u32,
    salt: [u8; 32],
    // Empty in a backup, which has to open on another PC.
    device: Vec<u8>,
    key: Vec<u8>,
}
impl Head {
    fn about(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        b.extend(self.memory.to_le_bytes());
        b.extend(self.passes.to_le_bytes());
        b.extend(self.salt);
        b.extend((self.device.len() as u32).to_le_bytes());
        b.extend(&self.device);
        b
    }
    fn bytes(&self) -> Vec<u8> {
        let mut b = self.about();
        b.extend((self.key.len() as u32).to_le_bytes());
        b.extend(&self.key);
        b
    }
    fn read(b: &[u8]) -> Option<(Self, &[u8])> {
        fn part<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (a, rest) = b.split_at_checked(n)?;
            *b = rest;
            Some(a)
        }
        fn number(b: &mut &[u8]) -> Option<u32> {
            Some(u32::from_le_bytes(part(b, 4)?.try_into().ok()?))
        }
        let mut rest = b.strip_prefix(MAGIC)?;
        let (memory, passes) = (number(&mut rest)?, number(&mut rest)?);
        if !(19 * 1024..=1024 * 1024).contains(&memory) || !(1..=20).contains(&passes) {
            return None;
        }
        let salt = part(&mut rest, 32)?.try_into().ok()?;
        let n = number(&mut rest)?;
        let device = part(&mut rest, n.min(65536) as usize)?.to_vec();
        let n = number(&mut rest)?;
        let key = part(&mut rest, n.min(65536) as usize)?.to_vec();
        Some((Self { memory, passes, salt, device, key }, rest))
    }
}
fn stretch(master: &str, salt: &[u8], secret: &[u8], memory: u32, passes: u32) -> Done<Key> {
    let params = Params::new(memory, passes, 1, Some(32)).map_err(|_| Fault::Wrong)?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new_with_secret(secret, Algorithm::Argon2id, Version::V0x13, params)
        .and_then(|a| a.hash_password_into(master.as_bytes(), salt, &mut out[..]))
        .map_err(|_| Fault::Disk)?;
    Ok(out)
}
fn pack(list: &[Entry]) -> Zeroizing<Vec<u8>> {
    let size: usize = list.iter().map(|e| 28 + e.site.len() + e.user.len() + e.pass.len()).sum();
    let mut b = Zeroizing::new(Vec::with_capacity((size + 8).next_multiple_of(STEP)));
    b.extend((list.len() as u32).to_le_bytes());
    for e in list {
        b.extend(e.id.to_le_bytes());
        b.extend(e.changed.to_le_bytes());
        for s in [&e.site, &e.user, &e.pass] {
            b.extend((s.len() as u32).to_le_bytes());
            b.extend(s.as_bytes());
        }
    }
    let n = b.len().next_multiple_of(STEP);
    b.resize(n, 0);
    b
}
fn unpack(mut b: &[u8]) -> Option<Vec<Entry>> {
    fn part<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(a)
    }
    fn small(b: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(part(b, 4)?.try_into().ok()?) as usize)
    }
    fn large(b: &mut &[u8]) -> Option<u64> {
        Some(u64::from_le_bytes(part(b, 8)?.try_into().ok()?))
    }
    fn text(b: &mut &[u8]) -> Option<String> {
        let n = small(b)?;
        String::from_utf8(part(b, n)?.to_vec()).ok()
    }
    let n = small(&mut b)?;
    let mut list = vec![];
    for _ in 0..n {
        let (id, changed) = (large(&mut b)?, large(&mut b)?);
        list.push(Entry { id, changed, site: text(&mut b)?, user: text(&mut b)?, pass: text(&mut b)? });
    }
    Some(list)
}
// Readable by this user only, and replaced in one step so a power cut cannot leave half a file.
pub fn put(path: &Path, bytes: &[u8]) -> Done<()> {
    let temp = path.with_extension(format!("new{}", std::process::id()));
    let save = || -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&temp, path)
    };
    save().map_err(|_| {
        let _ = std::fs::remove_file(&temp);
        Fault::Disk
    })
}
fn secret_file(path: &Path) -> PathBuf {
    path.with_file_name("vault.secret")
}
fn secret(path: &Path) -> Done<Zeroizing<Vec<u8>>> {
    match std::fs::read(secret_file(path)) {
        Ok(s) if s.len() == 32 => Ok(Zeroizing::new(s)),
        _ => Err(Fault::Account),
    }
}
// The secret is made once and never replaced, so no older copy of the Vault loses it.
fn secret_or_new(path: &Path) -> Done<Zeroizing<Vec<u8>>> {
    if !secret_file(path).exists() {
        put(&secret_file(path), &random::<32>()?)?;
    }
    secret(path)
}
fn head(master: &str, device: &[u8], secret: &[u8], inner: &Key) -> Done<Head> {
    let mut head = Head { memory: MEMORY, passes: PASSES, salt: random()?, device: device.to_vec(), key: vec![] };
    let key = stretch(master, &head.salt, secret, MEMORY, PASSES)?;
    head.key = seal(&key, &head.about(), &inner[..])?;
    Ok(head)
}
fn write(path: &Path, head: &Head, key: &Key, list: &[Entry]) -> Done<()> {
    let start = head.bytes();
    put(path, &[start.clone(), seal(key, &start, &pack(list))?].concat())
}
fn load(path: &Path) -> Done<Vec<u8>> {
    std::fs::read(path).map_err(|_| Fault::Disk)
}

// An open Vault. The master password is not kept.
pub struct Vault {
    path: PathBuf,
    head: Head,
    key: Key,
}
impl Vault {
    pub fn create(path: &Path, master: &str) -> Done<Self> {
        if path.exists() {
            return Err(Fault::Stale);
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|_| Fault::Disk)?;
        }
        let key = Zeroizing::new(random()?);
        let head = head(master, HERE, &secret_or_new(path)?, &key)?;
        write(path, &head, &key, &[])?;
        Ok(Self { path: path.into(), head, key })
    }
    pub fn open(path: &Path, master: &str) -> Done<Self> {
        let bytes = load(path)?;
        let (head, _) = Head::read(&bytes).ok_or(Fault::Wrong)?;
        let secret = match head.device.as_slice() {
            [] => Zeroizing::new(vec![]),
            HERE => secret(path)?,
            _ => return Err(Fault::Account),
        };
        let outer = stretch(master, &head.salt, &secret, head.memory, head.passes)?;
        let inner = unseal(&outer, &head.about(), &head.key)?;
        let key = Zeroizing::new(inner[..].try_into().map_err(|_| Fault::Wrong)?);
        let vault = Self { path: path.into(), head, key };
        vault.list()?;
        Ok(vault)
    }
    pub fn list(&self) -> Done<Vec<Entry>> {
        let bytes = load(&self.path)?;
        let (head, data) = Head::read(&bytes).ok_or(Fault::Wrong)?;
        if head != self.head {
            return Err(Fault::Stale);
        }
        unpack(&unseal(&self.key, &head.bytes(), data)?).ok_or(Fault::Wrong)
    }
    pub fn change(&self, work: impl FnOnce(&mut Vec<Entry>)) -> Done<()> {
        let mut list = self.list()?;
        work(&mut list);
        write(&self.path, &self.head, &self.key, &list)
    }
    // Asks for the old password again. A new key, so an old copy says nothing about the new file.
    pub fn new_master(&self, old: &str, new: &str) -> Done<Self> {
        Self::open(&self.path, old)?;
        let list = self.list()?;
        let key = Zeroizing::new(random()?);
        let head = head(new, HERE, &secret_or_new(&self.path)?, &key)?;
        write(&self.path, &head, &key, &list)?;
        Ok(Self { path: self.path.clone(), head, key })
    }
    // Protected by the master password alone, so it also opens on another PC.
    pub fn backup(&self, master: &str, target: &Path) -> Done<()> {
        Self::open(&self.path, master)?;
        let key = Zeroizing::new(random()?);
        write(target, &head(master, &[], &[], &key)?, &key, &self.list()?)
    }
    // Brings a backup from this PC or another one, protected for this user again.
    pub fn restore(source: &Path, path: &Path, master: &str) -> Done<Self> {
        let backup = Self::open(source, master)?;
        if !backup.head.device.is_empty() {
            return Err(Fault::Account);
        }
        let list = backup.list()?;
        let vault = Self::create(path, master)?;
        vault.change(|l| *l = list)?;
        Ok(vault)
    }
}
// 20 characters from an even choice, without those that look alike.
pub fn suggest() -> String {
    const SET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#%+-=?@_";
    loop {
        let mut out = String::with_capacity(20);
        while out.len() < 20 {
            let Ok([b]) = random::<1>() else { return String::new() };
            if (b as usize) < 256 / SET.len() * SET.len() {
                out.push(SET[b as usize % SET.len()] as char);
            }
        }
        let has = |f: fn(&char) -> bool| out.chars().any(|c| f(&c));
        if has(char::is_ascii_lowercase) && has(char::is_ascii_uppercase) && has(char::is_ascii_digit) && has(char::is_ascii_punctuation) {
            return out;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn entry(id: u64, pass: &str) -> Entry {
        Entry { id, site: "https://example.com".into(), user: "me@example.com".into(), pass: pass.into(), changed: 5 }
    }
    #[test]
    fn vault_keeps_passwords_secret() {
        let folder = std::env::temp_dir().join(format!("vz-vault-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("passwords.vault");
        let v = Vault::create(&path, "correct horse").unwrap();
        v.change(|l| l.push(entry(1, "S3cret-pässword"))).unwrap();
        let raw = std::fs::read(&path).unwrap();
        for word in ["S3cret", "example", "me@", "correct"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
        }
        for file in [&path, &secret_file(&path)] {
            assert_eq!(std::fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(Vault::open(&path, "correct horsf").err(), Some(Fault::Wrong));
        assert_eq!(Vault::open(&path, "correct horse").unwrap().list().unwrap(), [entry(1, "S3cret-pässword")]);
        // One changed bit is noticed.
        let mut bad = raw.clone();
        *bad.last_mut().unwrap() ^= 1;
        std::fs::write(&path, bad).unwrap();
        assert!(v.list().is_err());
        std::fs::write(&path, &raw).unwrap();
        let new = v.new_master("correct horse", "battery staple").unwrap();
        assert_eq!(Vault::open(&path, "correct horse").err(), Some(Fault::Wrong));
        assert_eq!(new.list().unwrap().len(), 1);
        let v = new.new_master("battery staple", "correct horse").unwrap();
        // A backup opens without the secret file. The Vault itself does not.
        let copy = folder.join("copy.vault");
        assert!(v.backup("wrong", &copy).is_err() && !copy.exists());
        v.backup("correct horse", &copy).unwrap();
        std::fs::remove_file(secret_file(&path)).unwrap();
        assert_eq!(Vault::open(&path, "correct horse").err(), Some(Fault::Account));
        std::fs::remove_file(&path).unwrap();
        let back = Vault::restore(&copy, &path, "correct horse").unwrap();
        assert_eq!(back.list().unwrap(), [entry(1, "S3cret-pässword")]);
        assert_ne!(suggest(), suggest());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
