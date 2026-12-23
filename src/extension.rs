// Chrome extensions. The web engine can run them but has no store and no buttons, so ViewZero
// downloads them from Google, checks the signature, asks, and shows their windows itself.
use super::*;
use serde_json::Value;
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows_sys::Win32::Security::Cryptography::*;
pub const CHANGED: u32 = WM_APP + 15;
pub const STORE: &str = "https://chromewebstore.google.com/category/extensions";
const STORE_PAGE: &str = include_str!("store_page.js");
const LEFT: usize = 9;
const TABS: &str = include_str!("extension.js");
const LARGEST: usize = 120 * 1024 * 1024;

#[derive(Clone, Default)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub on: bool,
    pub popup: Option<String>,
    pub options: Option<String>,
    pub access: Vec<String>,
    // What an update can do that the version here cannot.
    pub added: Vec<String>,
    folder: PathBuf,
}
enum Job {
    Add(Extension),
    Enable(String, bool),
    Remove(String),
    // Browsing data, from a moment on.
    Clear(COREWEBVIEW2_BROWSING_DATA_KINDS, u64),
}
thread_local! {
    static LIST: RefCell<Option<Vec<Extension>>> = const { RefCell::new(None) };
    // Downloaded and unpacked, but not yet accepted by the person.
    static ASKED: RefCell<Vec<Extension>> = const { RefCell::new(vec![]) };
    static JOBS: RefCell<Vec<Job>> = const { RefCell::new(vec![]) };
    static HELPER: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    static HOST: Cell<HWND> = const { Cell::new(null_mut()) };
    static SHOWN: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    // Those with a newer version in the store.
    static NEWER: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static NOTE: RefCell<String> = const { RefCell::new(String::new()) };
}
enum News {
    Progress(String),
    Ready(Vec<Extension>, String),
    Newer(Vec<String>),
}
static NEWS: Mutex<Vec<News>> = Mutex::new(vec![]);
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use std::sync::atomic::Ordering::AcqRel;

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}
// The extension that a page of the Chrome Web Store is about.
pub fn offered(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || u.host_str() != Some("chromewebstore.google.com") {
        return None;
    }
    let mut parts = u.path_segments()?;
    if parts.next() != Some("detail") {
        return None;
    }
    parts.find(|p| valid(p)).map(str::to_owned)
}
// Gives the button on the store's page its name, now and when the page changes.
pub fn store_page(web: &ICoreWebView2) {
    unsafe {
        let mut uri = PWSTR::null();
        if private() || web.Source(&mut uri).is_err() {
            return;
        }
        if take_pwstr(uri).starts_with("https://chromewebstore.google.com/") {
            let known: Vec<_> = list().into_iter().map(|e| e.id).collect();
            let script = format!("{}({})", STORE_PAGE.trim_end(), Value::from(known));
            let _ = web.ExecuteScript(
                PCWSTR(wide(&script).as_ptr()),
                &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
    }
}
fn folder() -> PathBuf {
    profiles::folder().join("Extensions")
}
pub fn note() -> String {
    NOTE.with_borrow(|n| n.clone())
}
pub fn list() -> Vec<Extension> {
    if private() {
        return vec![];
    }
    LIST.with_borrow_mut(|l| l.get_or_insert_with(read_all).clone())
}
fn read_all() -> Vec<Extension> {
    let mut out = vec![];
    for dir in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let id = dir.file_name().to_string_lossy().into_owned();
        if valid(&id) {
            // An update leaves the old version behind until the next start.
            let mut all: Vec<_> = std::fs::read_dir(dir.path())
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|v| describe(&id, &v.path()))
                .collect();
            all.sort_by_key(|e| numbers(&e.version));
            if let Some(e) = all.pop() {
                for old in all {
                    let _ = std::fs::remove_dir_all(old.folder);
                }
                out.push(e);
            }
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}
fn numbers(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}
fn json(file: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}
// Chrome allows one to four numbers with dots. The maker of an extension writes this text, and it
// becomes the name of a folder.
fn proper(version: &str) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() <= 4 && parts.iter().all(|p| (1..=9).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}
// Where a version is kept. Never outside the folder of its extension, whatever its name is.
fn home(base: &Path, id: &str, version: &str) -> Option<PathBuf> {
    use std::path::Component::Normal;
    let mut parts = Path::new(version).components();
    let one = matches!((parts.next(), parts.next()), (Some(Normal(n)), None) if n == version);
    (valid(id) && one && !version.contains(':')).then(|| base.join(id).join(version))
}
fn describe(id: &str, dir: &Path) -> Option<Extension> {
    let m = json(&dir.join("manifest.json"))?;
    let inside = |v: &Value| v.as_str().map(|s| s.trim_start_matches('/').to_owned());
    let action = ["action", "browser_action", "page_action"]
        .iter()
        .find_map(|k| inside(&m[*k]["default_popup"]))
        .filter(|p| !p.is_empty());
    Some(Extension {
        added: vec![],
        id: id.into(),
        name: name(&m, dir),
        version: m["version"].as_str()?.into(),
        on: !store::pref(&format!("off:{id}")),
        popup: action,
        options: inside(&m["options_ui"]["page"]).or_else(|| inside(&m["options_page"])),
        access: access(&m),
        folder: dir.into(),
    })
}
fn name(m: &Value, dir: &Path) -> String {
    let raw = m["name"].as_str().unwrap_or("Extension");
    let found = raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")).and_then(|key| {
        let locale = m["default_locale"].as_str()?;
        if locale.contains(['/', '\\', '.']) {
            return None;
        }
        let texts = json(&dir.join("_locales").join(locale).join("messages.json"))?;
        let entry = texts.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        entry.1["message"].as_str().map(str::to_owned)
    });
    let name = found.unwrap_or_else(|| raw.into());
    name.chars().filter(|c| !c.is_control()).take(80).collect()
}
// What the extension may do, in words.
fn asks(m: &Value) -> Vec<&str> {
    let mut all: Vec<&str> = vec![];
    for list in ["permissions", "host_permissions"] {
        all.extend(m[list].as_array().into_iter().flatten().filter_map(Value::as_str));
    }
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        all.extend(script["matches"].as_array().into_iter().flatten().filter_map(Value::as_str));
    }
    all
}
// What a newer version can do that the old one could not.
fn gained(old: &Value, new: &Value) -> Vec<String> {
    let host = |p: &str| p.split_once("://").map(|(_, r)| r.split('/').next().unwrap_or("").to_owned());
    let had = asks(old);
    let hosts: Vec<_> = had.iter().filter_map(|p| host(p)).collect();
    let all = had.contains(&"<all_urls>") || hosts.iter().any(|h| h == "*");
    let more: Vec<_> = asks(new)
        .into_iter()
        .filter(|p| match host(p) {
            Some(h) => !all && !hosts.contains(&h),
            None if *p == "<all_urls>" => !all,
            None => !had.contains(p),
        })
        .collect();
    let mut out = access(&serde_json::json!({ "permissions": more }));
    out.retain(|s| s != HARMLESS);
    out
}
const HARMLESS: &str = "Nothing that needs a warning";
fn access(m: &Value) -> Vec<String> {
    let all = asks(m);
    let mut out = vec![];
    let mut sites: Vec<&str> = all
        .iter()
        .filter_map(|p| p.split_once("://").map(|(_, r)| r.split('/').next().unwrap_or("")))
        .collect();
    sites.sort_unstable();
    sites.dedup();
    if all.contains(&"<all_urls>") || sites.contains(&"*") {
        out.push("Read and change everything on all websites".to_string());
    } else if sites.len() == 1 {
        out.push(format!("Read and change everything on {}", sites[0].trim_start_matches("*.")));
    } else if !sites.is_empty() {
        out.push(format!("Read and change everything on {} websites", sites.len()));
    }
    for (key, words) in [
        ("debugger", "Control the browser"),
        ("nativeMessaging", "Work with other programs on this PC"),
        ("history", "See and change your browsing history"),
        ("tabs", "See the addresses of your open tabs"),
        ("webNavigation", "See which pages you visit"),
        ("cookies", "Read cookies, which keep you signed in"),
        ("clipboardRead", "Read what you copy"),
        ("bookmarks", "See and change bookmarks"),
        ("downloads", "Manage downloads"),
        ("proxy", "Change how you connect to the internet"),
        ("privacy", "Change privacy settings"),
        ("management", "Manage other extensions"),
        ("geolocation", "Know your location"),
        ("declarativeNetRequest", "Block content on pages"),
    ] {
        if all.contains(&key) {
            out.push(words.into());
        }
    }
    if out.is_empty() {
        out.push(HARMLESS.into());
    }
    out
}

