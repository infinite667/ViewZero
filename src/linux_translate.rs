// Translation on this PC, as translate.rs does on Windows. Mozilla's engine runs in a page of
// its own that nobody sees and that has no network. Only the engine and the language files
// are downloaded, once. No page text leaves the computer.
use super::*;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_set_relative_to(p: P, widget: P);
    fn gtk_popover_set_position(p: P, position: i32);
    fn gtk_popover_popdown(p: P);
    fn gtk_scrolled_window_new(h: P, v: P) -> P;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref_sink(p: P) -> P;
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_memory_input_stream_new_from_bytes(bytes: P) -> P;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_register_uri_scheme(c: P, scheme: Str, cb: unsafe extern "C" fn(P, P), data: P, destroy: P);
    fn webkit_web_context_get_security_manager(c: P) -> P;
    fn webkit_security_manager_register_uri_scheme_as_secure(m: P, scheme: Str);
    fn webkit_security_manager_register_uri_scheme_as_cors_enabled(m: P, scheme: Str);
    fn webkit_uri_scheme_request_get_path(r: P) -> Str;
    fn webkit_uri_scheme_request_finish(r: P, stream: P, length: i64, kind: Str);
}
const LISTING: &str = "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models-v2/records";
const FILES: &str = "https://firefox-settings-attachments.cdn.mozilla.net/";
// The engine itself. This exact file belongs to the script in assets/mozilla.
const ENGINE: &str = r#"{"name":"engine","route":"main-workspace/translations-wasm-v2/a76f9efe-b185-4a7f-9c3b-5f5d216d12e6.zst","hash":"327fcfc7b7e9d95f6fa0844ebf899cfc05469872ef02d3aef5783182839a6255","size":1211955,"plain":4960506}"#;
const GLUE: &[u8] = include_bytes!("../assets/mozilla/bergamot-translator.js");
const RUN: &[u8] = include_bytes!("translate.js");
const START: &[u8] = b"<!doctype html><meta charset=utf-8><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; script-src vztr: 'wasm-unsafe-eval'; connect-src vztr:\"><script src=/glue></script><script src=/run></script>";
const OFFLINE: &str = "The language could not be downloaded. Check the connection.";
// Every language goes to and from English. The same list as on Windows.
const LANGUAGES: [(&str, &str); 58] = [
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
fn name(code: &str) -> &'static str {
    LANGUAGES.iter().find(|l| l.0 == code).map_or("", |l| l.1)
}
// What a page or the system calls a language, as one of the above. Empty when it is none.
fn norm(tag: &str) -> String {
    let tag = tag.trim().replace('_', "-").to_ascii_lowercase();
    let base = tag.split(['-', '.', '@']).next().unwrap_or_default();
    let code = match base {
        "zh" if ["hant", "tw", "hk", "mo"].iter().any(|p| tag.split(['-', '.']).any(|t| t == *p)) => "zh-Hant",
        "zh" => "zh-Hans",
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        "fil" => "tl",
        other => other,
    };
    if name(code).is_empty() { String::new() } else { code.into() }
}
fn data_folder() -> PathBuf {
    // Asked from GLib, so that each profile has its own.
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero")
}
// The chosen language, or the one of the system.
pub fn mine() -> String {
    let chosen = std::fs::read_to_string(data_folder().join("translate.txt")).map(|s| norm(&s)).unwrap_or_default();
    if !chosen.is_empty() {
        return chosen;
    }
    let system = norm(&std::env::var("LANG").unwrap_or_default());
    if system.is_empty() { "en".into() } else { system }
}
pub fn mine_name() -> &'static str {
    name(&mine())
}
fn choose(code: &str) {
    let folder = data_folder();
    let _ = std::fs::create_dir_all(&folder);
    if std::fs::write(folder.join("translate.txt"), code).is_err() {
        unsafe { extra::alert("The setting could not be saved.") };
    }
}
fn route(from: &str, to: &str) -> Vec<String> {
    if from == "en" || to == "en" {
        vec![format!("{from}_{to}")]
    } else {
        vec![format!("{from}_en"), format!("en_{to}")]
    }
}

