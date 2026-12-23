// Translation on this PC. The engine is Bergamot by Mozilla and runs in a page of its own that
// nobody sees and that cannot reach the network. Each language is downloaded once, and checked.
// The text of a page never leaves the PC.
use super::*;
use reader::ask;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::PathBuf,
    sync::Mutex,
};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
pub const NEWS: u32 = WM_APP + 31;
pub const REST: usize = 72;
const LISTING: (&str, &str) = (
    "firefox.settings.services.mozilla.com",
    "/v1/buckets/main/collections/translations-models-v2/records",
);
const FILES: &str = "firefox-settings-attachments.cdn.mozilla.net";
// The engine itself. This exact file belongs to the script in assets/mozilla.
const ENGINE: &str = r#"{"name":"engine","route":"main-workspace/translations-wasm-v2/a76f9efe-b185-4a7f-9c3b-5f5d216d12e6.zst","hash":"327fcfc7b7e9d95f6fa0844ebf899cfc05469872ef02d3aef5783182839a6255","size":1211955,"plain":4960506}"#;
const HOME: &str = "https://translate.viewzero.invalid/";
// Every language goes to and from English.
pub const LANGUAGES: [(&str, &str); 58] = [
    ("af", "Afrikaans"), ("sq", "Albanian"), ("ar", "Arabic"), ("az", "Azerbaijani"), ("eu", "Basque"),
    ("be", "Belarusian"), ("bn", "Bengali"), ("bs", "Bosnian"), ("bg", "Bulgarian"), ("ca", "Catalan"),
    ("zh-Hans", "Chinese (Simplified)"), ("zh-Hant", "Chinese (Traditional)"), ("hr", "Croatian"), ("cs", "Czech"),
    ("da", "Danish"), ("nl", "Dutch"), ("en", "English"), ("et", "Estonian"), ("tl", "Filipino"), ("fi", "Finnish"),
    ("fr", "French"), ("gl", "Galician"), ("de", "German"), ("el", "Greek"), ("gu", "Gujarati"), ("he", "Hebrew"),
    ("hi", "Hindi"), ("hu", "Hungarian"), ("is", "Icelandic"), ("id", "Indonesian"), ("it", "Italian"),
    ("ja", "Japanese"), ("kn", "Kannada"), ("ko", "Korean"), ("lv", "Latvian"), ("lt", "Lithuanian"), ("ms", "Malay"),
    ("ml", "Malayalam"), ("mr", "Marathi"), ("nb", "Norwegian"), ("fa", "Persian"),
    ("pl", "Polish"), ("pt", "Portuguese"), ("ro", "Romanian"), ("ru", "Russian"), ("sr", "Serbian"), ("sk", "Slovak"),
    ("sl", "Slovenian"), ("es", "Spanish"), ("sv", "Swedish"), ("ta", "Tamil"), ("te", "Telugu"), ("th", "Thai"),
    ("tr", "Turkish"), ("uk", "Ukrainian"), ("ur", "Urdu"), ("ug", "Uyghur"), ("vi", "Vietnamese"),
];
pub fn name(code: &str) -> &'static str {
    LANGUAGES.iter().find(|l| l.0 == code).map_or("", |l| l.1)
}
// What a page calls its language, as one of the languages above. Empty when it is none of them.
pub fn norm(tag: &str) -> String {
    let tag = tag.trim().replace('_', "-").to_ascii_lowercase();
    let base = tag.split('-').next().unwrap_or_default();
    let code = match base {
        "zh" if ["hant", "tw", "hk", "mo"].iter().any(|p| tag.split('-').any(|t| t == *p)) => "zh-Hant",
        "zh" => "zh-Hans",
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        "fil" => "tl",
        other => other,
    };
    if name(code).is_empty() { String::new() } else { code.into() }
}
// The settings hold numbers only, and a language code fits into one.
fn packed(code: &str) -> i64 {
    let mut b = [0u8; 8];
    b[..code.len().min(8)].copy_from_slice(&code.as_bytes()[..code.len().min(8)]);
    i64::from_le_bytes(b)
}
// The language of the person: the chosen one, or the one of Windows.
pub fn mine() -> String {
    let chosen = store::number("tr_to").and_then(|n| LANGUAGES.iter().find(|l| packed(l.0) == n));
    chosen.map(|l| l.0.to_owned()).unwrap_or_else(|| {
        let mut b = [0u16; 85];
        let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(b.as_mut_ptr(), 85) };
        let code = norm(&String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]));
        if code.is_empty() { "en".into() } else { code }
    })
}
pub fn choose(code: &str) {
    store::put("tr_to", packed(code));
}
// The steps from one language to another.
fn route(from: &str, to: &str) -> Vec<String> {
    match (from, to) {
        ("en", _) | (_, "en") => vec![format!("{from}_{to}")],
        _ => vec![format!("{from}_en"), format!("en_{to}")],
    }
}