// ---- Download and signature
fn field<'a>(data: &mut &'a [u8]) -> Option<(u64, &'a [u8])> {
    fn number(data: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let (b, rest) = data.split_first()?;
            *data = rest;
            n |= ((b & 127) as u64) << shift;
            if b & 128 == 0 {
                return Some(n);
            }
        }
        None
    }
    let tag = number(data)?;
    // Every field of this format is a block of bytes.
    if tag & 7 != 2 {
        return None;
    }
    let n = usize::try_from(number(data)?).ok()?;
    let block = data.get(..n)?;
    *data = &data[n..];
    Some((tag >> 3, block))
}
fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    let size = u32::try_from(data.len()).ok()?;
    let code = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), size, out.as_mut_ptr(), 32)
    };
    (code == 0).then_some(out)
}
fn signed(key: &[u8], hash: &[u8; 32], signature: &[u8]) -> bool {
    unsafe {
        let mut info: *mut CERT_PUBLIC_KEY_INFO = null_mut();
        let mut size = 0;
        if CryptDecodeObjectEx(
            X509_ASN_ENCODING,
            X509_PUBLIC_KEY_INFO,
            key.as_ptr(),
            key.len() as u32,
            CRYPT_DECODE_ALLOC_FLAG,
            null(),
            (&mut info as *mut *mut CERT_PUBLIC_KEY_INFO).cast(),
            &mut size,
        ) == 0
        {
            return false;
        }
        let mut handle = null_mut();
        let ok = CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, 0, null(), &mut handle) != 0;
        windows_sys::Win32::Foundation::LocalFree(info.cast());
        if !ok {
            return false;
        }
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let code = BCryptVerifySignature(
            handle,
            (&padding as *const BCRYPT_PKCS1_PADDING_INFO).cast(),
            hash.as_ptr(),
            32,
            signature.as_ptr(),
            signature.len() as u32,
            BCRYPT_PAD_PKCS1,
        );
        BCryptDestroyKey(handle);
        code == 0
    }
}
fn id_of(hash: &[u8]) -> String {
    hash[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}
// Returns the public key and the zip file, only when the file is what its maker signed.
fn open(data: &[u8], id: &str) -> Option<(Vec<u8>, usize)> {
    let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    if data.get(..4)? != b"Cr24" || word(4)? != 3 {
        return None;
    }
    let start = word(8)?.checked_add(12)?;
    let mut head = data.get(12..start)?;
    let (mut proofs, mut about) = (vec![], &[][..]);
    while !head.is_empty() {
        match field(&mut head)? {
            (2, proof) => proofs.push(proof),
            (10000, signed) => about = signed,
            _ => {}
        }
    }
    let mut message = b"CRX3 SignedData\0".to_vec();
    message.extend((about.len() as u32).to_le_bytes());
    message.extend(about);
    message.extend(&data[start..]);
    let hash = sha256(&message)?;
    proofs.into_iter().find_map(|mut proof| {
        let (mut key, mut signature) = (&[][..], &[][..]);
        while !proof.is_empty() {
            match field(&mut proof)? {
                (1, k) => key = k,
                (2, s) => signature = s,
                _ => {}
            }
        }
        (id_of(&sha256(key)?) == id && signed(key, &hash, signature)).then(|| (key.to_vec(), start))
    })
}
fn base64(data: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
fn unpack(data: &[u8], id: &str, base: &Path) -> std::result::Result<Extension, &'static str> {
    let (key, start) = open(data, id).ok_or("Its signature is not valid, so it was not added.")?;
    let dir = base.join(format!("new-{id}"));
    let _ = std::fs::remove_dir_all(&dir);
    let step = || -> Option<Extension> {
        std::fs::create_dir_all(&dir).ok()?;
        let zip = base.join(format!("new-{id}.zip"));
        std::fs::write(&zip, &data[start..]).ok()?;
        // Windows brings this tool. It refuses paths that leave the folder.
        let tar = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\tar.exe");
        let done = std::process::Command::new(tar)
            .arg("-xf")
            .arg(&zip)
            .arg("-C")
            .arg(&dir)
            .creation_flags(0x0800_0000)
            .status();
        let _ = std::fs::remove_file(&zip);
        if !done.ok()?.success() {
            return None;
        }
        // The engine refuses this folder, and it only matters to the store.
        let _ = std::fs::remove_dir_all(dir.join("_metadata"));
        // With its key the extension keeps the id it has in the store.
        let file = dir.join("manifest.json");
        let mut m = json(&file)?;
        m["key"] = base64(&key).into();
        // The correction has to run before the extension's own background program.
        if let Some(worker) = m["background"]["service_worker"].as_str().map(str::to_owned) {
            // Never write outside the folder of the extension.
            if worker.contains("..") || worker.contains(['\\', ':']) {
                return None;
            }
            let (place, own) = worker.rsplit_once('/').unwrap_or(("", &worker));
            let quoted = Value::from(format!("./{own}"));
            let start = if m["background"]["type"] == "module" {
                std::fs::write(dir.join(place.trim_start_matches('/')).join("viewzero-tabs.js"), TABS).ok()?;
                format!("import \"./viewzero-tabs.js\";\nimport {quoted};\n")
            } else {
                format!("{TABS}\nimportScripts({quoted});\n")
            };
            let place = place.trim_start_matches('/');
            std::fs::write(dir.join(place).join("viewzero-start.js"), start).ok()?;
            m["background"]["service_worker"] =
                format!("{place}/viewzero-start.js").trim_start_matches('/').into();
        }
        std::fs::write(&file, m.to_string()).ok()?;
        describe(id, &dir)
    };
    let problem = match step() {
        Some(e) if proper(&e.version) => return Ok(e),
        Some(_) => "This extension is damaged, so it was not added.",
        None => "It could not be unpacked.",
    };
    let _ = std::fs::remove_dir_all(&dir);
    Err(problem)
}
fn engine_version() -> String {
    let mut v = PWSTR::null();
    unsafe {
        let _ = GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut v);
        take_pwstr(v).split(' ').next().unwrap_or_default().into()
    }
}
fn get(id: &str, engine: &str, base: &Path, progress: &dyn Fn(usize)) -> std::result::Result<Extension, &'static str> {
    let route = format!("/service/update2/crx?response=redirect&prodversion={engine}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    let data = unsafe { lists::download("clients2.google.com", 443, &route, true, LARGEST, progress) }
        .filter(|d| !d.is_empty())
        .ok_or("The Chrome Web Store did not send it.")?;
    unpack(&data, id, base)
}
fn tell(window: usize, news: News) {
    NEWS.lock().unwrap().push(news);
    unsafe { PostMessageW(window as HWND, CHANGED, 0, 0) };
}
// Asks the store which of these have a newer version. The answer is small, nothing else is
// downloaded. Nothing comes back when the store did not answer.
fn newer(old: &[(String, Vec<u32>)], engine: &str) -> Option<Vec<String>> {
    let mut all = vec![];
    for some in old.chunks(20) {
        let mut route = format!("/service/update2/crx?response=updatecheck&prodversion={engine}&acceptformat=crx3");
        for (id, version) in some {
            let version: Vec<_> = version.iter().map(u32::to_string).collect();
            route += &format!("&x=id%3D{id}%26v%3D{}%26uc", version.join("."));
        }
        let data = unsafe { lists::download("clients2.google.com", 443, &route, true, 1 << 20, &|_| {}) }?;
        all.extend(offers(&String::from_utf8_lossy(&data), some)?);
    }
    Some(all)
}
fn offers(answer: &str, old: &[(String, Vec<u32>)]) -> Option<Vec<String>> {
    if !answer.contains("<gupdate") {
        return None;
    }
    let value = |s: &str, name: &str| {
        Some(s.split_once(&format!(" {name}=\""))?.1.split_once('"')?.0.to_owned())
    };
    let apps = answer.split("<app ").skip(1).filter_map(|app| {
        let id = value(&format!(" {app}"), "appid")?;
        let version = numbers(&value(app.split_once("<updatecheck")?.1, "version")?);
        old.iter().any(|(i, v)| *i == id && *v < version).then_some(id)
    });
    Some(apps.collect())
}
fn versions() -> Vec<(String, Vec<u32>)> {
    list().into_iter().map(|e| (e.id, numbers(&e.version))).collect()
}
// Once after each start, a moment later so that it does not slow the start down.
pub fn check() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if private() || !store::pref("ext_updates") || DONE.replace(true) {
        return;
    }
    let (old, window) = (versions(), hwnd() as usize);
    if old.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        if let Some(ids) = newer(&old, &engine_version()).filter(|n| !n.is_empty()) {
            tell(window, News::Newer(ids));
        }
    });
}
pub fn waiting() -> Vec<String> {
    NEWER.with_borrow(|n| n.clone())
}
// Downloads one extension, or newer versions of those that are here.
pub fn fetch(ids: Vec<String>, update: bool) {
    if private() || ids.is_empty() || !ids.iter().all(|i| valid(i)) || BUSY.swap(true, AcqRel) {
        return;
    }
    forget();
    let (window, engine, base) = (hwnd() as usize, engine_version(), folder());
    let old = versions();
    NOTE.set(if update { "Looking for updates…" } else { "Downloading…" }.into());
    std::thread::spawn(move || {
        let (mut ready, mut note) = (vec![], String::new());
        let last = Cell::new(0);
        let ids = if update { newer(&old, &engine).unwrap_or(ids) } else { ids };
        for id in &ids {
            let result = get(id, &engine, &base, &|n| {
                if n / 1_000_000 != last.replace(n / 1_000_000) {
                    tell(window, News::Progress(format!("Downloading… {} MB", n / 1_000_000)));
                }
            });
            match result {
                Ok(e) if update && old.iter().any(|(i, v)| i == id && *v >= numbers(&e.version)) => {
                    let _ = std::fs::remove_dir_all(e.folder);
                }
                Ok(e) => ready.push(e),
                Err(why) => note = why.into(),
            }
        }
        if update && ready.is_empty() && note.is_empty() {
            note = "Everything is up to date.".into();
        }
        BUSY.store(false, std::sync::atomic::Ordering::Release);
        tell(window, News::Ready(ready, note));
    });
}
pub fn news() {
    for n in std::mem::take(&mut *NEWS.lock().unwrap()) {
        match n {
            News::Progress(p) => NOTE.set(p),
            News::Newer(ids) => {
                NEWER.set(ids);
                layout();
            }
            News::Ready(mut found, note) => {
                let here = list();
                for e in &mut found {
                    if let Some(old) = here.iter().find(|o| o.id == e.id) {
                        let read = |x: &Extension| json(&x.folder.join("manifest.json")).unwrap_or_default();
                        e.added = gained(&read(old), &read(e));
                    }
                }
                NOTE.set(note);
                ASKED.set(found);
                if asked().is_some() {
                    panel::ask_extension();
                }
            }
        }
    }
    panel::refresh_extensions();
}
pub fn asked() -> Option<Extension> {
    ASKED.with_borrow(|a| a.first().cloned())
}
pub fn left() -> usize {
    ASKED.with_borrow(|a| a.len())
}
// Those that ask for nothing new.
pub fn easy() -> usize {
    ASKED.with_borrow(|a| a.iter().filter(|e| e.added.is_empty()).count())
}
// The one in front stays as it is. The dot keeps showing that it has an update.
pub fn skip() {
    if left() > 0 {
        let e = ASKED.with_borrow_mut(|a| a.remove(0));
        let _ = std::fs::remove_dir_all(e.folder);
    }
}
// Installs all that ask for nothing new. The others still need their own answer.
pub fn accept_all() {
    let (more, fine): (Vec<_>, Vec<_>) = ASKED.take().into_iter().partition(|e| !e.added.is_empty());
    let n = fine.len();
    ASKED.set(fine);
    (0..n).for_each(|_| accept());
    ASKED.set(more);
}
pub fn known(id: &str) -> bool {
    list().iter().any(|e| e.id == id)
}
pub fn forget() {
    for e in ASKED.take() {
        let _ = std::fs::remove_dir_all(e.folder);
    }
}
pub fn accept() {
    let Some(mut e) = ASKED.with_borrow_mut(|a| (!a.is_empty()).then(|| a.remove(0))) else {
        return;
    };
    let Some(place) = home(&folder(), &e.id, &e.version) else {
        let _ = std::fs::remove_dir_all(&e.folder);
        NOTE.set("This extension is damaged, so it was not added.".into());
        return;
    };
    let _ = std::fs::remove_dir_all(&place);
    let moved = std::fs::create_dir_all(folder().join(&e.id))
        .and_then(|_| std::fs::rename(&e.folder, &place));
    if moved.is_err() {
        let _ = std::fs::remove_dir_all(&e.folder);
        NOTE.set("It could not be saved.".into());
        return;
    }
    NEWER.with_borrow_mut(|n| n.retain(|id| *id != e.id));
    e.folder = place;
    if store::pref(&format!("off:{}", e.id)) {
        store::flip(&format!("off:{}", e.id));
    }
    NOTE.set(format!("Adding {}…", e.name));
    queue(Job::Add(e));
}
pub fn toggle(id: &str) {
    store::flip(&format!("off:{id}"));
    LIST.take();
    queue(Job::Enable(id.into(), !store::pref(&format!("off:{id}"))));
}
pub fn clear(kinds: COREWEBVIEW2_BROWSING_DATA_KINDS, from: u64) {
    queue(Job::Clear(kinds, from));
}
pub fn failed() {
    let jobs = JOBS.take();
    if jobs.iter().any(|j| matches!(j, Job::Clear(..))) {
        clear::finished(false);
    }
    if !jobs.is_empty() {
        done("The web engine did not start.");
    }
}
pub fn remove(id: &str) {
    NEWER.with_borrow_mut(|n| n.retain(|i| i != id));
    queue(Job::Remove(id.into()));
}