// ---- The language files
struct Part {
    name: String,
    route: String,
    hash: String,
    size: u64,
    plain: usize,
}
impl Part {
    fn read(v: &Value) -> Option<Self> {
        let s = |k: &str| v[k].as_str().map(String::from);
        let p = Part { name: s("name")?, route: s("route")?, hash: s("hash")?, size: v["size"].as_u64()?, plain: v["plain"].as_u64()? as usize };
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
// The best complete set for one direction: small enough for a normal PC.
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
fn saved(folder: &Path, pair: &str) -> Option<(Vec<Part>, bool)> {
    let v: Value = serde_json::from_slice(&std::fs::read(folder.join(pair).join("about.json")).ok()?).ok()?;
    let parts: Option<Vec<_>> = v["parts"].as_array()?.iter().map(Part::read).collect();
    Some((parts?, v["shift"] == true))
}
fn curl(url: &str, most: u64, to: &Path) -> bool {
    Command::new("curl")
        .args(["--silent", "--fail", "--location", "--proto", "=https", "--max-time", "600", "--max-filesize"])
        .arg(most.to_string())
        .arg("--output")
        .arg(to)
        .arg(url)
        .status()
        .is_ok_and(|s| s.success())
}
fn genuine(file: &Path, hash: &str) -> bool {
    Command::new("sha256sum")
        .arg(file)
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(hash.as_bytes()))
}
fn unpack(data: &[u8], plain: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(plain);
    ruzstd::decoding::StreamingDecoder::new(data).ok()?.take(plain as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == plain).then_some(out)
}
type Files = HashMap<String, Vec<u8>>;
static PERCENT: Mutex<usize> = Mutex::new(0);
static FOUND: Mutex<Option<Result<Files, &'static str>>> = Mutex::new(None);
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
// Reads everything these directions need, and downloads what is missing. Runs on its own thread.
fn gather(folder: &Path, pairs: &[String]) -> Result<Files, &'static str> {
    const SAVE: &str = "The language could not be saved.";
    let engine = serde_json::from_str(ENGINE).ok().and_then(|v| Part::read(&v)).ok_or(OFFLINE)?;
    let mut plan = vec![(String::new(), folder.join("engine"), vec![engine], false, true)];
    let mut listing: Option<Value> = None;
    std::fs::create_dir_all(folder).map_err(|_| SAVE)?;
    for pair in pairs {
        let dir = folder.join(pair);
        if let Some((parts, shift)) = saved(folder, pair) {
            plan.push((format!("/{pair}"), dir, parts, shift, true));
            continue;
        }
        if listing.is_none() {
            let file = folder.join(format!("listing.{}", std::process::id()));
            let text = curl(LISTING, 8 << 20, &file).then(|| std::fs::read(&file).ok()).flatten();
            let _ = std::fs::remove_file(&file);
            listing = Some(text.and_then(|t| serde_json::from_slice(&t).ok()).ok_or(OFFLINE)?);
        }
        let (parts, shift) = listing.as_ref().and_then(|l| find(l, pair)).ok_or("These languages cannot be translated yet.")?;
        plan.push((format!("/{pair}"), dir, parts, shift, false));
    }
    let total: usize = plan.iter().map(|p| p.2.len()).sum();
    let mut done = 0;
    let mut out = Files::new();
    for (at, dir, parts, shift, known) in &plan {
        std::fs::create_dir_all(dir).map_err(|_| SAVE)?;
        for p in parts {
            let file = dir.join(format!("{}.zst", p.name));
            if !genuine(&file, &p.hash) {
                let part = dir.join(format!("{}.{}", p.name, std::process::id()));
                if !(curl(&format!("{FILES}{}", p.route), p.size, &part) && genuine(&part, &p.hash)) {
                    let _ = std::fs::remove_file(&part);
                    return Err(OFFLINE);
                }
                std::fs::rename(&part, &file).map_err(|_| SAVE)?;
            }
            let data = std::fs::read(&file).map_err(|_| SAVE)?;
            let plain = unpack(&data, p.plain).ok_or("A language file is damaged.")?;
            out.insert(if at.is_empty() { "/engine".into() } else { format!("{at}/{}", p.name) }, plain);
            done += 1;
            *lock(&PERCENT) = done * 100 / total.max(1);
        }
        if *shift {
            out.insert(format!("{at}/shift"), vec![]);
        }
        // Written last: a direction with this file is complete.
        if !known {
            let about = json!({ "shift": shift, "parts": parts.iter().map(Part::json).collect::<Vec<_>>() });
            std::fs::write(dir.join("about.json"), about.to_string()).map_err(|_| SAVE)?;
        }
    }
    Ok(out)
}
// The directions on this PC, with the size of their files.
pub fn installed() -> Vec<(String, String, u64)> {
    let mut out: Vec<_> = std::fs::read_dir(data_folder().join("Languages")).into_iter().flatten().flatten().filter_map(|d| {
        let pair = d.file_name().into_string().ok()?;
        let (from, to) = pair.split_once('_')?;
        let size = std::fs::read_dir(d.path()).ok()?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
        Some((pair.clone(), format!("{} to {}", name(from), name(to)), size))
    }).collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}
