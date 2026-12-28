// Filter data is never executable code. The lists inside ViewZero and the downloaded ones are
// checked as plain text and parsed here.
use super::*;
use crate::filters::{self, version, MAX};
use adblock::Engine;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock, Mutex, OnceLock, RwLock,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;
const BASE: [&str; 2] = [env!("EL_VERSION"), env!("EP_VERSION")];
struct Rules {
    engine: Engine,
    versions: [String; 2],
}
static RULES: OnceLock<RwLock<Rules>> = OnceLock::new();
// The downloaded lists.
static SAVED: OnceLock<PathBuf> = OnceLock::new();
static CHECKING: AtomicBool = AtomicBool::new(false);
static STATUS: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("Bundled lists".into()));
// Windows ships this decoder, so the download carries smaller data and no extra code.
pub fn unpack(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Storage::Compression::*;
    unsafe {
        let mut h = Default::default();
        if CreateDecompressor(COMPRESS_ALGORITHM_LZMS, null(), &mut h) == 0 {
            return None;
        }
        let mut size = 0;
        Decompress(
            h,
            data.as_ptr().cast(),
            data.len(),
            null_mut(),
            0,
            &mut size,
        );
        let mut out = vec![0u8; size];
        let mut done = 0;
        let ok = Decompress(
            h,
            data.as_ptr().cast(),
            data.len(),
            out.as_mut_ptr().cast(),
            size,
            &mut done,
        );
        CloseDecompressor(h);
        (ok != 0 && done == size && size > 0).then_some(out)
    }
}
fn built_in() -> Rules {
    let text = unpack(include_bytes!(concat!(env!("OUT_DIR"), "/filters.lzms"))).and_then(|b| String::from_utf8(b).ok());
    let (a, b) = text.as_deref().and_then(|t| t.split_once('\0')).expect("embedded filter lists");
    prepare(a.into(), b.into(), &BASE).expect("embedded filter lists")
}
// Only one of the two is read, so a start with downloaded lists does not prepare the others too.
fn rules() -> &'static RwLock<Rules> {
    RULES.get_or_init(|| {
        let saved = SAVED.get().and_then(read_cache).and_then(|(a, b)| prepare(a, b, &BASE));
        if saved.is_some() {
            *STATUS.lock().unwrap() = "Saved lists".into();
        }
        RwLock::new(saved.unwrap_or_else(built_in))
    })
}
pub fn inspect() -> ([String; 2], String) {
    let versions = RULES
        .get()
        .map(|r| r.read().unwrap().versions.clone())
        .unwrap_or_else(|| BASE.map(String::from));
    (versions, STATUS.lock().unwrap().clone())
}
pub fn matches(uri: &str, origin: &str, kind: &str, method: &str) -> bool {
    filters::blocks(&rules().read().unwrap().engine, uri, origin, kind, method)
}
pub fn popup(uri: &str, origin: &str) -> bool {
    filters::popup(&rules().read().unwrap().engine, uri, origin)
}
pub fn selectors(uri: &str, classes: &[String], ids: &[String]) -> Vec<String> {
    filters::selectors(&rules().read().unwrap().engine, uri, classes, ids)
}
fn prepare(a: String, b: String, current: &[impl AsRef<str>; 2]) -> Option<Rules> {
    let versions = [version(&a, "EasyList")?, version(&b, "EasyPrivacy")?];
    if versions.iter().zip(current).any(|(v, c)| v.as_str() < c.as_ref()) {
        return None;
    }
    Some(Rules { engine: filters::build(a, b)?, versions })
}
fn read_cache(path: &PathBuf) -> Option<(String, String)> {
    let mut payload = String::new();
    fs::File::open(path)
        .ok()?
        .take((2 * MAX + 2) as u64)
        .read_to_string(&mut payload)
        .ok()?;
    let (a, b) = payload.split_once('\0')?;
    Some((a.into(), b.into()))
}
fn save_cache(path: &PathBuf, a: &str, b: &str) -> bool {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&temp)?;
        f.write_all(a.as_bytes())?;
        f.write_all(&[0])?;
        f.write_all(b.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)
    })()
    .is_ok()
}
struct Net(*mut std::ffi::c_void);
impl Drop for Net {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
unsafe fn fetch(route: &str) -> Option<String> {
    String::from_utf8(download("easylist.to", 443, route, false, MAX, &|_| {})?).ok()
}
// Any port but 443 is a plain connection, for local tests.
pub unsafe fn download(
    host: &str,
    port: u16,
    route: &str,
    redirects: bool,
    most: usize,
    progress: &dyn Fn(usize),
) -> Option<Vec<u8>> {
    let start = Instant::now();
    let s = Net(WinHttpOpen(
        wide("ViewZero/0.4").as_ptr(),
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        null(),
        null(),
        0,
    ));
    if s.0.is_null() || WinHttpSetTimeouts(s.0, 10000, 35000, 35000, 35000) == 0 {
        return None;
    }
    let protocols = 0u32;
    WinHttpSetOption(
        s.0,
        WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
        (&protocols as *const u32).cast(),
        4,
    );
    // Where IPv6 is slow or broken, Windows then moves on to IPv4 at once.
    let quick = 1u32;
    WinHttpSetOption(
        s.0,
        WINHTTP_OPTION_IPV6_FAST_FALLBACK,
        (&quick as *const u32).cast(),
        4,
    );
    let c = Net(WinHttpConnect(s.0, wide(host).as_ptr(), port, 0));
    if c.0.is_null() {
        return None;
    }
    let r = Net(WinHttpOpenRequest(
        c.0,
        wide("GET").as_ptr(),
        wide(route).as_ptr(),
        null(),
        null(),
        null(),
        if port == 443 { WINHTTP_FLAG_SECURE } else { 0 },
    ));
    // Windows never follows a redirect from HTTPS to HTTP.
    let disable = WINHTTP_DISABLE_COOKIES
        | WINHTTP_DISABLE_AUTHENTICATION
        | if redirects { 0 } else { WINHTTP_DISABLE_REDIRECTS };
    if r.0.is_null()
        || WinHttpSetOption(
            r.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable as *const u32).cast(),
            4,
        ) == 0
        || WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0
        || WinHttpReceiveResponse(r.0, null_mut()) == 0
    {
        return None;
    }
    let mut status = 0u32;
    if WinHttpQueryHeaders(
        r.0,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        null(),
        (&mut status as *mut u32).cast(),
        &mut 4,
        null_mut(),
    ) == 0
        || status != 200
    {
        return None;
    }
    let mut bytes = vec![];
    let mut buf = [0u8; 32768];
    loop {
        let mut n = 0;
        if start.elapsed().as_secs() > if redirects { 900 } else { 80 }
            || WinHttpReadData(r.0, buf.as_mut_ptr().cast(), 32768, &mut n) == 0
            || bytes.len() + n as usize > most
        {
            return None;
        }
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n as usize]);
        progress(bytes.len());
    }
    Some(bytes)
}
fn refresh(path: &PathBuf) -> Option<&'static str> {
    let a = unsafe { fetch("/easylist/easylist.txt").or_else(|| fetch("/easylist/easylist.txt")) }
        .or_else(|| {
            eprintln!("EasyList fetch {:?}", std::io::Error::last_os_error());
            None
        })?;
    let b = unsafe {
        fetch("/easylist/easyprivacy.txt").or_else(|| fetch("/easylist/easyprivacy.txt"))
    }
    .or_else(|| {
        eprintln!("EasyPrivacy fetch {:?}", std::io::Error::last_os_error());
        None
    })?;
    #[cfg(test)]
    eprintln!(
        "Received {}, {} / {:?} {:?}",
        a.len(),
        b.len(),
        version(&a, "EasyList"),
        version(&b, "EasyPrivacy")
    );
    let current = rules().read().unwrap().versions.clone();
    let next = prepare(a.clone(), b.clone(), &current).or_else(|| {
        eprintln!("validation failed");
        None
    })?;
    if !save_cache(path, &a, &b) {
        eprintln!("cache write failed");
        return None;
    }
    *rules().write().unwrap() = next;
    Some("Up to date")
}
pub fn start(manual: bool) {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let auto = store::pref("updates");
    let path = profiles::root().join("lists.txt");
    let _ = SAVED.set(path.clone());
    std::thread::spawn(move || {
        rules();
        let fresh = path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok()?.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(4 * 86400));
        if !private() && (manual || auto && !fresh) {
            *STATUS.lock().unwrap() = "Updating…".into();
            let msg = refresh(&path).unwrap_or("Update failed · previous lists active");
            *STATUS.lock().unwrap() = msg.into();
        }
        CHECKING.store(false, Ordering::Release);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_filters() {
        let ads = "https://ads.tiktok.com/i18n/x.js";
        assert!(matches(ads, "https://example.org/", "script", "GET"));
        assert!(!matches(ads, "https://ads.tiktok.com/", "script", "GET"));
        assert!(!matches("https://www.tiktok.com/embed.js", "https://example.org/", "script", "GET"));
        let site = "https://1337x.to/search/a/1/";
        assert!(popup("https://adspredictiv.com/x", "https://example.org/"));
        assert!(popup("https://unknown-advert.example/", site));
        assert!(!popup("https://1337x.to/torrent/1/", site));
        assert!(!popup("https://accounts.google.com/", "https://example.org/"));
        let t = Instant::now();
        rules();
        eprintln!("Filter startup {:?}", t.elapsed());
        let src = "https://www.example.org/";
        assert!(matches(
            "https://ads.doubleclick.net/pagead/ad.js",
            src,
            "script",
            "GET"
        ));
        assert!(matches(
            "https://www.google-analytics.com/analytics.js",
            src,
            "script",
            "GET"
        ));
        assert!(!matches(
            "https://www.example.org/main.js",
            src,
            "script",
            "GET"
        ));
        assert!(version("<html>", "EasyList").is_none());
        let t = Instant::now();
        for _ in 0..10000 {
            std::hint::black_box(matches(
                "https://www.example.org/main.js",
                src,
                "script",
                "GET",
            ));
        }
        eprintln!("10k network decisions {:?}", t.elapsed());
    }
    #[test]
    #[ignore = "fetches public list updates"]
    fn live_update() {
        let path = std::env::temp_dir().join(format!("vz-{}.txt", std::process::id()));
        assert!(refresh(&path).is_some());
        let (a, b) = read_cache(&path).unwrap();
        assert!(prepare(a, b, &BASE).is_some());
        assert!(prepare("bad".into(), "bad".into(), &BASE).is_none());
        std::fs::remove_file(path).unwrap();
    }
}
