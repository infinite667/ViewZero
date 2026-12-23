// Finds a newer ViewZero on GitHub. Nothing is downloaded or installed until the person asks.
use super::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
pub const CHANGED: u32 = WM_APP + 13;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "infinite667/ViewZero";
const FILE: &str = "ViewZero-Setup.exe";
const LARGEST: usize = 15 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub size: usize,
    sha256: [u8; 32],
}
#[derive(Clone, Default)]
pub enum State {
    #[default]
    Unknown,
    Checking,
    Latest,
    Found(Release),
    Getting(Release, usize),
    Failed(Option<Release>, &'static str),
}
static STATE: Mutex<State> = Mutex::new(State::Unknown);
static BUSY: AtomicBool = AtomicBool::new(false);
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
static READY: Mutex<Option<PathBuf>> = Mutex::new(None);
pub fn state() -> State {
    STATE.lock().unwrap().clone()
}
pub fn waiting() -> Option<String> {
    match state() {
        State::Found(r) | State::Getting(r, _) | State::Failed(Some(r), _) => Some(r.version),
        _ => None,
    }
}
fn set(window: usize, next: State, event: usize) {
    *STATE.lock().unwrap() = next;
    unsafe {
        PostMessageW(window as HWND, CHANGED, event, 0);
    }
}
pub fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut next = || {
        let p = parts.next()?;
        ((1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse().ok())
            .flatten()
    };
    let out = [next()?, next()?, next()?];
    parts.next().is_none().then_some(out)
}
// Returns None for anything unexpected, and Some(None) when this version is the latest.
fn read(text: &str, current: &str) -> Option<Option<Release>> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    if json["draft"] == true || json["prerelease"] == true {
        return Some(None);
    }
    let version = json["tag_name"].as_str()?.strip_prefix('v')?;
    if numbers(version)? <= numbers(current)? {
        return Some(None);
    }
    let file = json["assets"].as_array()?.iter().find(|a| a["name"] == FILE)?;
    let size = file["size"].as_u64()? as usize;
    let hex = file["digest"].as_str()?.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.is_ascii() || !(500_000..=LARGEST).contains(&size) {
        return None;
    }
    let mut sha256 = [0; 32];
    for (i, byte) in sha256.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(Some(Release {
        version: version.into(),
        size,
        sha256,
    }))
}
fn genuine(data: &[u8], r: &Release) -> bool {
    let mut hash = [0u8; 32];
    let code = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            hash.as_mut_ptr(),
            32,
        )
    };
    code == 0 && data.len() == r.size && data.starts_with(b"MZ") && hash == r.sha256
}
// Developer builds can use a local test server. Release builds only know GitHub.
fn get(host: &str, route: &str, most: usize, progress: &dyn Fn(usize)) -> Option<Vec<u8>> {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("VZ_UPDATE_PORT").ok().and_then(|p| p.parse().ok()) {
        return unsafe { lists::download("127.0.0.1", port, route, true, most, progress) };
    }
    unsafe { lists::download(host, 443, route, true, most, progress) }
}
fn folder() -> PathBuf {
    profiles::root().join("Update")
}
fn latest() -> Option<Option<Release>> {
    let route = format!("/repos/{REPO}/releases/latest");
    let data = get("api.github.com", &route, 1 << 20, &|_| {})?;
    read(&String::from_utf8(data).ok()?, CURRENT)
}
pub fn check(launch: bool) {
    if private() || (launch && !store::pref("app_updates")) {
        return;
    }
    if matches!(state(), State::Found(_) | State::Getting(..)) {
        return;
    }
    let recent = Duration::from_secs(60);
    let mut asked = ASKED.lock().unwrap();
    if asked.is_some_and(|t| t.elapsed() < recent) || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    *asked = Some(Instant::now());
    drop(asked);
    let window = hwnd() as usize;
    let old = folder();
    std::thread::spawn(move || {
        if launch {
            // Let the first page have the connection, then clear the setup of the last update.
            std::thread::sleep(Duration::from_secs(3));
            let _ = std::fs::remove_file(old.join(FILE));
        }
        set(window, State::Checking, 0);
        let found = latest();
        BUSY.store(false, Ordering::Release);
        match found {
            Some(Some(r)) => set(window, State::Found(r), launch as usize),
            Some(None) => set(window, State::Latest, 0),
            None => set(window, State::Failed(None, "GitHub could not be reached."), 0),
        }
    });
}
pub fn again() {
    *ASKED.lock().unwrap() = None;
    check(false);
}
pub fn install() {
    let r = match state() {
        State::Found(r) | State::Failed(Some(r), _) => r,
        _ => return,
    };
    let tabs = if store::pref("restore") {
        "Your tabs come back afterwards."
    } else {
        "Your open pages will close."
    };
    if !actions::ask(&format!(
        "Install ViewZero {}?\n\nViewZero downloads {:.1} MB from GitHub, closes, updates and opens again. {tabs}",
        r.version,
        r.size as f64 / 1048576.
    ), "Install", "Not now", actions::Kind::Plain) || BUSY.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let window = hwnd() as usize;
    let dir = folder();
    set(window, State::Getting(r.clone(), 0), 0);
    std::thread::spawn(move || {
        // The file may have been replaced since the last look, for example before a second try.
        let r = match latest() {
            Some(Some(now)) if now.version == r.version => now,
            _ => r,
        };
        let route = format!("/{REPO}/releases/download/v{}/{FILE}", r.version);
        let shown = std::cell::Cell::new(0);
        let data = get("github.com", &route, r.size, &|n| {
            let percent = n * 100 / r.size;
            if percent >= shown.get() + 2 {
                shown.set(percent);
                set(window, State::Getting(r.clone(), percent), 0);
            }
        });
        let file = dir.join(FILE);
        let problem = match data {
            None => Some("The download did not finish."),
            Some(d) if !genuine(&d, &r) => Some("The download did not match its checksum."),
            Some(d) => (std::fs::create_dir_all(&dir).is_err() || std::fs::write(&file, d).is_err())
                .then_some("The update could not be saved."),
        };
        BUSY.store(false, Ordering::Release);
        match problem {
            Some(p) => set(window, State::Failed(Some(r), p), 0),
            None => {
                *READY.lock().unwrap() = Some(file);
                set(window, State::Getting(r, 100), 2);
            }
        }
    });
}
// The setup waits until this window has closed, then replaces the files and opens ViewZero.
pub fn hand_over() {
    let Some(file) = READY.lock().unwrap().take() else {
        return;
    };
    if std::process::Command::new(file).arg("--update").spawn().is_ok() {
        quit();
    } else if let State::Getting(r, _) = state() {
        let text = "Windows did not start the update.";
        set(hwnd() as usize, State::Failed(Some(r), text), 0);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, name: &str, digest: &str) -> String {
        serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false,
            "assets": [{"name": name, "size": 4_900_000, "digest": digest}]})
        .to_string()
    }
    #[test]
    fn reads_releases() {
        let good = format!("sha256:{}", "ab".repeat(32));
        let r = read(&release("v0.10.0", FILE, &good), "0.9.9").unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.sha256), ("0.10.0", [0xab; 32]));
        // The same or an older version is never offered.
        assert_eq!(read(&release("v0.4.3", FILE, &good), "0.4.3"), Some(None));
        assert_eq!(read(&release("v0.4.2", FILE, &good), "0.4.3"), Some(None));
        for text in [
            release("v0.5", FILE, &good),
            release("v0.5.0/../x", FILE, &good),
            release("v0.5.0", "Other.exe", &good),
            release("v0.5.0", FILE, "sha256:ab"),
            release("v0.5.0", FILE, ""),
            "<html>".into(),
        ] {
            assert_eq!(read(&text, "0.4.3"), None, "{text}");
        }
    }
    const SAMPLE: [u8; 32] = [0x9b, 0x8d, 0xb5, 0x10, 0xef, 0x42, 0xb8, 0xed, 0x54, 0xa3, 0x71, 0x26, 0x36, 0xfd, 0xa5, 0x5a, 0x4f, 0x8c, 0xfc, 0xd5, 0x49, 0x3e, 0x20, 0xb7, 0x4a, 0xb0, 0x0c, 0xd4, 0xf3, 0x97, 0x9f, 0x2d, ];
    #[test]
    #[ignore = "downloads the latest public release"]
    fn live_release() {
        let route = format!("/repos/{REPO}/releases/latest");
        let text = get("api.github.com", &route, 1 << 20, &|_| {}).unwrap();
        let r = read(&String::from_utf8(text).unwrap(), "0.4.2").unwrap().unwrap();
        let route = format!("/{REPO}/releases/download/v{}/{FILE}", r.version);
        let data = get("github.com", &route, r.size, &|_| {}).unwrap();
        assert!(genuine(&data, &r));
        eprintln!("Verified {} with {} bytes", r.version, data.len());
    }
    #[test]
    fn checks_the_file() {
        // SHA-256 of "MZ" from an independent tool.
        let mut r = Release {
            version: "1.0.0".into(),
            size: 2,
            sha256: SAMPLE,
        };
        assert!(genuine(b"MZ", &r));
        assert!(!genuine(b"MX", &r));
        r.sha256[0] ^= 1;
        assert!(!genuine(b"MZ", &r));
    }
}