// ---- What happens in each tab
#[derive(Clone, PartialEq)]
pub enum State {
    Idle,
    // Percent of the download.
    Getting(usize),
    Loading,
    Working,
    Done,
    Failed(&'static str),
}
struct Tab {
    from: String,
    to: String,
    state: State,
    // Further pages of this site in the same language follow by themselves.
    site: String,
    // Counts the runs. An older one ends when a newer one begins.
    run: u32,
}
thread_local! {
    static TABS: RefCell<HashMap<u64, Tab>> = RefCell::default();
    static ENGINE_PAGE: RefCell<Option<Host>> = const { RefCell::new(None) };
    static DATA: RefCell<HashMap<String, Vec<u8>>> = RefCell::default();
    static QUEUE: RefCell<Vec<Waiting>> = const { RefCell::new(vec![]) };
    static FROM: RefCell<Option<(u64, String)>> = const { RefCell::new(None) };
}
type Then = Box<dyn FnOnce(Option<ICoreWebView2>)>;
struct Waiting {
    pairs: Vec<String>,
    asked: bool,
    then: Then,
}
struct Host {
    ctrl: ICoreWebView2Controller,
    web: ICoreWebView2,
    pairs: Vec<String>,
    used: Instant,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = unsafe { self.ctrl.Close() };
    }
}
fn id() -> u64 {
    SCREEN.with_borrow(|s| s.page)
}
pub fn state() -> State {
    TABS.with_borrow(|t| t.get(&id()).map_or(State::Idle, |t| t.state.clone()))
}
// From and to, as the menu shows them.
pub fn pair() -> (String, String) {
    let id = id();
    if let Some(p) = TABS.with_borrow(|t| t.get(&id).filter(|t| t.state != State::Idle).map(|t| (t.from.clone(), t.to.clone()))) {
        return p;
    }
    let picked = FROM.with_borrow(|f| f.as_ref().filter(|f| f.0 == id).map(|f| f.1.clone()));
    (picked.unwrap_or_else(reader::language), mine())
}
pub fn pick(from: &str) {
    FROM.set(Some((id(), from.into())));
}
// The button in the address bar: hidden, there, or lit while the page is translated.
pub fn button() -> Option<bool> {
    if state() != State::Idle {
        return Some(true);
    }
    let lang = reader::language();
    (store::pref("translate") && !lang.is_empty() && lang != mine()).then_some(false)
}
fn set(id: u64, state: State) {
    let changed = TABS.with_borrow_mut(|t| {
        let Some(t) = t.get_mut(&id) else { return false };
        std::mem::replace(&mut t.state, state.clone()) != state
    });
    if changed && self::id() == id {
        layout();
        panel::refresh_translate();
    }
}
fn site(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()
}
pub fn closed(open: &[u64]) {
    TABS.with_borrow_mut(|t| t.retain(|id, _| open.contains(id)));
}
// Called after a look at a page.
pub fn seen(id: u64, url: &str, lang: &str, on: bool) {
    FROM.with_borrow_mut(|f| { f.take_if(|f| f.0 == id); });
    if on {
        return;
    }
    let again = TABS.with_borrow_mut(|t| {
        let go = t.get(&id).is_some_and(|t| t.site == site(url) && t.from == lang && !matches!(t.state, State::Failed(_)));
        if !go {
            t.remove(&id);
        }
        go
    });
    if again {
        start();
    }
}
pub fn start() {
    let Some(web) = actions::page() else { return };
    let ((from, to), id, url) = (pair(), id(), actions::address());
    if from.is_empty() || from == to {
        return;
    }
    let run = TABS.with_borrow_mut(|t| {
        let run = t.get(&id).map_or(0, |t| t.run) + 1;
        t.insert(id, Tab { from: from.clone(), to: to.clone(), state: State::Idle, site: site(&url), run });
        run
    });
    set(id, State::Loading);
    let pairs = route(&from, &to);
    let page = web.clone();
    ask(id, &web, format!("vzPage.stop(),vzPage.start(\"{from}-{to}\"),true"), move |v| {
        if v == true {
            step(id, run, page, pairs, false);
        } else {
            set(id, State::Failed("This page cannot be translated."));
        }
    });
}
pub fn stop() {
    let id = id();
    TABS.with_borrow_mut(|t| t.remove(&id));
    if let Some(web) = actions::page() {
        ask(id, &web, "vzPage.stop()".into(), |_| ());
    }
    layout();
    panel::refresh_translate();
}
fn current(id: u64, run: u32) -> bool {
    TABS.with_borrow(|t| t.get(&id).is_some_and(|t| t.run == run))
}
// Takes text from the page, has it translated, puts it back, and goes on with the next.
fn step(id: u64, run: u32, web: ICoreWebView2, pairs: Vec<String>, wait: bool) {
    let page = web.clone();
    ask(id, &web, format!("vzPage.next({wait})"), move |v| {
        let Some(list) = v.as_array() else { return };
        if !current(id, run) {
            return;
        }
        if list.is_empty() {
            set(id, State::Done);
            return step(id, run, page, pairs, true);
        }
        work(id, run, page, pairs, v, 0);
    });
}
fn work(id: u64, run: u32, page: ICoreWebView2, pairs: Vec<String>, texts: Value, tries: u8) {
    let need = pairs.clone();
    with(need, Box::new(move |host| {
        if !current(id, run) {
            return;
        }
        let Some(host) = host else { return set(id, State::Failed(problem())) };
        set(id, State::Working);
        let p = json!({ "expression": format!("run({},{texts})", json!(pairs)), "awaitPromise": true, "returnByValue": true });
        login::call(&host, "Runtime.evaluate", p, move |v| {
            let out = &v["result"]["value"];
            if out.is_array() {
                let next = page.clone();
                let code = format!("vzPage.put({out})");
                return ask(id, &page, code, move |_| step(id, run, next, pairs, false));
            }
            // Another tab needed other languages, or the engine stopped.
            ENGINE_PAGE.take();
            if tries < 2 {
                work(id, run, page, pairs, texts, tries + 1);
            } else {
                set(id, State::Failed("The translation stopped. Try again."));
            }
        });
    }));
}

