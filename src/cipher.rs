// The cryptography that the Vault and the saved lists share. All of it comes from Windows.
use super::*;
use windows_sys::Win32::Security::Cryptography::*;
use zeroize::{Zeroize, Zeroizing};
pub type Key = Zeroizing<[u8; 32]>;
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    let ok = unsafe {
        BCryptGenRandom(null_mut(), b.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    // Without real random numbers nothing here is safe.
    assert!(ok == 0, "Windows gave no random numbers");
    b
}
// Encrypts or decrypts in place. `about` is not secret, but no one can change it.
pub fn aes(key: &Key, nonce: &mut [u8; 12], about: &[u8], data: &mut [u8], tag: &mut [u8; 16], seal: bool) -> bool {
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
fn seal_with(key: &Key, mut nonce: [u8; 12], about: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut tag = [0u8; 16];
    let mut text = Zeroizing::new(data.to_vec());
    aes(key, &mut nonce, about, &mut text, &mut tag, true).then(|| [&nonce[..], &tag, &text].concat())
}
pub fn seal(key: &Key, about: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    seal_with(key, random(), about, data)
}
// The same text always gives the same result, so a database can still find it and keep it
// only once. The nonce comes from the text, so it never repeats for another one.
pub fn seal_same(key: &Key, data: &[u8]) -> Option<Vec<u8>> {
    let mut hash = [0u8; 32];
    // A key of its own for this step.
    let part = |key: &[u8], data: &[u8], out: &mut [u8; 32]| unsafe {
        BCryptHash(BCRYPT_HMAC_SHA256_ALG_HANDLE, key.as_ptr(), key.len() as u32, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) == 0
    };
    let mut second = Zeroizing::new([0u8; 32]);
    if !part(&key[..], b"ViewZero nonce", &mut second) || !part(&second[..], data, &mut hash) {
        return None;
    }
    seal_with(key, hash[..12].try_into().unwrap(), b"", data)
}
pub fn unseal(key: &Key, about: &[u8], data: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    if data.len() < 28 {
        return None;
    }
    let mut nonce: [u8; 12] = data[..12].try_into().unwrap();
    let mut tag: [u8; 16] = data[12..28].try_into().unwrap();
    let mut text = Zeroizing::new(data[28..].to_vec());
    aes(key, &mut nonce, about, &mut text, &mut tag, false).then_some(text)
}
// Windows encrypts this for the account that is signed in.
pub fn account(data: &[u8], protect: bool) -> Option<Zeroizing<Vec<u8>>> {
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_text_same_result() {
        let key: Key = Zeroizing::new([7; 32]);
        let a = seal_same(&key, b"https://a.example/").unwrap();
        assert_eq!(a, seal_same(&key, b"https://a.example/").unwrap());
        let b = seal_same(&key, b"https://b.example/").unwrap();
        assert!(a[..12] != b[..12] && a != b);
        assert_eq!(&unseal(&key, b"", &a).unwrap()[..], b"https://a.example/");
        assert_eq!(&unseal(&key, b"", &seal_same(&key, b"").unwrap()).unwrap()[..], b"");
        assert!(unseal(&Zeroizing::new([8; 32]), b"", &a).is_none());
    }
}