pub unsafe fn remove_language(pair: &str) {
    drop_engine();
    if installed().iter().any(|p| p.0 == pair) && std::fs::remove_dir_all(data_folder().join("Languages").join(pair)).is_err() {
        extra::alert("The language could not be removed.");
    }
}

// ---- The engine page
type Then = Box<dyn FnOnce(bool)>;
struct Engine {
    view: P,
    context: P,
    ready: bool,
    used: Instant,
}
thread_local! {
    static HOST: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static DATA: RefCell<Files> = RefCell::default();
    // Directions that wait to be loaded. The first one is being loaded when BUSY is set.
    static QUEUE: RefCell<Vec<(Vec<String>, Then)>> = const { RefCell::new(vec![]) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
    static PROBLEM: Cell<&'static str> = const { Cell::new("") };
}
unsafe extern "C" fn served(request: P, _: P) {
    let path = string(webkit_uri_scheme_request_get_path(request));
    let (body, kind) = match path.as_str() {
        "/" | "" => (START.to_vec(), c"text/html"),
        "/glue" => (GLUE.to_vec(), c"text/javascript"),
        "/run" => (RUN.to_vec(), c"text/javascript"),
        _ => (DATA.with_borrow_mut(|d| d.remove(&path)).unwrap_or_default(), c"application/octet-stream"),
    };
    let bytes = g_bytes_new(body.as_ptr(), body.len());
    let stream = g_memory_input_stream_new_from_bytes(bytes);
    g_bytes_unref(bytes);
    webkit_uri_scheme_request_finish(request, stream, body.len() as i64, kind.as_ptr());
    g_object_unref(stream);
}
unsafe extern "C" fn loaded(view: P, event: i32, _: P) {
    // 3 means that the page has finished loading.
    let ours = HOST.with_borrow_mut(|h| {
        let Some(h) = h.as_mut().filter(|h| h.view == view && event == 3) else { return false };
        !std::mem::replace(&mut h.ready, true)
    });
    if ours {
        load_first();
    }
}
unsafe fn open_engine() {
    let context = webkit_web_context_new_ephemeral();
    webkit_web_context_register_uri_scheme(context, c"vztr".as_ptr(), served, NIL, NIL);
    let manager = webkit_web_context_get_security_manager(context);
    webkit_security_manager_register_uri_scheme_as_secure(manager, c"vztr".as_ptr());
    webkit_security_manager_register_uri_scheme_as_cors_enabled(manager, c"vztr".as_ptr());
    let view = g_object_ref_sink(webkit_web_view_new_with_context(context));
    HOST.set(Some(Engine { view, context, ready: false, used: Instant::now() }));
    on(view, "load-changed", loaded as P, 0);
    webkit_web_view_load_uri(view, c"vztr://engine/".as_ptr());
}
unsafe fn drop_engine() {
    if let Some(h) = HOST.take() {
        gtk_widget_destroy(h.view);
        g_object_unref(h.view);
        g_object_unref(h.context);
    }
}
// Calls `then` once these directions are loaded, or with false.
unsafe fn with(pairs: Vec<String>, then: Then) {
    QUEUE.with_borrow_mut(|q| q.push((pairs, then)));
    pump();
}
unsafe fn pump() {
    if BUSY.get() {
        return;
    }
    let Some(pairs) = QUEUE.with_borrow(|q| q.first().map(|w| w.0.clone())) else { return };
    BUSY.set(true);
    *lock(&PERCENT) = 0;
    let folder = data_folder().join("Languages");
    std::thread::spawn(move || {
        let found = gather(&folder, &pairs);
        *lock(&FOUND) = Some(found);
    });
    if !TICKING.replace(true) {
        g_timeout_add(200, tick, NIL);
    }
}
unsafe fn finished(ok: bool) {
    BUSY.set(false);
    DATA.with_borrow_mut(Files::clear);
    if !ok {
        drop_engine();
    }
    let first = QUEUE.with_borrow_mut(|q| (!q.is_empty()).then(|| q.remove(0)));
    if let Some((_, then)) = first {
        then(ok);
    }
    pump();
}
unsafe fn load_first() {
    let Some(view) = HOST.with_borrow(|h| h.as_ref().map(|h| h.view)) else { return finished(false) };
    let Some(pairs) = QUEUE.with_borrow(|q| q.first().map(|w| w.0.clone())) else { return finished(true) };
    let calls: Vec<String> = DATA.with_borrow(|d| {
        pairs.iter().map(|p| {
            let start = format!("/{p}/");
            let parts: Vec<&str> = d.keys().filter_map(|k| k.strip_prefix(&start)).filter(|k| *k != "shift").collect();
            format!("await load({},{},{});", json!(p), json!(parts), d.contains_key(&format!("{start}shift")))
        }).collect()
    });
    let code = format!("{}return JSON.stringify([...models.keys()]);", calls.join(""));
    ask_in(view, std::ptr::null(), &code, move |out| unsafe {
        let have: Vec<String> = serde_json::from_str(&out).unwrap_or_default();
        finished(pairs.iter().all(|p| have.contains(p)));
    });
}
unsafe extern "C" fn tick(_: P) -> i32 {
    let found = lock(&FOUND).take();
    match found {
        Some(Ok(files)) => {
            PROBLEM.set("");
            DATA.set(files);
            match HOST.with_borrow(|h| h.as_ref().map(|h| h.ready)) {
                Some(true) => load_first(),
                Some(false) => {}
                None => open_engine(),
            }
        }
        Some(Err(problem)) => {
            PROBLEM.set(problem);
            finished(false);
        }
        None => {
            if BUSY.get() {
                progress(*lock(&PERCENT));
            }
        }
    }
    // The engine takes a few hundred megabytes, so it goes when nobody needs it for a while.
    if !BUSY.get() && HOST.with_borrow(|h| h.as_ref().is_some_and(|h| h.used.elapsed() > Duration::from_secs(90))) {
        drop_engine();
    }
    let go = BUSY.get() || HOST.with_borrow(|h| h.is_some());
    TICKING.set(go);
    go as i32
}

// ---- What happens in each tab
#[derive(Clone, PartialEq)]
enum State {
    Getting(usize),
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
    static TABS: RefCell<HashMap<usize, Tab>> = RefCell::default();
    // The language of the page in front, and the one chosen in its place.
    static SPOKEN: RefCell<(usize, String)> = const { RefCell::new((0, String::new())) };
    static BUTTON: Cell<P> = const { Cell::new(NIL) };
    static POPOVER: Cell<P> = const { Cell::new(NIL) };
}
fn current(view: usize, run: u32) -> bool {
    TABS.with_borrow(|t| t.get(&view).is_some_and(|t| t.run == run))
}
unsafe fn set(view: usize, state: State) {
    let changed = TABS.with_borrow_mut(|t| match t.get_mut(&view) {
        Some(t) => std::mem::replace(&mut t.state, state.clone()) != state,
        None => false,
    });
    if changed && front().is_some_and(|f| f as usize == view) {
        refresh();
    }
}
unsafe fn progress(percent: usize) {
    let waiting: Vec<usize> = TABS.with_borrow(|t| t.iter().filter(|t| matches!(t.1.state, State::Getting(_))).map(|t| *t.0).collect());
    for view in waiting {
        set(view, State::Getting(percent.min(99)));
    }
}
fn site(view: P) -> String {
    let url = unsafe { string(webkit_web_view_get_uri(view)) };
    url::Url::parse(&url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()
}
// Runs code in the world of the page scripts, and keeps the view alive until the answer.
unsafe fn on_page(view: P, body: &str, done: impl FnOnce(String) + 'static) {
    g_object_ref(view);
    ask(view, body, move |out| unsafe {
        done(out);
        g_object_unref(view);
    });
}
unsafe fn start(view: P, from: String) {
    let to = mine();
    if from.is_empty() || from == to {
        return;
    }
    let key = view as usize;
    let run = TABS.with_borrow_mut(|t| {
        let run = t.get(&key).map_or(0, |t| t.run) + 1;
        t.insert(key, Tab { from: from.clone(), to: to.clone(), state: State::Getting(0), site: site(view), run });
        run
    });
    refresh();
    let pairs = route(&from, &to);
    prepare(view);
    on_page(view, &format!("vzPage.stop(); vzPage.start(\"{from}-{to}\"); return 'ok';"), move |v| unsafe {
        if v == "ok" {
            step(view, run, pairs, false);
        } else {
            set(view as usize, State::Failed("This page cannot be translated."));
        }
    });
}
// Takes text from the page, has it translated, puts it back, and goes on with the next.
unsafe fn step(view: P, run: u32, pairs: Vec<String>, wait: bool) {
    on_page(view, &format!("return JSON.stringify(await vzPage.next({wait}));"), move |texts| unsafe {
        if !current(view as usize, run) {
            return;
        }
        let Ok(Value::Array(list)) = serde_json::from_str(&texts) else { return };
        if list.is_empty() {
            set(view as usize, State::Done);
            step(view, run, pairs, true);
        } else {
            work(view, run, pairs, texts, 0);
        }
    });
}
unsafe fn work(view: P, run: u32, pairs: Vec<String>, texts: String, tries: u8) {
    if !current(view as usize, run) {
        return;
    }
    let host = HOST.with_borrow_mut(|h| {
        h.as_mut().filter(|h| h.ready).map(|h| {
            h.used = Instant::now();
            h.view
        })
    });
    let again = move |pairs: Vec<String>, texts: String| unsafe {
        if tries >= 2 {
            let problem = PROBLEM.get();
            set(view as usize, State::Failed(if problem.is_empty() { "The translation stopped. Try again." } else { problem }));
            return;
        }
        g_object_ref(view);
        with(pairs.clone(), Box::new(move |ok| {
            if ok {
                work(view, run, pairs, texts, tries + 1);
            } else if current(view as usize, run) {
                let problem = PROBLEM.get();
                set(view as usize, State::Failed(if problem.is_empty() { "The translation could not start." } else { problem }));
            }
            g_object_unref(view);
        }));
    };
    let Some(host) = host else { return again(pairs, texts) };
    let code = format!("return JSON.stringify(await run({},{texts}));", json!(pairs));
    g_object_ref(view);
    ask_in(host, std::ptr::null(), &code, move |out| unsafe {
        if current(view as usize, run) {
            if matches!(serde_json::from_str(&out), Ok(Value::Array(_))) {
                set(view as usize, State::Working);
                on_page(view, &format!("vzPage.put({out}); return 'ok';"), move |_| step(view, run, pairs, false));
            } else {
                // Other languages are needed, or the engine stopped.
                again(pairs, texts);
            }
        }
        g_object_unref(view);
    });
}
unsafe fn stop(view: P) {
    TABS.with_borrow_mut(|t| t.remove(&(view as usize)));
    on_page(view, "vzPage.stop(); return 'ok';", |_| {});
    refresh();
}
pub fn forget(view: P) {
    TABS.with_borrow_mut(|t| t.remove(&(view as usize)));
}

// ---- The button in the address bar and its panel
pub unsafe fn attach(address: P) {
    let button = gtk_button_new();
    gtk_widget_set_name(button, c"flat".as_ptr());
    gtk_button_set_image(button, art::image(18, 18, r##"<path d="M2 4h8M6 2v2M8.5 4C8 8 5 10.500 2 11.500M4 6.500c1 2.500 3 4 5.500 5M9 16l3.500-8 3.500 8M10.300 13.500h4.400" fill="none" stroke="#f8f7ff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"##));
    gtk_widget_set_tooltip_text(button, c"Translate this page".as_ptr());
    on(button, "clicked", clicked as P, 0);
    gtk_widget_show_all(button);
    gtk_widget_hide(button);
    gtk_widget_set_no_show_all(button, 1);
    gtk_box_pack_start(address, button, 0, 0, 0);
    BUTTON.set(button);
}
pub unsafe fn hide_button() {
    gtk_widget_hide(BUTTON.get());
}
// Called after a look at the page in front.
pub unsafe fn seen(view: P, lang: &str, on_now: bool) {
    let lang = norm(lang);
    let key = view as usize;
    if !on_now {
        let again = TABS.with_borrow(|t| {
            t.get(&key).is_some_and(|t| t.site == site(view) && t.from == lang && !matches!(t.state, State::Failed(_)))
        });
        if again {
            start(view, lang.clone());
        } else {
            forget(view);
        }
        SPOKEN.set((key, lang.clone()));
    }
    let offer = !lang.is_empty() && lang != mine() && vault::page::pref("translate", true);
    if offer || TABS.with_borrow(|t| t.contains_key(&key)) {
        gtk_widget_show(BUTTON.get());
    }
}
unsafe extern "C" fn gone(_: P, _: P) {
    POPOVER.set(NIL);
}
unsafe fn popover(on_widget: P) -> P {
    if POPOVER.get().is_null() {
        let p = gtk_popover_new(on_widget);
        gtk_widget_set_name(p, c"panel".as_ptr());
        gtk_popover_set_position(p, 3);
        // GTK may destroy it together with the button that it points at.
        on(p, "destroy", gone as P, 0);
        POPOVER.set(p);
    }
    gtk_popover_set_relative_to(POPOVER.get(), on_widget);
    gtk_container_foreach(POPOVER.get(), remove, NIL);
    POPOVER.get()
}
unsafe fn line(into: P, words: &str, name: &str) {
    let label = gtk_label_new(c(words).as_ptr());
    gtk_widget_set_name(label, c(name).as_ptr());
    gtk_label_set_xalign(label, 0.0);
    gtk_box_pack_start(into, label, 0, 0, 0);
}
unsafe fn row(into: P, words: &str, cb: unsafe extern "C" fn(P, P), data: usize) {
    let button = gtk_button_new_with_label(c(words).as_ptr());
    gtk_widget_set_name(button, c"item".as_ptr());
    on(button, "clicked", cb as P, data);
    gtk_box_pack_start(into, button, 0, 0, 0);
}
unsafe fn refresh() {
    if !POPOVER.get().is_null() && gtk_widget_get_visible(POPOVER.get()) != 0 {
        panel();
    }
}
unsafe fn panel() {
    let Some(view) = front() else { return };
    let key = view as usize;
    let tab = TABS.with_borrow(|t| t.get(&key).map(|t| (t.from.clone(), t.to.clone(), t.state.clone())));
    let spoken = SPOKEN.with_borrow(|s| if s.0 == key { s.1.clone() } else { String::new() });
    let from = tab.as_ref().map_or(spoken, |t| t.0.clone());
    let to = tab.as_ref().map_or_else(mine, |t| t.1.clone());
    let list = popover(BUTTON.get());
    let body = gtk_box_new(1, 6);
    gtk_widget_set_size_request(body, 280, -1);
    line(body, "Translation", "heading");
    let named = |code: &str| if code.is_empty() { "Choose…".to_owned() } else { name(code).to_owned() };
    row(body, &format!("Page language:  {}", named(&from)), pick, 1);
    row(body, &format!("Translate to:  {}", named(&to)), pick, 2);
    match tab.as_ref().map(|t| &t.2) {
        Some(State::Getting(n)) => line(body, &format!("Getting the language… {n}%"), "keys"),
        Some(State::Working) => line(body, "Translating…", "keys"),
        Some(State::Done) => line(body, "Translated on this PC.", "keys"),
        Some(State::Failed(why)) => line(body, why, "keys"),
        None => line(body, "No page text leaves this PC.", "keys"),
    }
    if tab.as_ref().is_some_and(|t| !matches!(t.2, State::Failed(_))) {
        row(body, "Show original", original, 0);
    } else {
        row(body, "Translate this page", begin, 0);
    }
    gtk_container_add(list, body);
    gtk_widget_show_all(body);
    extra::show_panel(list);
}
// The list of languages. 0 chooses your language in the settings, 1 the page's, 2 the target.
unsafe fn languages(on_widget: P, what: usize) {
    let list = popover(on_widget);
    let body = gtk_box_new(1, 0);
    for (i, (_, language)) in LANGUAGES.iter().enumerate() {
        row(body, language, chosen, what * 100 + i);
    }
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_widget_set_size_request(scroll, 280, 360);
    gtk_container_add(scroll, body);
    gtk_container_add(list, scroll);
    gtk_widget_show_all(scroll);
    extra::show_panel(list);
}
pub unsafe fn pick_mine(on_widget: P) {
    languages(on_widget, 0);
}
unsafe extern "C" fn clicked(_: P, _: P) {
    panel();
}
unsafe extern "C" fn pick(_: P, what: P) {
    languages(BUTTON.get(), what as usize);
}
unsafe extern "C" fn chosen(_: P, data: P) {
    let (what, i) = (data as usize / 100, data as usize % 100);
    let Some((code, _)) = LANGUAGES.get(i) else { return };
    if what == 0 {
        choose(code);
        gtk_popover_popdown(POPOVER.get());
        // The list belongs to a button that the page is about to replace.
        gtk_popover_set_relative_to(POPOVER.get(), BUTTON.get());
        vault::page::go("Translation");
        return;
    }
    let Some(view) = front() else { return };
    let tab = TABS.with_borrow_mut(|t| t.remove(&(view as usize)));
    if tab.is_some() {
        on_page(view, "vzPage.stop(); return 'ok';", |_| {});
    }
    if what == 1 {
        SPOKEN.set((view as usize, (*code).into()));
    } else {
        choose(code);
    }
    panel();
}
unsafe extern "C" fn begin(_: P, _: P) {
    let Some(view) = front() else { return };
    let key = view as usize;
    let from = SPOKEN.with_borrow(|s| if s.0 == key { s.1.clone() } else { String::new() });
    let from = TABS.with_borrow(|t| t.get(&key).map(|t| t.from.clone())).unwrap_or(from);
    if from.is_empty() || from == mine() {
        languages(BUTTON.get(), 1);
        return;
    }
    start(view, from);
    panel();
}
unsafe extern "C" fn original(_: P, _: P) {
    if let Some(view) = front() {
        stop(view);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_languages() {
        assert_eq!(norm("fr_FR.UTF-8"), "fr");
        assert_eq!(norm("zh-TW"), "zh-Hant");
        assert_eq!(norm("C"), "");
        assert_eq!(route("fr", "de"), ["fr_en", "en_de"]);
    }
}