// ---- The engine page
// Calls `then` as soon as these languages are loaded.
fn with(pairs: Vec<String>, then: Then) {
    let ready = ENGINE_PAGE.with_borrow_mut(|h| {
        let h = h.as_mut()?;
        h.used = Instant::now();
        pairs.iter().all(|p| h.pairs.contains(p)).then(|| h.web.clone())
    });
    if ready.is_some() {
        return then(ready);
    }
    QUEUE.with_borrow_mut(|q| q.push(Waiting { pairs, asked: false, then }));
    pump();
}
// One set of languages at a time.
fn pump() {
    let next = QUEUE.with_borrow_mut(|q| {
        if q.iter().any(|w| w.asked) {
            return None;
        }
        let w = q.first_mut()?;
        w.asked = true;
        Some(w.pairs.clone())
    });
    if let Some(pairs) = next {
        prepare(pairs);
    }
}
fn answer(ok: bool) {
    let host = if ok { ENGINE_PAGE.with_borrow(|h| h.as_ref().map(|h| h.web.clone())) } else { None };
    if !ok {
        ENGINE_PAGE.take();
    }
    DATA.with_borrow_mut(HashMap::clear);
    let first = QUEUE.with_borrow_mut(|q| q.iter().position(|w| w.asked).map(|i| q.remove(i)));
    if let Some(w) = first {
        (w.then)(host);
    }
    pump();
}
static PROBLEM: Mutex<&str> = Mutex::new("");
fn problem() -> &'static str {
    match *PROBLEM.lock().unwrap() {
        "" => "The translation could not start.",
        p => p,
    }
}
fn prepare(pairs: Vec<String>) {
    let window = hwnd() as usize;
    std::thread::spawn(move || {
        let told = std::cell::Cell::new(usize::MAX);
        let tell = |n: usize| {
            if told.replace(n) != n {
                unsafe { PostMessageW(window as HWND, NEWS, 1, n as isize) };
            }
        };
        let found = gather(&pairs, &tell);
        *PROBLEM.lock().unwrap() = found.as_ref().err().copied().unwrap_or("");
        let p = Box::into_raw(Box::new((pairs, found.ok())));
        unsafe {
            if PostMessageW(window as HWND, NEWS, 0, p as isize) == 0 {
                drop(Box::from_raw(p));
            }
        }
    });
}
type Loaded = (Vec<String>, Option<HashMap<String, Vec<u8>>>);
pub unsafe fn news(kind: usize, p: isize) {
    if kind == 1 {
        let waiting = TABS.with_borrow(|t| t.iter().filter(|t| matches!(t.1.state, State::Loading | State::Getting(_))).map(|t| *t.0).collect::<Vec<_>>());
        for id in waiting {
            set(id, if p >= 100 { State::Loading } else { State::Getting(p as usize) });
        }
        return;
    }
    let (pairs, data) = *Box::from_raw(p as *mut Loaded);
    let Some(data) = data else { return answer(false) };
    DATA.set(data);
    let host = ENGINE_PAGE.with_borrow(|h| h.as_ref().map(|h| h.web.clone()));
    match host {
        Some(web) => load(web, pairs),
        None => open(pairs),
    }
}
fn load(web: ICoreWebView2, pairs: Vec<String>) {
    let calls: Vec<_> = DATA.with_borrow(|d| {
        pairs.iter().map(|p| {
            let start = format!("/{p}/");
            let parts: Vec<_> = d.keys().filter_map(|k| k.strip_prefix(&start)).filter(|k| *k != "shift").collect();
            format!("await load({},{},{})", json!(p), json!(parts), d.contains_key(&format!("{start}shift")))
        }).collect()
    });
    let code = format!("(async()=>{{{};return [...models.keys()]}})()", calls.join(";"));
    let p = json!({ "expression": code, "awaitPromise": true, "returnByValue": true });
    login::call(&web, "Runtime.evaluate", p, move |v| {
        #[cfg(debug_assertions)]
        if v["exceptionDetails"].is_object() {
            eprintln!("{v}");
        }
        let have: Vec<String> = v["result"]["value"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
        let ok = pairs.iter().all(|p| have.contains(p));
        ENGINE_PAGE.with_borrow_mut(|h| {
            if let Some(h) = h {
                (h.pairs, h.used) = (have, Instant::now());
            }
        });
        answer(ok);
    });
}
// The engine page belongs to a window that never shows, so it is not slowed down as hidden.
fn open(pairs: Vec<String>) {
    let Some(env) = ENV.with_borrow(Clone::clone) else { return answer(false) };
    let source = env.clone();
    let cb = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, ctrl| {
        if ctrl.is_none_or(|c| unsafe { begin(&source, c, pairs) }.is_err()) {
            answer(false);
        }
        Ok(())
    }));
    let made = (|| -> WinResult<()> {
        unsafe {
            let e = env.cast::<ICoreWebView2Environment10>()?;
            let options = e.CreateCoreWebView2ControllerOptions()?;
            // Without extensions, cookies and history.
            options.SetProfileName(windows::core::w!("ViewZeroPrivate"))?;
            options.SetIsInPrivateModeEnabled(true)?;
            e.CreateCoreWebView2ControllerWithOptions(Window(HWND_MESSAGE), &options, &cb)
        }
    })();
    if made.is_err() {
        answer(false);
    }
}
unsafe fn begin(env: &ICoreWebView2Environment, ctrl: ICoreWebView2Controller, pairs: Vec<String>) -> WinResult<()> {
    let web = ctrl.CoreWebView2()?;
    let s = web.Settings()?;
    s.SetAreHostObjectsAllowed(false)?;
    s.SetIsWebMessageEnabled(false)?;
    let mut token = 0;
    let all = windows::core::w!("*");
    web.AddWebResourceRequestedFilter(all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    let env = env.clone();
    web.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(a) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            a.Request()?.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            // Everything is answered here. Nothing goes to the network.
            let (kind, body) = match uri.strip_prefix(HOME) {
                Some("") => ("text/html", Some(b"<!doctype html><meta charset=utf-8><script src=/glue></script><script src=/run></script>".to_vec())),
                Some("glue") => ("text/javascript", Some(reader::script(2).into())),
                Some("run") => ("text/javascript", Some(reader::script(3).into())),
                Some(path) => ("application/octet-stream", DATA.with_borrow_mut(|d| d.remove(&format!("/{path}")))),
                None => ("text/plain", None),
            };
            let code = if body.is_some() { 200 } else { 404 };
            let head = format!("Content-Type: {kind}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'");
            let body = body.unwrap_or_default();
            let stream = windows_sys::Win32::UI::Shell::SHCreateMemStream(body.as_ptr(), body.len() as u32);
            let stream = (!stream.is_null()).then(|| windows::Win32::System::Com::IStream::from_raw(stream));
            let r = env.CreateWebResourceResponse(stream.as_ref(), code, windows::core::w!("OK"), PCWSTR(wide(&head).as_ptr()))?;
            a.SetResponse(&r)
        })),
        &mut token,
    )?;
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetHandled(true)))),
        &mut token,
    )?;
    web.add_ProcessFailed(
        &ProcessFailedEventHandler::create(Box::new(|_, _| {
            ENGINE_PAGE.take();
            Ok(())
        })),
        &mut token,
    )?;
    let first = RefCell::new(Some(pairs));
    web.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |web, _| {
            if let (Some(web), Some(pairs)) = (web, first.take()) {
                load(web, pairs);
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.Navigate(PCWSTR(wide(HOME).as_ptr()))?;
    ENGINE_PAGE.set(Some(Host { ctrl, web, pairs: vec![], used: Instant::now() }));
    SetTimer(hwnd(), REST, 30_000, None);
    Ok(())
}
// The engine takes a few hundred megabytes, so it goes when nobody needs it for a while.
pub fn rest() {
    let idle = QUEUE.with_borrow(|q| q.is_empty())
        && ENGINE_PAGE.with_borrow(|h| h.as_ref().is_none_or(|h| h.used.elapsed().as_secs() > 90));
    if idle {
        ENGINE_PAGE.take();
        unsafe { KillTimer(hwnd(), REST) };
    }
}

// The engine process ended, and this page with it.
pub fn lost() {
    ENGINE_PAGE.take();
}

// ---- The language files
#[derive(Clone, Debug, PartialEq)]
struct Part {
    name: String,
    route: String,
    hash: String,
    size: usize,
    plain: usize,
}
impl Part {
    fn read(v: &Value) -> Option<Self> {
        let s = |k: &str| v[k].as_str().map(String::from);
        let n = |k: &str| v[k].as_u64().map(|n| n as usize);
        let p = Part { name: s("name")?, route: s("route")?, hash: s("hash")?, size: n("size")?, plain: n("plain")? };
        // The names become file names, and the sizes are reserved in memory.
        let fine = ["engine", "model", "lex", "vocab", "srcvocab", "trgvocab"].contains(&p.name.as_str())
            && p.size <= 90 << 20 && p.plain <= 200 << 20 && p.hash.len() == 64
            && !p.route.is_empty() && p.route.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b));
        fine.then_some(p)
    }
    fn json(&self) -> Value {
        json!({ "name": self.name, "route": self.route, "hash": self.hash, "size": self.size, "plain": self.plain })
    }
}
fn sha256(data: &[u8]) -> String {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, h.as_mut_ptr(), 32) };
    h.iter().map(|b| format!("{b:02x}")).collect()
}
// The best complete set for one direction: small enough for a normal PC, and the newest.
fn find(records: &Value, pair: &str) -> Option<(Vec<Part>, bool)> {
    let (from, to) = pair.split_once('_')?;
    let mut sets: HashMap<(u8, String), Vec<(Part, bool)>> = HashMap::new();
    for r in records["data"].as_array()? {
        let filter = r["filter_expression"].as_str().unwrap_or_default();
        if r["sourceLanguage"] != from || r["targetLanguage"] != to || filter.contains("== 'Android'") || filter.contains("channel") {
            continue;
        }
        let rank = match r["architecture"].as_str()? {
            "base-memory" => 3,
            "tiny" => 2,
            _ => 1,
        };
        let a = &r["attachment"];
        let part = Part::read(&json!({ "name": r["fileType"], "route": a["location"], "hash": a["hash"], "size": a["size"], "plain": r["decompressedSize"] }))?;
        let shift = r["name"].as_str().is_some_and(|n| n.contains("intgemm8.bin"));
        let set = sets.entry((rank, r["version"].as_str()?.into())).or_default();
        if !set.iter().any(|p| p.0.name == part.name) {
            set.push((part, shift));
        }
    }
    let whole = |s: &Vec<(Part, bool)>| {
        let has = |n: &str| s.iter().any(|p| p.0.name == n);
        has("model") && (has("vocab") || has("srcvocab") && has("trgvocab"))
    };
    let best = sets.into_iter().filter(|s| whole(&s.1)).max_by(|a, b| a.0.cmp(&b.0))?.1;
    let shift = best.iter().any(|p| p.0.name == "model" && p.1);
    Some((best.into_iter().map(|p| p.0).collect(), shift))
}
fn folder() -> PathBuf {
    profiles::root().join("Languages")
}
fn saved(pair: &str) -> Option<(Vec<Part>, bool)> {
    let v: Value = serde_json::from_slice(&fs::read(folder().join(pair).join("about.json")).ok()?).ok()?;
    let parts: Option<Vec<_>> = v["parts"].as_array()?.iter().map(Part::read).collect();
    Some((parts?, v["shift"] == true))
}
pub fn have(from: &str, to: &str) -> bool {
    route(from, to).iter().all(|p| saved(p).is_some())
}
// What is on this PC: the direction, its name and its size.
pub fn installed() -> Vec<(String, String, u64)> {
    let mut out: Vec<_> = fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|d| {
        let pair = d.file_name().into_string().ok()?;
        let (from, to) = pair.split_once('_')?;
        let label = format!("{} to {}", name(from), name(to));
        let size = saved(&pair)?.0.iter().map(|p| p.size as u64).sum();
        Some((pair, label, size))
    }).collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}