// ---- The engine
fn queue(job: Job) {
    JOBS.with_borrow_mut(|j| j.push(job));
    unsafe { work() };
}
// The list of extensions belongs to the profile, and only a page gives access to that.
pub unsafe fn work() {
    if JOBS.with_borrow(|j| j.is_empty()) {
        return;
    }
    let page = any_page();
    if let Some(page) = page {
        for job in JOBS.take() {
            let clearing = matches!(job, Job::Clear(..));
            if run(&page, job).is_err() {
                done("The web engine refused this.");
                if clearing {
                    clear::finished(false);
                }
            }
        }
        return;
    }
    let Some(env) = ENV.with_borrow(|e| e.clone()) else {
        // Comes back here as soon as the engine is ready.
        warm();
        return;
    };
    let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(|_, c| {
        if c.is_none() {
            failed();
            return Ok(());
        }
        if let Some(Ok(page)) = c.as_ref().map(|c| c.CoreWebView2()) {
            stray::watch(&page);
        }
        HELPER.set(c);
        work();
        Ok(())
    }));
    if env.CreateCoreWebView2Controller(Window(hwnd()), &made).is_err() {
        failed();
    }
}
fn close_helper() {
    if let Some(c) = HELPER.take() {
        unsafe {
            let _ = c.Close();
        }
    }
}
pub fn any_page() -> Option<ICoreWebView2> {
    unsafe { actions::page().or_else(|| HELPER.with_borrow(|h| h.as_ref()?.CoreWebView2().ok())) }
}
// An extension may show a last page after it was removed, and the engine has to live until then.
const LAST: usize = 16;
unsafe extern "system" fn last(win: HWND, _: u32, id: usize, _: u32) {
    KillTimer(win, id);
    close_helper();
}
fn done(note: &str) {
    NOTE.set(note.into());
    LIST.take();
    if HELPER.with_borrow(|h| h.is_some()) {
        unsafe { SetTimer(hwnd(), LAST, 4000, Some(last)) };
    }
    if let Some(page) = actions::page() {
        store_page(&page);
    }
    panel::refresh_extensions();
    redraw();
}
unsafe fn run(page: &ICoreWebView2, job: Job) -> WinResult<()> {
    let profile = page.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile7>()?;
    let (id, job) = match job {
        Job::Add(e) => {
            let place = e.folder.clone();
            return profile.AddBrowserExtension(
                PCWSTR(wide(&place.to_string_lossy()).as_ptr()),
                &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, _| {
                    if result.is_ok() {
                        done("Added. Reload open pages to use it there.");
                    } else {
                        let _ = std::fs::remove_dir_all(&e.folder);
                        done("It does not work with this web engine.");
                    }
                    Ok(())
                })),
            );
        }
        Job::Clear(kinds, from) => {
            let end = ClearBrowsingDataCompletedHandler::create(Box::new(|result| {
                close_helper();
                clear::finished(result.is_ok());
                Ok(())
            }));
            if from == 0 {
                return profile.ClearBrowsingData(kinds, &end);
            }
            return profile.ClearBrowsingDataInTimeRange(kinds, from as f64, f64::MAX, &end);
        }
        Job::Enable(ref id, _) | Job::Remove(ref id) => (id.clone(), job),
    };
    profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
        move |_, all| {
            let mut n = 0;
            if let Some(all) = &all {
                all.Count(&mut n)?;
            }
            for i in 0..n {
                let e = all.as_ref().unwrap().GetValueAtIndex(i)?;
                let mut found = PWSTR::null();
                e.Id(&mut found)?;
                if take_pwstr(found) == id {
                    return match job {
                        Job::Enable(_, on) => e.Enable(
                            on,
                            &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| {
                                done("Reload open pages to see the change.");
                                Ok(())
                            })),
                        ),
                        _ => {
                            let id = id.clone();
                            e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
                                move |_| {
                                    let _ = std::fs::remove_dir_all(folder().join(&id));
                                    done("Removed.");
                                    Ok(())
                                },
                            )))
                        }
                    };
                }
            }
            // The profile was cleared by hand, or the extension never got in.
            if let Job::Remove(_) = job {
                let _ = std::fs::remove_dir_all(folder().join(&id));
                done("Removed.");
            } else if let Some(e) = list().into_iter().find(|e| e.id == id) {
                queue(Job::Add(e));
            }
            Ok(())
        },
    )))
}

