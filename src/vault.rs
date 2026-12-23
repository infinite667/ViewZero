// The encrypted file with saved passwords.
//
// The master password goes through Argon2id with 256 MB of memory, together with a random
// secret that Windows protects for this user account. The result opens a random 256-bit key,
// and that key encrypts the passwords with AES-256-GCM. The master password is never stored.
// 256-bit symmetric keys are the strongest class against quantum computers. Post-quantum key
// exchange such as ML-KEM does not apply, because nothing here is ever sent to anyone.
use super::*;
use argon2::{Algorithm, Argon2, Params, Version};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{Security::Cryptography::*, System::Threading::*};
use zeroize::{Zeroize, Zeroizing};
pub type Key = Zeroizing<[u8; 32]>;
const MAGIC: &[u8; 8] = b"VZVAULT1";
const MEMORY: u32 = 256 * 1024;
const PASSES: u32 = 3;
// The text grows in steps, so the size of the file says little about its content.
const STEP: usize = 4096;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: u64,
    // The scheme, host and port, for example "https://example.com".
    pub site: String,
    pub user: String,
    pub pass: String,
    // Seconds since 1970.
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
    // Made on another PC or Windows account.
    Account,
    // Another window changed the master password.
    Stale,
    Disk,
}
type Done<T> = std::result::Result<T, Fault>;
fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    let ok = unsafe {
        BCryptGenRandom(null_mut(), b.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    // Without real random numbers nothing here is safe.
    assert!(ok == 0, "Windows gave no random numbers");
    b
}
// Encrypts or decrypts in place. `about` is not secret, but no one can change it.
fn aes(key: &Key, nonce: &mut [u8; 12], about: &[u8], data: &mut [u8], tag: &mut [u8; 16], seal: bool) -> bool {
    unsafe {
        let mut handle = null_mut();
        if BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, null_mut(), 0, key.as_ptr(), 32, 0) != 0 {
            return false;
        }
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: 1,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: 12,
            pbAuthData: about.as_ptr() as *mut _,
            cbAuthData: about.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: 16,
            ..Default::default()
        };
        let (p, n, mut done) = (data.as_mut_ptr(), data.len() as u32, 0);
        let info = (&info as *const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast();
        let status = if seal {
            BCryptEncrypt(handle, p, n, info, null_mut(), 0, p, n, &mut done, 0)
        } else {
            BCryptDecrypt(handle, p, n, info, null_mut(), 0, p, n, &mut done, 0)
        };
        BCryptDestroyKey(handle);
        status == 0 && done == n
    }
}
fn seal(key: &Key, about: &[u8], data: &[u8]) -> Done<Vec<u8>> {
    let (mut nonce, mut tag) = (random::<12>(), [0u8; 16]);
    let mut text = Zeroizing::new(data.to_vec());
    if !aes(key, &mut nonce, about, &mut text, &mut tag, true) {
        return Err(Fault::Disk);
    }
    Ok([&nonce[..], &tag, &text].concat())
}
fn unseal(key: &Key, about: &[u8], data: &[u8]) -> Done<Zeroizing<Vec<u8>>> {
    if data.len() < 28 {
        return Err(Fault::Wrong);
    }
    let mut nonce: [u8; 12] = data[..12].try_into().unwrap();
    let mut tag: [u8; 16] = data[12..28].try_into().unwrap();
    let mut text = Zeroizing::new(data[28..].to_vec());
    if aes(key, &mut nonce, about, &mut text, &mut tag, false) {
        Ok(text)
    } else {
        Err(Fault::Wrong)
    }
}
// Windows encrypts this for the account that is signed in.
fn account(data: &[u8], protect: bool) -> Option<Zeroizing<Vec<u8>>> {
    unsafe {
        let blob = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut _ };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // 1: never show a window.
        let ok = if protect {
            CryptProtectData(&blob, null(), null(), null(), null(), 1, &mut out)
        } else {
            CryptUnprotectData(&blob, null_mut(), null(), null(), null(), 1, &mut out)
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(out.pbData.cast());
        Some(copy)
    }
}
// Everything that is needed to turn the master password into the key.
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
        let part = |b: &mut &[u8], n: usize| -> Option<Vec<u8>> {
            let (a, rest) = b.split_at_checked(n)?;
            *b = rest;
            Some(a.to_vec())
        };
        let mut rest = b.strip_prefix(MAGIC)?;
        let mut number = |b: &mut &[u8]| Some(u32::from_le_bytes(part(b, 4)?.try_into().ok()?));
        let (memory, passes) = (number(&mut rest)?, number(&mut rest)?);
        // A changed file must not ask for all the memory of the PC, or for too little work.
        if !(19 * 1024..=1024 * 1024).contains(&memory) || !(1..=20).contains(&passes) {
            return None;
        }
        let salt = part(&mut rest, 32)?.try_into().ok()?;
        let n = number(&mut rest)?;
        let device = part(&mut rest, n.min(65536) as usize)?;
        let n = number(&mut rest)?;
        let key = part(&mut rest, n.min(65536) as usize)?;
        Some((Self { memory, passes, salt, device, key }, rest))
    }
    fn open(&self, master: &str) -> Done<Key> {
        let device = if self.device.is_empty() {
            Zeroizing::new(vec![])
        } else {
            account(&self.device, false).ok_or(Fault::Account)?
        };
        let key = stretch(master, &self.salt, &device, self.memory, self.passes)?;
        let inner = unseal(&key, &self.about(), &self.key)?;
        Ok(Zeroizing::new(inner[..].try_into().map_err(|_| Fault::Wrong)?))
    }
    fn new(master: &str, bound: bool, inner: &Key, memory: u32) -> Done<Self> {
        let secret = Zeroizing::new(random::<32>());
        let device = if bound {
            account(&secret[..], true).ok_or(Fault::Account)?.to_vec()
        } else {
            vec![]
        };
        let mut head = Self { memory, passes: PASSES, salt: random(), device, key: vec![] };
        let secret = if bound { &secret[..] } else { &[] };
        let key = stretch(master, &head.salt, secret, memory, PASSES)?;
        head.key = seal(&key, &head.about(), &inner[..])?;
        Ok(head)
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
    // Text with lengths, so nothing needs quoting and no copies stay behind.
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
// One window at a time may change the file.
struct Turn(HANDLE);
impl Turn {
    fn take() -> Self {
        unsafe {
            let h = CreateMutexW(null(), 0, windows::core::w!("Local\\ViewZeroPasswords").0);
            if !h.is_null() {
                WaitForSingleObject(h, 5000);
            }
            Self(h)
        }
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}
pub fn file() -> PathBuf {
    store::folder().join("passwords.vault")
}
// The new file replaces the old one in one step, so a power cut cannot leave half a file.
fn write(path: &Path, head: &Head, key: &Key, list: &[Entry]) -> Done<()> {
    let bytes = [head.bytes(), seal(key, &head.bytes(), &pack(list))?].concat();
    let temp = path.with_extension("new");
    let save = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        std::fs::rename(&temp, path)
    };
    save().map_err(|_| {
        let _ = std::fs::remove_file(&temp);
        Fault::Disk
    })
}
fn load(path: &Path) -> Done<Vec<u8>> {
    std::fs::read(path).map_err(|_| Fault::Disk)
}
// An open vault. The master password is not kept.
pub struct Vault {
    path: PathBuf,
    head: Head,
    key: Key,
}
impl Vault {
    pub fn create(path: &Path, master: &str) -> Done<Self> {
        let _turn = Turn::take();
        if path.exists() {
            return Err(Fault::Stale);
        }
        let key = Zeroizing::new(random());
        let head = Head::new(master, true, &key, MEMORY)?;
        write(path, &head, &key, &[])?;
        Ok(Self { path: path.into(), head, key })
    }
    pub fn open(path: &Path, master: &str) -> Done<Self> {
        let bytes = load(path)?;
        let (head, _) = Head::read(&bytes).ok_or(Fault::Wrong)?;
        let key = head.open(master)?;
        let mut vault = Self { path: path.into(), head, key };
        let list = vault.list()?;
        // A backup that was restored gets the protection of this Windows account again.
        if vault.head.device.is_empty() {
            vault.renew(master, &list)?;
        }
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
    // Reads the newest list first, because another window may have changed it.
    pub fn change(&self, work: impl FnOnce(&mut Vec<Entry>)) -> Done<Vec<Entry>> {
        let _turn = Turn::take();
        let mut list = self.list()?;
        work(&mut list);
        write(&self.path, &self.head, &self.key, &list)?;
        Ok(list)
    }
    // A new key as well, so an old copy of the file says nothing about the new one.
    fn renew(&mut self, master: &str, list: &[Entry]) -> Done<()> {
        let _turn = Turn::take();
        let key = Zeroizing::new(random());
        let head = Head::new(master, true, &key, MEMORY)?;
        write(&self.path, &head, &key, list)?;
        (self.head, self.key) = (head, key);
        Ok(())
    }
    // Asks for the old password again, in case someone else sits at the PC.
    pub fn new_master(&mut self, old: &str, new: &str) -> Done<()> {
        self.head.open(old)?;
        let list = self.list()?;
        self.renew(new, &list)
    }
    // For another PC: protected by the master password alone.
    pub fn backup(&self, master: &str, target: &Path) -> Done<()> {
        self.head.open(master)?;
        let list = self.list()?;
        let key = Zeroizing::new(random());
        write(target, &Head::new(master, false, &key, MEMORY)?, &key, &list)
    }
}
pub fn is_vault(path: &Path) -> bool {
    load(path).is_ok_and(|b| Head::read(&b).is_some())
}
// 20 characters from an even choice, without those that look alike.
pub fn suggest() -> String {
    const SET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#%+-=?@_";
    loop {
        let mut out = String::with_capacity(20);
        while out.len() < 20 {
            let b = random::<1>()[0] as usize;
            if b < 256 / SET.len() * SET.len() {
                out.push(SET[b % SET.len()] as char);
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
    fn entry(id: u64, pass: &str) -> Entry {
        Entry { id, site: "https://example.com".into(), user: "me@example.com".into(), pass: pass.into(), changed: 5 }
    }
    #[test]
    fn keeps_passwords_secret() {
        let folder = std::env::temp_dir().join(format!("vz-vault-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.vault");
        let begin = std::time::Instant::now();
        let v = Vault::create(&path, "correct horse").unwrap();
        println!("one key takes {} ms", begin.elapsed().as_millis());
        assert!(Vault::create(&path, "x").is_err());
        v.change(|l| l.push(entry(1, "S3cret-pässword"))).unwrap();
        let size = std::fs::metadata(&path).unwrap().len();
        v.change(|l| l.push(entry(2, "other"))).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), size);
        // Nothing readable is in the file.
        let raw = std::fs::read(&path).unwrap();
        for word in ["S3cret", "example", "me@", "correct"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
        }
        assert_eq!(Vault::open(&path, "correct horsf").err(), Some(Fault::Wrong));
        let w = Vault::open(&path, "correct horse").unwrap();
        assert_eq!(w.list().unwrap(), [entry(1, "S3cret-pässword"), entry(2, "other")]);
        // Two windows see the changes of each other.
        w.change(|l| l.retain(|e| e.id == 1)).unwrap();
        assert_eq!(v.list().unwrap().len(), 1);
        // One changed bit anywhere is noticed.
        for at in [9, 20, 50, 200, raw.len() / 2, raw.len() - 1] {
            let mut bad = std::fs::read(&path).unwrap();
            bad[at] ^= 1;
            let other = folder.join("bad.vault");
            std::fs::write(&other, bad).unwrap();
            let v = Vault { path: other, head: w.head.clone(), key: w.key.clone() };
            assert!(v.list().is_err(), "{at}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn backup_and_new_master() {
        let folder = std::env::temp_dir().join(format!("vz-vault2-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (path, copy) = (folder.join("a.vault"), folder.join("copy.vault"));
        let mut v = Vault::create(&path, "one").unwrap();
        v.change(|l| l.push(entry(1, "p"))).unwrap();
        assert!(v.backup("wrong", &copy).is_err() && !copy.exists());
        v.backup("one", &copy).unwrap();
        assert!(is_vault(&copy) && !is_vault(&folder.join("none")));
        assert_eq!(v.new_master("wrong", "two").err(), Some(Fault::Wrong));
        let old = Vault { path: path.clone(), head: v.head.clone(), key: v.key.clone() };
        v.new_master("one", "two").unwrap();
        // A window that was open with the old one has to ask again.
        assert_eq!(old.list().err(), Some(Fault::Stale));
        assert_eq!(v.list().unwrap().len(), 1);
        // The backup opens, and then belongs to this account.
        let c = Vault::open(&copy, "one").unwrap();
        assert_eq!((c.list().unwrap()[0].pass.as_str(), c.head.device.is_empty()), ("p", false));
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn known_answers() {
        // The official AES-256-GCM example number 16 of McGrew and Viega.
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() };
        let key: Key = Zeroizing::new(hex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308").try_into().unwrap());
        let mut nonce: [u8; 12] = hex("cafebabefacedbaddecaf888").try_into().unwrap();
        let mut data = hex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39");
        let about = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let mut tag = [0u8; 16];
        assert!(aes(&key, &mut nonce, &about, &mut data, &mut tag, true));
        assert_eq!(tag.to_vec(), hex("76fc6ece0f4e1768cddf8853bb2d551b"));
        // The Argon2id example of RFC 9106 needs four lanes, so this is from the reference program.
        let out = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(65536, 2, 1, Some(32)).unwrap());
        let mut hash = [0u8; 32];
        out.hash_password_into(b"password", b"somesalt", &mut hash).unwrap();
        assert_eq!(hash.to_vec(), hex("09316115d5cf24ed5a15a31a3ba326e5cf32edc24702987c02b6566f61913cf7"));
        let (a, b) = (suggest(), suggest());
        assert!(a.len() == 20 && a != b);
    }
}