pub fn remove(pair: &str) {
    if installed().iter().any(|p| p.0 == pair) {
        let _ = fs::remove_dir_all(folder().join(pair));
    }
}
fn unpack(data: &[u8], plain: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(plain);
    ruzstd::decoding::StreamingDecoder::new(data).ok()?.take(plain as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == plain).then_some(out)
}
const OFFLINE: &str = "The language could not be downloaded. Check the connection.";
// Reads everything these directions need, and downloads what is missing.
fn gather(pairs: &[String], tell: &dyn Fn(usize)) -> std::result::Result<HashMap<String, Vec<u8>>, &'static str> {
    let engine = Part::read(&serde_json::from_str(ENGINE).unwrap()).unwrap();
    let mut plan = vec![(String::new(), folder().join("engine"), vec![engine], false, true)];
    let mut listing = None;
    for pair in pairs {
        let dir = folder().join(pair);
        if let Some((parts, shift)) = saved(pair) {
            plan.push((format!("/{pair}"), dir, parts, shift, true));
            continue;
        }
        if listing.is_none() {
            let text = unsafe { lists::download(LISTING.0, 443, LISTING.1, false, 4 << 20, &|_| {}) }.ok_or(OFFLINE)?;
            listing = Some(serde_json::from_slice::<Value>(&text).map_err(|_| OFFLINE)?);
        }
        let (parts, shift) = find(listing.as_ref().unwrap(), pair).ok_or("These languages cannot be translated yet.")?;
        plan.push((format!("/{pair}"), dir, parts, shift, false));
    }
    let good = |dir: &PathBuf, p: &Part| fs::read(dir.join(format!("{}.zst", p.name))).ok().filter(|d| sha256(d) == p.hash);
    let missing: usize = plan.iter().flat_map(|(_, dir, parts, ..)| parts.iter().map(move |p| (dir, p)))
        .filter(|(dir, p)| fs::metadata(dir.join(format!("{}.zst", p.name))).map_or(true, |m| m.len() != p.size as u64))
        .map(|(_, p)| p.size).sum();
    let mut done = 0;
    let mut out = HashMap::new();
    for (at, dir, parts, shift, known) in &plan {
        for p in parts {
            let data = match good(dir, p) {
                Some(d) => d,
                None => {
                    let d = unsafe {
                        lists::download(FILES, 443, &format!("/{}", p.route), false, p.size, &|n| tell(((done + n) * 100 / missing.max(1)).min(99)))
                    }.filter(|d| sha256(d) == p.hash).ok_or(OFFLINE)?;
                    done += p.size;
                    let file = dir.join(format!("{}.zst", p.name));
                    let part = dir.join(format!("{}.{}", p.name, std::process::id()));
                    fs::create_dir_all(dir).and_then(|_| fs::write(&part, &d)).and_then(|_| fs::rename(&part, &file))
                        .map_err(|_| "The language could not be saved.")?;
                    d
                }
            };
            let plain = unpack(&data, p.plain).ok_or("A language file is damaged.")?;
            out.insert(if at.is_empty() { "/engine".into() } else { format!("{at}/{}", p.name) }, plain);
        }
        if *shift {
            out.insert(format!("{at}/shift"), vec![]);
        }
        // Written last: a direction with this file is complete.
        if !known {
            let about = json!({ "shift": shift, "parts": parts.iter().map(Part::json).collect::<Vec<_>>() });
            fs::write(dir.join("about.json"), about.to_string()).map_err(|_| "The language could not be saved.")?;
        }
    }
    tell(100);
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages() {
        for (tag, code) in [("de-AT", "de"), ("zh_TW", "zh-Hant"), ("zh-Hant-HK", "zh-Hant"), ("zh", "zh-Hans"), ("NO", "nb"), ("fil", "tl"), ("tlh", ""), ("", "")] {
            assert_eq!(norm(tag), code, "{tag}");
        }
        assert_eq!(route("de", "en"), ["de_en"]);
        assert_eq!(route("de", "sq"), ["de_en", "en_sq"]);
        let mut all: Vec<_> = LANGUAGES.iter().map(|l| packed(l.0)).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), LANGUAGES.len());
    }
    #[test]
    fn picks_files() {
        let r = |arch: &str, version: &str, kind: &str, filter: &str| json!({
            "sourceLanguage": "de", "targetLanguage": "en", "architecture": arch, "version": version, "fileType": kind,
            "name": "model.deen.intgemm.alphas.bin", "filter_expression": filter, "decompressedSize": 9,
            "attachment": { "location": format!("a/{arch}{version}{kind}.zst"), "hash": "a".repeat(64), "size": 5 } });
        let v = json!({ "data": [
            r("tiny", "3.0", "model", ""), r("tiny", "3.0", "vocab", ""),
            r("base-memory", "3.0", "model", ""), r("base-memory", "3.0", "vocab", ""), r("base-memory", "3.0", "lex", ""),
            // Not complete, and not for everyone.
            r("base-memory", "3.1", "model", ""), r("base-memory", "3.2", "model", "env.channel == 'nightly'"), r("base-memory", "3.2", "vocab", "env.channel == 'nightly'")] });
        let (parts, shift) = find(&v, "de_en").unwrap();
        assert!(!shift && parts.len() == 3 && parts.iter().all(|p| p.route.contains("base-memory3.0")));
        assert!(find(&v, "en_de").is_none());
        let bad = json!({ "name": "../x", "route": "a", "hash": "a".repeat(64), "size": 1, "plain": 1 });
        assert!(Part::read(&bad).is_none());
    }
    #[test]
    #[ignore = "asks Mozilla for the list of languages"]
    fn live_languages() {
        let text = unsafe { lists::download(LISTING.0, 443, LISTING.1, false, 4 << 20, &|_| {}) }.unwrap();
        let v: Value = serde_json::from_slice(&text).unwrap();
        for (code, _) in LANGUAGES.iter().filter(|l| l.0 != "en") {
            assert!(find(&v, &format!("{code}_en")).is_some(), "{code} to English");
            assert!(find(&v, &format!("en_{code}")).is_some(), "English to {code}");
        }
    }
}