// ---- The window of an extension
pub fn show(id: &str, page: &str, large: bool) {
    let url = format!("chrome-extension://{id}/{page}");
    if ENV.with_borrow(|e| e.is_none()) {
        NOTE.set("Open a website first, then try again.".into());
        warm();
        return;
    }
    unsafe { open_window(url, large) }
}
pub fn close() {
    let win = HOST.replace(null_mut());
    if let Some(c) = SHOWN.take() {
        unsafe {
            let _ = c.Close();
        }
    }
    if !win.is_null() {
        unsafe { DestroyWindow(win) };
    }
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        // A question from the engine, or a file dialog, belongs to this window. Anything else
        // in front means the person is done here.
        WM_ACTIVATE => {
            if w & 65535 == 0 {
                SetTimer(win, LEFT, 150, None);
            } else {
                KillTimer(win, LEFT);
            }
        }
        WM_TIMER if w == LEFT => {
            // Tests run while someone else uses the PC.
            if cfg!(debug_assertions) && std::env::var_os("VZ_KEEP_OPEN").is_some() {
                return 0;
            }
            let front = GetForegroundWindow();
            // Nothing is in front for a moment while windows change places.
            if !front.is_null() && front != win {
                let mut owner = front;
                while !owner.is_null() && owner != win {
                    owner = GetWindow(owner, GW_OWNER);
                }
                if owner.is_null() {
                    KillTimer(win, LEFT);
                    close();
                }
            }
        }
        WM_CLOSE => close(),
        WM_SIZE => fill(),
        _ => return DefWindowProcW(win, m, w, l),
    }
    0
}
unsafe fn fill() {
    let mut r = RECT::default();
    GetClientRect(HOST.get(), &mut r);
    SHOWN.with_borrow(|c| {
        if let Some(c) = c {
            let _ = c.SetBounds(windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: r.right,
                bottom: r.bottom,
            });
        }
    });
}
// Keeps the right edge below the button and the window on the screen.
unsafe fn place(w: i32, h: i32) {
    let width = dimensions().0;
    // A page taller than the window needs room for its scroll bar.
    let w = if h > 600 { w + 17 } else { w };
    let (w, h) = (w.clamp(120, 800), h.clamp(60, 600));
    let mut at = POINT { x: px((row(width) - 140 - w).max(8)), y: px(bar() + 3) };
    ClientToScreen(hwnd(), &mut at);
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(MonitorFromWindow(hwnd(), MONITOR_DEFAULTTONEAREST), &mut screen) != 0 {
        let r = screen.rcWork;
        at.x = at.x.min(r.right - px(w)).max(r.left);
        at.y = at.y.min(r.bottom - px(h)).max(r.top);
    }
    SetWindowPos(HOST.get(), null_mut(), at.x, at.y, px(w), px(h), SWP_NOZORDER | SWP_NOACTIVATE);
}
unsafe fn open_window(url: String, large: bool) {
    close();
    let class = windows::core::w!("ViewZeroExtension").0;
    // Registering it a second time fails, which is fine.
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: class,
        ..Default::default()
    });
    let title = windows::core::w!("ViewZero extension").0;
    let module = GetModuleHandleW(null());
    let win = CreateWindowExW(WS_EX_TOOLWINDOW, class, title, WS_POPUP, 0, 0, 10, 10, hwnd(), null_mut(), module, null());
    if win.is_null() {
        return;
    }
    HOST.set(win);
    let corner = 2u32;
    DwmSetWindowAttribute(win, 33, (&corner as *const u32).cast(), 4);
    if large {
        place(800, 600);
    } else {
        place(360, 420);
    }
    ShowWindow(win, SW_SHOW);
    SetFocus(win);
    let Some(env) = ENV.with_borrow(|e| e.clone()) else { return };
    let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, c| {
        let Some(c) = c else { return Ok(()) };
        if HOST.get() != win {
            return c.Close();
        }
        let web = c.CoreWebView2()?;
        SHOWN.set(Some(c.clone()));
        fill();
        listen(&web, &url, large)?;
        let (page, c, url) = (web.clone(), c.clone(), url.clone());
        web.AddScriptToExecuteOnDocumentCreated(
            PCWSTR(wide(TABS).as_ptr()),
            &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| {
                page.Navigate(PCWSTR(wide(&url).as_ptr()))?;
                c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
            })),
        )
    }));
    let _ = env.CreateCoreWebView2Controller(Window(win), &made);
}
const SIZE: &str = "(()=>{const b=document.body,d=document.documentElement;if(!b)return[0,0];const s=getComputedStyle(b);return[Math.max(b.offsetWidth+parseFloat(s.marginLeft)+parseFloat(s.marginRight),d.scrollWidth>innerWidth?d.scrollWidth:0),Math.max(b.offsetHeight+parseFloat(s.marginTop)+parseFloat(s.marginBottom),b.scrollHeight>innerHeight?b.scrollHeight:0)].map(Math.ceil)})()";
unsafe fn listen(web: &ICoreWebView2, home: &str, large: bool) -> WinResult<()> {
    let mut token = 0;
    let own = home.split('/').take(3).collect::<Vec<_>>().join("/") + "/";
    let mine = own.clone();
    // Only the extension's own pages belong here. Websites open in a tab.
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut uri = PWSTR::null();
            a.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            if !url.starts_with(&mine) && !site::blank(&url) {
                a.SetCancel(true)?;
                visit(url);
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |w, a| {
            let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
            let mut uri = PWSTR::null();
            a.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            if url.starts_with(&own) {
                w.Navigate(PCWSTR(wide(&url).as_ptr()))?;
            } else {
                visit(url);
            }
            a.SetHandled(true)
        })),
        &mut token,
    )?;
    web.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(|_, _| {
            PostMessageW(HOST.get(), WM_CLOSE, 0, 0);
            Ok(())
        })),
        &mut token,
    )?;
    if !large {
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, _| {
                // Many of these pages fill in over the first second.
                for (n, wait) in [(1, 60), (2, 400), (3, 1200)] {
                    SetTimer(HOST.get(), n, wait, Some(measure));
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
unsafe extern "system" fn measure(win: HWND, _: u32, id: usize, _: u32) {
    KillTimer(win, id);
    let web = SHOWN.with_borrow(|c| c.as_ref().and_then(|c| c.CoreWebView2().ok()));
    if let Some(web) = web.filter(|_| win == HOST.get()) {
        let _ = web.ExecuteScript(
            PCWSTR(wide(SIZE).as_ptr()),
            &ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
                if let Ok((w, h)) = serde_json::from_str::<(i32, i32)>(&r) {
                    if w > 0 && h > 20 && win == HOST.get() {
                        place(w, h);
                    }
                }
                Ok(())
            })),
        );
    }
}
fn visit(url: String) {
    if allowed(&url) {
        post(Event::Open(url));
        unsafe { PostMessageW(HOST.get(), WM_CLOSE, 0, 0) };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    // A version such as "..\\..\\Documents" once made accept() delete that folder.
    #[test]
    fn a_version_stays_in_its_folder() {
        let (base, id) = (Path::new("C:\\Data\\Extensions"), "a".repeat(32));
        for good in ["1", "1.2.10", "0.0.0.1", "2026.1223.7.65535"] {
            assert!(proper(good), "{good}");
            assert_eq!(home(base, &id, good), Some(base.join(&id).join(good)));
        }
        for bad in [
            "", ".", "..", "../x", "..\\..\\x", "1/2", "1\\2", "1/", "./1", "C:\\Users", "C:x", "C:", "/x", "\\\\server\\x", "1:x",
        ] {
            assert!(!proper(bad), "{bad}");
            assert_eq!(home(base, &id, bad), None, "{bad}");
        }
        for bad in ["1.2.3.4.5", "1..2", "1.", ".1", "1.2 beta", "-1", "1234567890", "\u{661}"] {
            assert!(!proper(bad), "{bad}");
        }
        assert_eq!(home(base, "..", "1"), None);
    }
    #[test]
    fn finds_store_pages() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        let page = format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en");
        assert_eq!(offered(&page).as_deref(), Some(id));
        for bad in [
            format!("https://chromewebstore.google.com.evil.example/detail/x/{id}"),
            format!("http://chromewebstore.google.com/detail/x/{id}"),
            format!("https://chromewebstore.google.com/search/{id}"),
            "https://chromewebstore.google.com/detail/x/short".into(),
        ] {
            assert_eq!(offered(&bad), None, "{bad}");
        }
    }
    #[test]
    fn finds_newer_versions() {
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        let old = vec![(a.clone(), vec![1, 9]), (b.clone(), vec![2, 0])];
        let app = |id: &str, check: &str| format!("<app appid=\"{id}\" status=\"ok\"><updatecheck {check}/></app>");
        let one = app(&a, "codebase=\"https://x\" status=\"ok\" version=\"1.10\"");
        let answer = format!("<?xml version=\"1.0\"?><gupdate>{one}{}</gupdate>", app(&b, "status=\"noupdate\""));
        assert_eq!(offers(&answer, &old), Some(vec![a]));
        assert_eq!(offers("<html>", &old), None);
    }
    #[test]
    fn explains_access() {
        let m = serde_json::json!({"permissions": ["storage", "tabs"], "host_permissions": ["*://*/*"]});
        assert_eq!(access(&m), ["Read and change everything on all websites", "See the addresses of your open tabs"]);
        let m = serde_json::json!({"content_scripts": [{"matches": ["https://*.a.com/*"]}]});
        assert_eq!(access(&m), ["Read and change everything on a.com"]);
        assert_eq!(access(&serde_json::json!({})), ["Nothing that needs a warning"]);
        let site = |s: &str| serde_json::json!({"permissions": ["storage"], "host_permissions": [s]});
        let (one, two, all) = (site("https://a.com/*"), site("https://b.com/x/*"), site("*://*/*"));
        assert!(gained(&all, &one).is_empty() && gained(&one, &one).is_empty());
        assert_eq!(gained(&one, &two), ["Read and change everything on b.com"]);
        assert_eq!(gained(&one, &all), ["Read and change everything on all websites"]);
        // All parts of a site are more than the one address.
        assert_eq!(gained(&one, &m), ["Read and change everything on a.com"]);
        assert!(gained(&m, &m).is_empty());
        assert_eq!(gained(&one, &serde_json::json!({"permissions": ["cookies"]})), ["Read cookies, which keep you signed in"]);
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
    }
    #[test]
    #[ignore = "downloads an extension from the Chrome Web Store"]
    fn checks_the_signature() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let route = format!("/service/update2/crx?response=redirect&prodversion=150.0.0.0&acceptformat=crx3&x=id%3D{id}%26uc");
        let mut data = unsafe { lists::download("clients2.google.com", 443, &route, true, LARGEST, &|_| {}) }.unwrap();
        let base = std::env::temp_dir().join(format!("vz-ext-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let e = unpack(&data, id, &base).unwrap();
        assert_eq!(e.name, "Dark Reader");
        assert!(e.popup.is_some());
        let m = json(&e.folder.join("manifest.json")).unwrap();
        let worker = m["background"]["service_worker"].as_str().unwrap();
        assert!(worker.ends_with("viewzero-start.js") && e.folder.join(worker).exists());
        std::fs::remove_dir_all(base).unwrap();
        assert!(open(&data, "ddkjiahejlhfcafbddmgiahcphecmpfh").is_none(), "another id");
        let middle = data.len() / 2;
        data[middle] ^= 1;
        assert!(open(&data, id).is_none(), "a changed file must be refused");
    }
}
