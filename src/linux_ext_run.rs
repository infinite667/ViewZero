// Runs the parts of an extension that WebKitGTK knows nothing about: its background program, the
// window behind its button, and the chrome.* calls. linux_ext_api.js is the other end of this.
use super::*;
use std::{collections::{HashMap, HashSet}, sync::OnceLock};
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_view_get_type() -> usize;
    fn webkit_user_content_manager_new() -> P;
    fn webkit_settings_new() -> P;
    fn webkit_web_view_get_user_content_manager(w: P) -> P;
    fn webkit_user_content_manager_register_script_message_handler_with_reply(m: P, name: Str, world: Str) -> i32;
    fn webkit_user_content_manager_unregister_script_message_handler(m: P, name: Str, world: Str);
    fn webkit_script_message_reply_ref(r: P) -> P;
    fn webkit_script_message_reply_unref(r: P);
    fn webkit_script_message_reply_return_value(r: P, v: P);
    fn webkit_web_view_evaluate_javascript(w: P, s: Str, n: isize, world: Str, source: Str, cancel: P, done: P, data: P);
    fn webkit_web_view_evaluate_javascript_finish(w: P, result: P, error: P) -> P;
    fn webkit_navigation_action_get_navigation_type(a: P) -> i32;
    fn webkit_web_view_call_async_javascript_function(w: P, body: Str, n: isize, args: P, world: Str, source: Str, cancel: P, done: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_web_view_call_async_javascript_function_finish(w: P, result: P, error: P) -> P;
    fn webkit_web_view_set_cors_allowlist(w: P, list: P);
    fn webkit_web_view_load_uri(w: P, url: Str);
    fn webkit_web_view_reload(w: P);
    fn webkit_web_view_get_title(w: P) -> Str;
    fn webkit_web_view_is_loading(w: P) -> i32;
    fn webkit_web_view_is_playing_audio(w: P) -> i32;
    fn webkit_web_view_set_is_muted(w: P, on: i32);
    fn webkit_web_view_download_uri(w: P, url: Str) -> P;
    fn webkit_web_view_go_back(w: P);
    fn webkit_web_view_go_forward(w: P);
    fn webkit_web_context_register_uri_scheme(c: P, scheme: Str, f: unsafe extern "C" fn(P, P), data: P, free: P);
    fn webkit_web_context_get_security_manager(c: P) -> P;
    fn webkit_security_manager_register_uri_scheme_as_secure(m: P, s: Str);
    fn webkit_security_manager_register_uri_scheme_as_cors_enabled(m: P, s: Str);
    fn webkit_uri_scheme_request_get_uri(r: P) -> Str;
    fn webkit_uri_scheme_request_get_web_view(r: P) -> P;
    fn webkit_uri_scheme_request_finish_error(r: P, e: P);
    fn webkit_uri_scheme_request_finish_with_response(r: P, response: P);
    fn webkit_uri_scheme_response_new(stream: P, len: i64) -> P;
    fn webkit_uri_scheme_response_set_content_type(r: P, kind: Str);
    fn webkit_uri_scheme_response_set_http_headers(r: P, headers: P);
}
#[link(name = "javascriptcoregtk-4.1")]
extern "C" {
    fn jsc_value_is_string(v: P) -> i32;
    fn jsc_value_to_string(v: P) -> *mut std::ffi::c_char;
    fn jsc_context_new() -> P;
    fn jsc_value_to_json(v: P, indent: u32) -> *mut std::ffi::c_char;
    fn jsc_value_new_string(c: P, s: Str) -> P;
}
#[link(name = "soup-3.0")]
extern "C" {
    fn soup_message_headers_new(kind: i32) -> P;
    fn soup_message_headers_append(h: P, name: Str, value: Str);
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_memory_input_stream_new_from_bytes(b: P) -> P;
    fn g_io_error_quark() -> u32;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_new(kind: usize, first: Str, ...) -> P;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_bytes_new(p: *const u8, n: usize) -> P;
    fn g_bytes_unref(b: P);
    fn g_error_new_literal(domain: u32, code: i32, text: Str) -> P;
    fn g_error_free(e: P);
    fn g_free(p: P);
    fn g_object_ref_sink(o: P) -> P;
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_popdown(p: P);
    fn gtk_popover_new(relative: P) -> P;
    fn gtk_popover_set_position(p: P, position: i32);
    fn gtk_window_set_transient_for(w: P, parent: P);
    fn gtk_window_present(w: P);
}
const API: &str = include_str!("linux_ext_api.js");
const START: &str = "_viewzero_start.html";
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Background,
    Popup,
    Window,
}
// A view that shows a page of an extension.
struct Page {
    view: P,
    id: String,
    kind: Kind,
    // The window or the panel around it.
    around: P,
    // The background program listens. Until then its news waits here.
    ready: bool,
    waiting: Vec<String>,
}
// One place that can listen: a page of the extension, or its scripts in a tab.
#[derive(Clone, Copy, PartialEq)]
struct End {
    view: P,
    content: bool,
}
// A question that others were asked.
struct Asked {
    reply: P,
    left: usize,
    heard: bool,
}
#[derive(Default)]
struct State {
    pages: Vec<Page>,
    stores: HashMap<String, Value>,
    session: HashMap<String, Value>,
    unsaved: HashSet<String>,
    asked: HashMap<u64, Asked>,
    ports: HashMap<String, (String, Vec<End>)>,
    tabs: HashMap<usize, u32>,
    next: u64,
    // Extensions that the person used on a tab. Until its page changes they may read it.
    granted: HashSet<(String, usize)>,
    popups: HashMap<String, String>,
    // Which extensions talk with which content manager.
    joined: HashSet<(usize, String)>,
    front: usize,
}
thread_local! {
    static RUN: RefCell<State> = RefCell::default();
    // Shown by the panel under the puzzle button.
    static UNDER: Cell<P> = const { Cell::new(NIL) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}
pub static REGISTERED: Mutex<Option<HashMap<String, Vec<Value>>>> = Mutex::new(None);
fn key() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        let bytes = vault::store::random::<16>().unwrap_or([7; 16]);
        format!("vz{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
    })
}
fn handler(id: &str) -> String {
    format!("vz{id}")
}
pub fn world(id: &str) -> String {
    format!("vz-{id}")
}
fn next() -> u64 {
    RUN.with_borrow_mut(|s| {
        s.next += 1;
        s.next
    })
}
// ---- Files of an extension
fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn kind_of(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}
// Only files inside the folder of the extension, also when a link leads out of it.
fn file(dir: &Path, path: &str) -> Option<PathBuf> {
    let base = dir.canonicalize().ok()?;
    let real = dir.join(path.trim_start_matches('/')).canonicalize().ok()?;
    (real.starts_with(&base) && real.is_file()).then_some(real)
}
fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = text.strip_prefix(first) else { return false };
    let parts: Vec<_> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for part in middle {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}
// Whether an address fits one of Chrome's patterns.
pub fn fits(pattern: &str, url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://").filter(|u| u.0 == "http" || u.0 == "https") else { return false };
    if pattern == "<all_urls>" {
        return true;
    }
    let Some((ps, pr)) = pattern.split_once("://") else { return false };
    let host = crate::rules::hostname(url);
    let path = format!("/{}", rest.split_once('/').map_or("", |r| r.1).split('#').next().unwrap_or(""));
    let (ph, pp) = pr.split_once('/').unwrap_or((pr, "*"));
    let ph = ph.split(':').next().unwrap_or("");
    let here = match ph.strip_prefix("*.") {
        Some(end) => host == end || host.strip_suffix(end).is_some_and(|h| h.ends_with('.')),
        None => ph == "*" || ph == host,
    };
    (ps == "*" || ps == scheme) && here && glob(&format!("/{pp}"), &path)
}
fn words<'a>(m: &'a Value, lists: &[&str]) -> Vec<&'a str> {
    lists.iter().flat_map(|l| m[*l].as_array().into_iter().flatten()).filter_map(Value::as_str).collect()
}
// The sites that an extension may read and change.
fn sites(m: &Value) -> Vec<&str> {
    words(m, &["host_permissions", "permissions"]).into_iter().filter(|p| *p == "<all_urls>" || p.contains("://")).collect()
}
fn may(id: &str, m: &Value, view: P, url: &str) -> bool {
    sites(m).iter().any(|p| fits(p, url)) || RUN.with_borrow(|s| s.granted.contains(&(id.to_owned(), view as usize)))
}
fn is_page(view: P) -> bool {
    RUN.with_borrow(|s| s.pages.iter().any(|p| p.view == view))
}
// The page that starts the background program.
fn start_page(m: &Value) -> String {
    let b = &m["background"];
    let one = |f: &str, module: bool| {
        let f = f.replace('&', "&amp;").replace('"', "&quot;");
        format!("<script {}src=\"/{}\"></script>", if module { "type=\"module\" " } else { "" }, f.trim_start_matches('/'))
    };
    let module = b["type"] == "module";
    let scripts: String = match b["service_worker"].as_str() {
        Some(f) => one(f, module),
        None => b["scripts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| one(f, module)).collect(),
    };
    format!("<!doctype html><meta charset=\"utf-8\"><title>Background</title><body>{scripts}")
}
unsafe extern "C" fn serve(request: P, _: P) {
    let url = string(webkit_uri_scheme_request_get_uri(request));
    let ours = is_page(webkit_uri_scheme_request_get_web_view(request));
    let found = (|| {
        let rest = url.strip_prefix("chrome-extension://")?;
        let (id, path) = rest.split_once('/')?;
        let path = decoded(path.split(['?', '#']).next()?);
        if !valid(id) || private() {
            return None;
        }
        let dir = folder().join(id);
        let m = manifest(&dir)?;
        if ours && path == START {
            // Older programs load their parts by text, which needs this one permission.
            let worker = m["background"]["service_worker"].as_str().and_then(|f| fs::read_to_string(file(&dir, f)?).ok());
            let eval = worker.is_some_and(|w| w.contains("importScripts"));
            return Some((start_page(&m).into_bytes(), "text/html", eval));
        }
        // Websites get only what the extension shows to them.
        let shown = m["web_accessible_resources"].as_array().into_iter().flatten().any(|r| {
            let list: Vec<_> = r.as_str().into_iter().chain(words(r, &["resources"])).collect();
            list.iter().any(|p| glob(p.trim_start_matches('/'), &path))
        });
        if !ours && !shown {
            return None;
        }
        let mut data = fs::read(file(&dir, &path)?).ok()?;
        let kind = kind_of(&path);
        if kind == "text/css" {
            data = String::from_utf8_lossy(&data).replace("__MSG_@@extension_id__", id).into_bytes();
        }
        Some((data, kind, false))
    })();
    let Some((data, kind, eval)) = found else {
        let e = g_error_new_literal(g_io_error_quark(), 1, c"Not found".as_ptr());
        webkit_uri_scheme_request_finish_error(request, e);
        return g_error_free(e);
    };
    let bytes = g_bytes_new(data.as_ptr(), data.len());
    let stream = g_memory_input_stream_new_from_bytes(bytes);
    g_bytes_unref(bytes);
    let answer = webkit_uri_scheme_response_new(stream, data.len() as i64);
    g_object_unref(stream);
    webkit_uri_scheme_response_set_content_type(answer, c(kind).as_ptr());
    let headers = soup_message_headers_new(1);
    soup_message_headers_append(headers, c"Access-Control-Allow-Origin".as_ptr(), c"*".as_ptr());
    if kind == "text/html" {
        // The rule of Chrome: a program may only come from the extension itself.
        let more = if eval { " 'unsafe-eval'" } else { "" };
        let rule = format!("script-src 'self' 'wasm-unsafe-eval'{more}; object-src 'self'");
        soup_message_headers_append(headers, c"Content-Security-Policy".as_ptr(), c(&rule).as_ptr());
    }
    webkit_uri_scheme_response_set_http_headers(answer, headers);
    webkit_uri_scheme_request_finish_with_response(request, answer);
    g_object_unref(answer);
}
pub unsafe fn engine(context: P) {
    if private() {
        return;
    }
    webkit_web_context_register_uri_scheme(context, c"chrome-extension".as_ptr(), serve, NIL, NIL);
    let manager = webkit_web_context_get_security_manager(context);
    webkit_security_manager_register_uri_scheme_as_secure(manager, c"chrome-extension".as_ptr());
    webkit_security_manager_register_uri_scheme_as_cors_enabled(manager, c"chrome-extension".as_ptr());
}

// ---- The script with the calls
fn language() -> String {
    let l = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_MESSAGES")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let l = l.split(['.', '@']).next().unwrap_or("").to_owned();
    if l.len() < 2 || l == "POSIX" { "en".into() } else { l }
}
// The texts in the language of the system, with English or the first language behind it.
fn texts(m: &Value, dir: &Path) -> Value {
    let lang = language();
    let short = lang.split('_').next().unwrap_or("en").to_owned();
    let mut out = serde_json::Map::new();
    for l in [m["default_locale"].as_str().unwrap_or(""), &short, &lang] {
        if l.is_empty() || l.contains(['/', '.']) {
            continue;
        }
        let read = fs::read_to_string(dir.join("_locales").join(l).join("messages.json")).ok();
        let Some(Value::Object(all)) = read.and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()) else { continue };
        for (k, v) in all {
            let places: serde_json::Map<_, _> = v["placeholders"].as_object().into_iter().flatten().map(|(k, p)| (k.to_lowercase(), p["content"].clone())).collect();
            out.insert(k.to_lowercase(), serde_json::json!([v["message"], places]));
        }
    }
    Value::Object(out)
}
pub fn api(id: &str, m: &Value, kind: &str) -> String {
    let dir = folder().join(id);
    let base = m["background"]["service_worker"].as_str().unwrap_or("");
    let config = serde_json::json!({
        "id": id, "key": key(), "handler": handler(id), "kind": kind, "manifest": m,
        "texts": texts(m, &dir), "lang": language(), "base": format!("chrome-extension://{id}/{}", base.trim_start_matches('/')),
    });
    format!("({})({config});", API.trim_end())
}
// Lets the scripts of these extensions talk to ViewZero, and no others.
pub unsafe fn join(m: P, on: &[String]) {
    let old: Vec<String> = RUN.with_borrow(|s| s.joined.iter().filter(|j| j.0 == m as usize).map(|j| j.1.clone()).collect());
    for id in old.iter().filter(|o| !on.contains(o)) {
        webkit_user_content_manager_unregister_script_message_handler(m, c(&handler(id)).as_ptr(), c(&world(id)).as_ptr());
        RUN.with_borrow_mut(|s| s.joined.remove(&(m as usize, id.clone())));
    }
    for id in on.iter().filter(|o| !old.contains(o)) {
        listen(m, id, Some(&world(id)));
        RUN.with_borrow_mut(|s| s.joined.insert((m as usize, id.clone())));
    }
}
unsafe fn listen(m: P, id: &str, world: Option<&str>) {
    let name = handler(id);
    on_signal(m, &format!("script-message-with-reply-received::{name}"), id);
    let world = world.map(c);
    webkit_user_content_manager_register_script_message_handler_with_reply(m, c(&name).as_ptr(), world.as_ref().map_or(std::ptr::null(), |w| w.as_ptr()));
}
// Each extension gets one name that stays, because the signal only carries a number.
unsafe fn on_signal(m: P, signal: &str, id: &str) {
    thread_local!(static NAMES: RefCell<HashMap<String, &'static String>> = RefCell::default());
    let name = NAMES.with_borrow_mut(|n| *n.entry(id.into()).or_insert_with(|| Box::leak(Box::new(id.to_owned()))));
    // Only once for each manager.
    thread_local!(static HEARD: RefCell<HashSet<(usize, String)>> = RefCell::default());
    if HEARD.with_borrow_mut(|h| h.insert((m as usize, id.into()))) {
        on(m, signal, received as P, name as *const String as usize);
        HEARD_GONE.with_borrow_mut(|g| g.push(forget_heard));
    }
    fn forget_heard(m: usize) {
        HEARD.with_borrow_mut(|h| h.retain(|x| x.0 != m));
    }
}
thread_local!(static HEARD_GONE: RefCell<Vec<fn(usize)>> = const { RefCell::new(vec![]) });
// A tab or a page is gone.
pub unsafe fn forget(view: P, manager: P) {
    if let Some(f) = HEARD_GONE.with_borrow(|g| g.first().copied()) {
        f(manager as usize);
    }
    RUN.with_borrow_mut(|s| {
        s.joined.retain(|j| j.0 != manager as usize);
        s.granted.retain(|g| g.1 != view as usize);
    });
    left(view);
    if let Some(n) = RUN.with_borrow_mut(|s| s.tabs.remove(&(view as usize))) {
        tell_all("tabs.onRemoved", &serde_json::json!([n, {"windowId": 1, "isWindowClosing": false}]));
    }
}
// Ports from this view have lost one end.
unsafe fn left(view: P) {
    let gone: Vec<_> = RUN.with_borrow(|s| s.ports.iter().filter(|p| p.1.1.iter().any(|e| e.view == view)).map(|p| (p.0.clone(), p.1.0.clone())).collect());
    for (n, id) in gone {
        close_port(&id, &n, view);
    }
}
unsafe fn close_port(id: &str, n: &str, from: P) {
    let ends = RUN.with_borrow_mut(|s| {
        let Some((_, ends)) = s.ports.get_mut(n) else { return vec![] };
        // The first end opened the port. Others can leave while one still listens.
        let first = ends.first().is_some_and(|e| e.view == from);
        ends.retain(|e| e.view != from);
        if first || ends.len() < 2 { s.ports.remove(n).map_or(vec![], |p| p.1) } else { vec![] }
    });
    for end in ends {
        tell(id, end, "closed", &serde_json::json!({ "n": n }));
    }
}

// ---- Telling the places of an extension something
unsafe fn tell(id: &str, end: End, kind: &str, data: &Value) {
    let line = format!("globalThis[{:?}]?.({:?},{data})", key(), kind);
    if !end.content {
        // News for a background program that is still starting waits.
        let late = RUN.with_borrow_mut(|s| {
            let Some(p) = s.pages.iter_mut().find(|p| p.view == end.view) else { return true };
            if !p.ready {
                p.waiting.push(line.clone());
            }
            !p.ready
        });
        if late {
            return;
        }
    }
    let world = c(&world(id));
    let world = if end.content { world.as_ptr() } else { std::ptr::null() };
    webkit_web_view_evaluate_javascript(end.view, c(&line).as_ptr(), -1, world, std::ptr::null(), NIL, NIL, NIL);
}
fn pages(id: &str) -> Vec<End> {
    RUN.with_borrow(|s| s.pages.iter().filter(|p| p.id == id).map(|p| End { view: p.view, content: false }).collect())
}
// An event for every extension that has a page open.
unsafe fn tell_all(name: &str, args: &Value) {
    let all: Vec<_> = RUN.with_borrow(|s| s.pages.iter().map(|p| (p.id.clone(), p.view)).collect());
    for (id, view) in all {
        tell(&id, End { view, content: false }, name, args);
    }
}

// ---- Tabs
fn views() -> Vec<P> {
    TAB_VIEWS.with_borrow(|v| v.iter().map(|v| *v as P).collect())
}
fn number(view: P) -> u32 {
    RUN.with_borrow_mut(|s| {
        if let Some(n) = s.tabs.get(&(view as usize)) {
            return *n;
        }
        s.next += 1;
        let n = s.next as u32;
        s.tabs.insert(view as usize, n);
        n
    })
}
fn tab_view(n: &Value) -> Option<P> {
    let Some(n) = n.as_u64() else { return extra::front_view() };
    RUN.with_borrow(|s| s.tabs.iter().find(|t| u64::from(*t.1) == n).map(|t| *t.0 as P))
}
unsafe fn tab(id: &str, m: &Value, view: P) -> Value {
    let url = string(webkit_web_view_get_uri(view));
    let front = extra::front_view() == Some(view);
    let mut t = serde_json::json!({
        "id": number(view), "index": views().iter().position(|v| *v == view).unwrap_or(0), "windowId": 1,
        "active": front, "highlighted": front, "selected": front, "pinned": false, "incognito": false,
        "status": if webkit_web_view_is_loading(view) != 0 { "loading" } else { "complete" },
        "audible": webkit_web_view_is_playing_audio(view) != 0, "discarded": false, "autoDiscardable": true, "groupId": -1,
        "mutedInfo": { "muted": false }, "width": 1280, "height": 800,
    });
    // The address and title only for those that may know them.
    if words(m, &["permissions"]).contains(&"tabs") || may(id, m, view, &url) {
        t["url"] = url.into();
        t["title"] = string(webkit_web_view_get_title(view)).into();
    }
    t
}
unsafe fn query(id: &str, m: &Value, q: &Value) -> Vec<Value> {
    let patterns: Vec<_> = q["url"].as_str().into_iter().chain(words(q, &["url"])).map(str::to_owned).collect();
    views().into_iter().filter(|v| !v.is_null()).map(|v| tab(id, m, v)).filter(|t| {
        let same = |k: &str| q[k].is_null() || q[k] == t[k];
        let window = q["windowId"].as_i64().is_none_or(|w| w == 1 || w == -2);
        let url = t["url"].as_str().unwrap_or("");
        same("active") && same("highlighted") && same("status") && same("audible") && same("index") && same("pinned") && window
            && q["currentWindow"] != false && q["lastFocusedWindow"] != false
            && (patterns.is_empty() || patterns.iter().any(|p| fits(p, url)))
    }).collect()
}
// Called when a page in a tab starts, shows and ends loading.
pub unsafe fn loading(view: P, event: i32) {
    if private() {
        return;
    }
    begin();
    if event == 2 {
        // The scripts of the page before are gone.
        left(view);
        RUN.with_borrow_mut(|s| s.granted.retain(|g| g.1 != view as usize));
    }
    if event != 2 && event != 3 {
        return;
    }
    let all: Vec<_> = RUN.with_borrow(|s| s.pages.iter().map(|p| (p.id.clone(), p.view)).collect());
    for (id, page) in all {
        let Some(m) = manifest(&folder().join(&id)) else { continue };
        let t = tab(&id, &m, view);
        let mut change = serde_json::json!({ "status": if event == 3 { "complete" } else { "loading" } });
        if event == 2 && !t["url"].is_null() {
            change["url"] = t["url"].clone();
        }
        tell(&id, End { view: page, content: false }, "tabs.onUpdated", &serde_json::json!([t["id"], change, t]));
    }
}
// Called when the tab bar was drawn.
pub unsafe fn front_changed() {
    if RUN.with_borrow(|s| s.pages.is_empty()) {
        return;
    }
    let front = extra::front_view().unwrap_or(NIL);
    if RUN.with_borrow_mut(|s| std::mem::replace(&mut s.front, front as usize)) != front as usize && !front.is_null() {
        tell_all("tabs.onActivated", &serde_json::json!([{ "tabId": number(front), "windowId": 1 }]));
    }
}

// ---- The pages of extensions
// The engine lets the timers of a page that nobody sees run once a second at most. An extension works
// out of sight and has to answer at once. WebKitGTK before 2.42 has no switch for it.
unsafe fn keep_awake(settings: P) {
    extern "C" {
        fn dlsym(library: P, name: Str) -> P;
    }
    let find = |name: &std::ffi::CStr| Some(dlsym(NIL, name.as_ptr())).filter(|f| !f.is_null());
    let (Some(all), Some(length), Some(get), Some(name), Some(set), Some(done)) = (
        find(c"webkit_settings_get_all_features"),
        find(c"webkit_feature_list_get_length"),
        find(c"webkit_feature_list_get"),
        find(c"webkit_feature_get_identifier"),
        find(c"webkit_settings_set_feature_enabled"),
        find(c"webkit_feature_list_unref"),
    ) else {
        return;
    };
    let all: unsafe extern "C" fn() -> P = std::mem::transmute(all);
    let length: unsafe extern "C" fn(P) -> usize = std::mem::transmute(length);
    let get: unsafe extern "C" fn(P, usize) -> P = std::mem::transmute(get);
    let name: unsafe extern "C" fn(P) -> Str = std::mem::transmute(name);
    let set: unsafe extern "C" fn(P, P, i32) = std::mem::transmute(set);
    let done: unsafe extern "C" fn(P) = std::mem::transmute(done);
    let list = all();
    for i in 0..length(list) {
        let feature = get(list, i);
        if string(name(feature)) == "HiddenPageDOMTimerThrottling" {
            set(settings, feature, 0);
        }
    }
    done(list);
}
unsafe fn make_page(id: &str, m: &Value, kind: Kind, around: P) -> P {
    let (manager, settings) = (webkit_user_content_manager_new(), webkit_settings_new());
    // They share one process with each other, which saves memory.
    let other = RUN.with_borrow(|s| s.pages.first().map(|p| p.view));
    let (name, value) = other.map_or((c"web-context", CONTEXT.get()), |v| (c"related-view", v));
    let view = g_object_ref_sink(g_object_new(
        webkit_web_view_get_type(), name.as_ptr(), value, c"user-content-manager".as_ptr(), manager, c"settings".as_ptr(), settings, NIL,
    ));
    g_object_unref(manager);
    g_object_unref(settings);
    if std::env::var_os("VIEWZERO_EXT_LOG").is_some() {
        g_object_set(settings, c"enable-write-console-messages-to-stdout".as_ptr(), 1i32, NIL);
    }
    if kind == Kind::Background {
        keep_awake(settings);
    }
    let word = match kind {
        Kind::Background => "background",
        Kind::Popup => "popup",
        Kind::Window => "window",
    };
    let own = format!("chrome-extension://{id}/*");
    let source = api(id, m, word);
    let allow = [c(&own)];
    let list = [allow[0].as_ptr(), std::ptr::null()];
    let s = webkit_user_script_new(c(&source).as_ptr(), 0, 0, list.as_ptr() as P, NIL);
    webkit_user_content_manager_add_script(manager, s);
    listen(manager, id, None);
    // Its own sites answer it, although it is not one of them.
    let open: Vec<_> = patterns(&serde_json::json!(sites(m))).iter().map(|p| c(p)).collect();
    let mut list: Vec<Str> = open.iter().map(|p| p.as_ptr()).collect();
    list.push(std::ptr::null());
    webkit_web_view_set_cors_allowlist(view, list.as_ptr() as P);
    on(view, "decide-policy", decide as P, 0);
    on(view, "create", opened as P, 0);
    RUN.with_borrow_mut(|s| s.pages.push(Page { view, id: id.into(), kind, around, ready: kind != Kind::Background, waiting: vec![] }));
    view
}
// Only its own pages belong here. Websites open in a tab.
unsafe extern "C" fn decide(view: P, d: P, kind: i32, _: P) -> i32 {
    if kind > 1 {
        return 0;
    }
    let action = webkit_navigation_policy_decision_get_navigation_action(d);
    let url = string(webkit_uri_request_get_uri(webkit_navigation_action_get_request(action)));
    let own = RUN.with_borrow(|s| s.pages.iter().find(|p| p.view == view).map(|p| format!("chrome-extension://{}/", p.id)));
    // Only a click leads to a website. Frames load by themselves, and only the own pages get the calls.
    let clicked = webkit_navigation_action_get_navigation_type(action) == 0;
    if kind == 0 && (!clicked || own.is_some_and(|o| url.starts_with(&o))) {
        return 0;
    }
    webkit_policy_decision_ignore(d);
    visit(&url);
    1
}
unsafe extern "C" fn opened(_: P, action: P, _: P) -> P {
    visit(&string(webkit_uri_request_get_uri(webkit_navigation_action_get_request(action))));
    NIL
}
unsafe extern "C" fn visit_later(url: P) -> i32 {
    let url = *Box::from_raw(url.cast::<String>());
    if let Some(rest) = url.strip_prefix("chrome-extension://") {
        if let Some((id, path)) = rest.split_once('/') {
            window(id, path);
        }
    } else {
        close_popup();
        dispatch(Event::Open(url));
    }
    0
}
unsafe fn visit(url: &str) {
    if allowed(url) || url.starts_with("chrome-extension://") {
        g_idle_add(visit_later, Box::into_raw(Box::new(url.to_owned())).cast());
    }
}
unsafe fn drop_page(view: P) {
    let Some(p) = RUN.with_borrow_mut(|s| s.pages.iter().position(|p| p.view == view).map(|i| s.pages.remove(i))) else { return };
    forget(view, webkit_web_view_get_user_content_manager(view));
    gtk_widget_destroy(p.view);
    g_object_unref(p.view);
}
unsafe extern "C" fn start(_: P) -> i32 {
    for e in list().into_iter().filter(|e| e.on) {
        background(&e.id);
    }
    0
}
// Background programs start with the first web page. The home page needs no engine.
pub unsafe fn begin() {
    if !STARTED.replace(true) {
        g_timeout_add(400, start, NIL);
    }
}
unsafe fn background(id: &str) {
    let Some(m) = manifest(&folder().join(id)) else { return };
    let b = &m["background"];
    let has = b["service_worker"].is_string() || b["scripts"].is_array() || b["page"].is_string();
    if !has || RUN.with_borrow(|s| s.pages.iter().any(|p| p.id == id && p.kind == Kind::Background)) {
        return;
    }
    let view = make_page(id, &m, Kind::Background, NIL);
    let page = b["page"].as_str().unwrap_or(START).trim_start_matches('/');
    webkit_web_view_load_uri(view, c(&format!("chrome-extension://{id}/{page}")).as_ptr());
}
// After an extension was added, changed, switched or removed.
pub unsafe fn changed(id: &str) {
    let old: Vec<_> = RUN.with_borrow(|s| s.pages.iter().filter(|p| p.id == id).map(|p| (p.view, p.around, p.kind)).collect());
    for (view, around, kind) in old {
        if kind == Kind::Window { gtk_widget_destroy(around) } else { drop_page(view) }
    }
    if let Some(all) = REGISTERED.lock().unwrap().as_mut() {
        all.remove(id);
    }
    RUN.with_borrow_mut(|s| {
        s.session.remove(id);
        s.popups.remove(id);
    });
    if STARTED.get() && list().iter().any(|e| e.id == id && e.on) {
        background(id);
    }
}
// What is installed for the first time or new since the last start hears about it.
unsafe fn ready(view: P, id: &str, m: &Value) {
    let waiting = RUN.with_borrow_mut(|s| {
        let Some(p) = s.pages.iter_mut().find(|p| p.view == view) else { return vec![] };
        p.ready = true;
        std::mem::take(&mut p.waiting)
    });
    let end = End { view, content: false };
    let (version, note) = (m["version"].as_str().unwrap_or("0"), folder().join(id).join(".seen"));
    let seen = fs::read_to_string(&note).ok();
    if seen.as_deref() != Some(version) {
        let _ = fs::write(&note, version);
        let reason = seen.map_or(serde_json::json!({ "reason": "install" }), |v| serde_json::json!({ "reason": "update", "previousVersion": v }));
        tell(id, end, "runtime.onInstalled", &serde_json::json!([reason]));
    }
    tell(id, end, "runtime.onStartup", &serde_json::json!([]));
    for line in waiting {
        webkit_web_view_evaluate_javascript(view, c(&line).as_ptr(), -1, std::ptr::null(), std::ptr::null(), NIL, NIL, NIL);
    }
}

// ---- The panel behind the button of an extension, and its larger window
unsafe fn close_popup() {
    let around = RUN.with_borrow(|s| s.pages.iter().find(|p| p.kind == Kind::Popup).map(|p| p.around));
    if let Some(a) = around {
        gtk_popover_popdown(a);
    }
}
unsafe extern "C" fn popup_closed(pop: P, view: P) {
    drop_page(view);
    g_idle_add(destroy_later, pop);
    extra::redraw();
}
unsafe extern "C" fn destroy_later(w: P) -> i32 {
    gtk_widget_destroy(w);
    0
}
pub unsafe fn click(id: &str, under: P) {
    UNDER.set(under);
    let Some(m) = manifest(&folder().join(id)) else { return };
    if !start_engine() {
        return;
    }
    begin();
    background(id);
    // With this click the person lets it see the page in front.
    if let Some(view) = extra::front_view() {
        RUN.with_borrow_mut(|s| s.granted.insert((id.into(), view as usize)));
    }
    let page = popup_of(id, &m);
    if page.is_empty() {
        let t = extra::front_view().map_or(Value::Null, |v| tab(id, &m, v));
        for end in pages(id) {
            tell(id, end, "action.onClicked", &serde_json::json!([t]));
        }
        return;
    }
    close_popup();
    let pop = gtk_popover_new(under);
    gtk_widget_set_name(pop, c"panel".as_ptr());
    gtk_popover_set_position(pop, 3);
    let view = make_page(id, &m, Kind::Popup, pop);
    gtk_widget_set_size_request(view, 300, 60);
    gtk_container_add(pop, view);
    on(pop, "closed", popup_closed as P, view as usize);
    gtk_widget_show_all(view);
    webkit_web_view_load_uri(view, c(&format!("chrome-extension://{id}/{page}")).as_ptr());
    extra::show_panel(pop);
}
pub fn popup_of(id: &str, m: &Value) -> String {
    let set = RUN.with_borrow(|s| s.popups.get(id).cloned());
    let own = ["action", "browser_action", "page_action"].iter().find_map(|k| m[*k]["default_popup"].as_str());
    set.unwrap_or_else(|| own.unwrap_or("").into()).trim_start_matches('/').into()
}
unsafe extern "C" fn window_closed(_: P, view: P) {
    drop_page(view);
}
pub unsafe fn window(id: &str, page: &str) {
    let Some(m) = manifest(&folder().join(id)).filter(|_| valid(id) && !private()) else { return };
    if !start_engine() {
        return;
    }
    begin();
    background(id);
    let win = gtk_window_new(0);
    gtk_window_set_title(win, c(&name(&m, &folder().join(id))).as_ptr());
    gtk_window_set_default_size(win, 920, 680);
    gtk_window_set_transient_for(win, WIN.get());
    let view = make_page(id, &m, Kind::Window, win);
    gtk_container_add(win, view);
    on(win, "destroy", window_closed as P, view as usize);
    webkit_web_view_load_uri(view, c(&format!("chrome-extension://{id}/{}", page.trim_start_matches('/'))).as_ptr());
    gtk_widget_show_all(win);
    gtk_window_present(win);
}

// ---- Storage. One file for each extension, beside its folder.
fn store_file(id: &str) -> PathBuf {
    folder().with_file_name("extension-data").join(format!("{id}.json"))
}
fn with_store<T>(id: &str, area: &str, f: impl FnOnce(&mut serde_json::Map<String, Value>) -> T) -> T {
    RUN.with_borrow_mut(|s| {
        let all = if area == "session" {
            s.session.entry(id.into()).or_insert(Value::Null)
        } else {
            s.stores.entry(id.into()).or_insert_with(|| fs::read_to_string(store_file(id)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
        };
        if !all[area].is_object() {
            if !all.is_object() {
                *all = serde_json::json!({});
            }
            all[area] = serde_json::json!({});
        }
        f(all[area].as_object_mut().unwrap())
    })
}
unsafe extern "C" fn save(_: P) -> i32 {
    save_now();
    0
}
pub fn save_now() {
    let all: Vec<_> = RUN.with_borrow_mut(|s| {
        let ids = std::mem::take(&mut s.unsaved);
        ids.into_iter().filter_map(|id| s.stores.get(&id).map(|v| (id, v.to_string()))).collect()
    });
    for (id, text) in all {
        use std::os::unix::fs::OpenOptionsExt;
        let (file, new) = (store_file(&id), store_file(&id).with_extension("new"));
        let _ = fs::create_dir_all(file.parent().unwrap());
        let done = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)
            .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
            .and_then(|_| fs::rename(&new, &file));
        let _ = done;
    }
}
pub fn remove_data(id: &str) {
    RUN.with_borrow_mut(|s| {
        s.stores.remove(id);
        s.unsaved.remove(id);
    });
    let _ = fs::remove_file(store_file(id));
}
unsafe fn store_changed(id: &str, area: &str, changes: Value) {
    if changes.as_object().is_none_or(|c| c.is_empty()) {
        return;
    }
    if area != "session" && RUN.with_borrow_mut(|s| {
        let first = s.unsaved.is_empty();
        s.unsaved.insert(id.into());
        first
    }) {
        g_timeout_add(500, save, NIL);
    }
    let data = serde_json::json!({ "area": area, "changes": changes });
    let tabs = views().into_iter().filter(|v| !v.is_null()).map(|view| End { view, content: true });
    for end in pages(id).into_iter().chain(tabs) {
        tell(id, end, "changed", &data);
    }
}

// ---- The calls
struct Ask {
    id: String,
    m: Value,
    view: P,
    content: bool,
    reply: P,
}
unsafe fn answer(reply: P, value: Value) {
    let context = jsc_context_new();
    let v = jsc_value_new_string(context, c(&value.to_string().replace('\0', "")).as_ptr());
    webkit_script_message_reply_return_value(reply, v);
    g_object_unref(v);
    g_object_unref(context);
}
unsafe fn words_of(value: P) -> Option<String> {
    if value.is_null() || jsc_value_is_string(value) == 0 {
        return None;
    }
    let p = jsc_value_to_string(value);
    let s = string(p);
    g_free(p.cast());
    Some(s)
}
unsafe extern "C" fn received(manager: P, value: P, reply: P, id: P) -> i32 {
    let id = (*(id as *const String)).clone();
    let at = |v: &P| webkit_web_view_get_user_content_manager(*v) == manager;
    let page = RUN.with_borrow(|s| s.pages.iter().map(|p| p.view).collect::<Vec<_>>()).into_iter().find(at);
    let view = page.or_else(|| panels::VIEWS.with_borrow(Clone::clone).into_iter().find(at));
    let ask = words_of(value).and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|a| a["key"] == key());
    let (Some(view), Some(ask), Some(m)) = (view, ask, manifest(&folder().join(&id))) else {
        answer(reply, serde_json::json!({ "error": "Extension context invalidated." }));
        return 1;
    };
    let from = Ask { id, m, view, content: page.is_none(), reply };
    let op = ask["op"].as_str().unwrap_or("").to_owned();
    match run(&from, &op, &ask["args"]) {
        Ok(Some(v)) => answer(reply, serde_json::json!({ "value": v })),
        Ok(None) => {} // The answer comes later.
        Err(why) => answer(reply, serde_json::json!({ "error": why })),
    }
    1
}
type Said = Result<Option<Value>, String>;
const NOBODY: &str = "Could not establish connection. Receiving end does not exist.";
unsafe fn sender(a: &Ask) -> Value {
    let url = string(webkit_web_view_get_uri(a.view));
    let origin = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let mut s = serde_json::json!({ "id": a.id, "url": url, "origin": origin });
    if a.content {
        s["tab"] = tab(&a.id, &a.m, a.view);
        s["tab"]["url"] = s["url"].clone();
        s["frameId"] = 0.into();
    }
    s
}
// Who hears a message: the scripts in one tab, or all other pages of the extension.
unsafe fn ears(a: &Ask, d: &Value) -> Vec<End> {
    if d["tab"].is_null() {
        // The first page can ask before the background program was started.
        background(&a.id);
        pages(&a.id).into_iter().filter(|e| e.view != a.view).collect()
    } else {
        tab_view(&d["tab"]).map(|view| End { view, content: true }).into_iter().collect()
    }
}
unsafe fn run(a: &Ask, op: &str, d: &Value) -> Said {
    let id = &a.id;
    let done = Ok(Some(Value::Null));
    let area = d["area"].as_str().filter(|a| ["local", "sync", "session", "managed"].contains(a)).unwrap_or("local");
    match op {
        "get" => Ok(Some(with_store(id, area, |s| match d["keys"].as_array() {
            None => Value::Object(s.clone()),
            Some(keys) => Value::Object(keys.iter().filter_map(|k| Some((k.as_str()?.to_owned(), s.get(k.as_str()?)?.clone()))).collect()),
        }))),
        "set" => {
            let mut changes = serde_json::Map::new();
            with_store(id, area, |s| for (k, v) in d["items"].as_object().into_iter().flatten() {
                let old = s.insert(k.clone(), v.clone());
                if old.as_ref() != Some(v) {
                    let mut c = serde_json::json!({ "newValue": v });
                    if let Some(old) = old {
                        c["oldValue"] = old;
                    }
                    changes.insert(k.clone(), c);
                }
            });
            store_changed(id, area, Value::Object(changes));
            done
        }
        "remove" => {
            let changes = with_store(id, area, |s| {
                let keys: Vec<String> = match d["keys"].as_array() {
                    None => s.keys().cloned().collect(),
                    Some(k) => k.iter().filter_map(|k| k.as_str().map(str::to_owned)).collect(),
                };
                keys.into_iter().filter_map(|k| s.remove(&k).map(|old| (k, serde_json::json!({ "oldValue": old })))).collect()
            });
            store_changed(id, area, Value::Object(changes));
            done
        }
        "send" => {
            let to = ears(a, d);
            if to.is_empty() {
                return Err(NOBODY.into());
            }
            let n = next();
            RUN.with_borrow_mut(|s| s.asked.insert(n, Asked { reply: webkit_script_message_reply_ref(a.reply), left: to.len(), heard: false }));
            let data = serde_json::json!({ "n": n, "m": d["m"], "sender": sender(a) });
            for end in to {
                tell(id, end, "message", &data);
            }
            Ok(None)
        }
        "answer" => {
            let n = d["n"].as_u64().unwrap_or(0);
            let ended = RUN.with_borrow_mut(|s| {
                let q = s.asked.get_mut(&n)?;
                q.left = q.left.saturating_sub(1);
                q.heard |= d["empty"] != true;
                let real = d["empty"] != true && d["none"] != true;
                (real || q.left == 0).then(|| s.asked.remove(&n)).flatten()
            });
            if let Some(q) = ended {
                answer(q.reply, if q.heard { serde_json::json!({ "value": d["value"] }) } else { serde_json::json!({ "error": NOBODY }) });
                webkit_script_message_reply_unref(q.reply);
            }
            done
        }
        "connect" => {
            let (to, n) = (ears(a, d), d["n"].as_str().unwrap_or("").to_owned());
            if to.is_empty() || n.is_empty() {
                return Err(NOBODY.into());
            }
            let ends = std::iter::once(End { view: a.view, content: a.content }).chain(to.iter().copied()).collect();
            RUN.with_borrow_mut(|s| s.ports.insert(n.clone(), (id.clone(), ends)));
            let data = serde_json::json!({ "n": n, "name": d["name"], "sender": sender(a) });
            for end in to {
                tell(id, end, "connect", &data);
            }
            done
        }
        "port" => {
            let n = d["n"].as_str().unwrap_or("");
            let ends = RUN.with_borrow(|s| s.ports.get(n).filter(|p| p.0 == *id).map_or(vec![], |p| p.1.clone()));
            // What opened the port speaks to all others. They answer only to it.
            let first = ends.first().is_some_and(|e| e.view == a.view);
            for end in ends.iter().enumerate().filter(|(i, _)| (*i == 0) != first).map(|e| *e.1) {
                tell(id, end, "port", d);
            }
            done
        }
        "closed" => {
            let n = d["n"].as_str().unwrap_or("");
            if RUN.with_borrow(|s| s.ports.get(n).is_some_and(|p| p.0 == *id)) {
                close_port(id, n, a.view);
            }
            done
        }
        // The rest is for the extension's own pages.
        _ if a.content => Err("This call is not available to scripts in pages.".into()),
        "ready" => {
            ready(a.view, id, &a.m);
            done
        }
        "size" => {
            let (w, h) = (d["w"].as_i64().unwrap_or(0).clamp(25, 780), d["h"].as_i64().unwrap_or(0).clamp(25, 600));
            gtk_widget_set_size_request(a.view, w as i32, h as i32);
            extra::redraw();
            done
        }
        "shut" => {
            let own = RUN.with_borrow(|s| s.pages.iter().find(|p| p.view == a.view).map(|p| (p.kind, p.around)));
            match own {
                Some((Kind::Popup, _)) => {
                    g_idle_add(shut_popup, NIL);
                }
                Some((Kind::Window, win)) => {
                    g_idle_add(destroy_later, win);
                }
                _ => {}
            }
            done
        }
        "restart" => {
            g_idle_add(restart, Box::into_raw(Box::new(id.clone())).cast());
            done
        }
        "options" => {
            let page = options(&a.m).ok_or("This extension has no settings page.")?;
            visit(&format!("chrome-extension://{id}/{page}"));
            done
        }
        "contexts" => {
            let list: Vec<_> = RUN.with_borrow(|s| s.pages.iter().filter(|p| p.id == *id).map(|p| {
                serde_json::json!({ "contextType": match p.kind { Kind::Background => "BACKGROUND", Kind::Popup => "POPUP", Kind::Window => "TAB" }, "tabId": -1, "windowId": -1 })
            }).collect());
            Ok(Some(list.into()))
        }
        "tabs" => Ok(Some(query(id, &a.m, d).into())),
        "tab" => tab_view(&d["id"]).map(|v| Some(tab(id, &a.m, v))).ok_or_else(|| no_tab(&d["id"])),
        "open" => {
            let url = d["url"].as_str().unwrap_or("");
            if url.is_empty() {
                command(New);
            } else if allowed(url) || url.starts_with(&format!("chrome-extension://{id}/")) {
                visit(url);
            } else {
                return Err("This address cannot be opened.".into());
            }
            Ok(Some(serde_json::json!({ "id": -1, "index": views().len(), "windowId": 1, "active": true, "pendingUrl": url })))
        }
        "update" | "close" | "reload" | "history" => {
            let ids: Vec<Value> = d["ids"].as_array().cloned().unwrap_or_else(|| vec![d["id"].clone()]);
            for n in &ids {
                let view = tab_view(n).ok_or_else(|| no_tab(n))?;
                let at = views().iter().position(|v| *v == view);
                match (op, at) {
                    ("close", Some(i)) => command(CloseAt(i)),
                    ("reload", _) => webkit_web_view_reload(view),
                    ("history", _) if d["by"] == 1 => webkit_web_view_go_forward(view),
                    ("history", _) => webkit_web_view_go_back(view),
                    ("update", _) => {
                        if let Some(url) = d["url"].as_str() {
                            if !allowed(url) {
                                return Err("This address cannot be opened.".into());
                            }
                            webkit_web_view_load_uri(view, c(url).as_ptr());
                        }
                        if let Some(on) = d["muted"].as_bool() {
                            webkit_web_view_set_is_muted(view, on as i32);
                        }
                        if let (true, Some(i)) = (d["active"] == true, at) {
                            command(Select(i));
                        }
                        return Ok(Some(tab(id, &a.m, view)));
                    }
                    _ => {}
                }
            }
            done
        }
        "run" | "style" | "unstyle" => {
            let view = tab_view(&d["tab"]).ok_or_else(|| no_tab(&d["tab"]))?;
            let url = string(webkit_web_view_get_uri(view));
            if !may(id, &a.m, view, &url) || !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(format!("Cannot access contents of url \"{url}\". Extension manifest must request permission to access this host."));
            }
            let dir = folder().join(id);
            let mut text = String::new();
            for f in words(d, &["files"]) {
                let f = file(&dir, f).ok_or_else(|| format!("Could not load file: '{f}'."))?;
                text += &fs::read_to_string(f).map_err(|e| e.to_string())?;
                text += "\n;\n";
            }
            let own = world(id);
            let own = if d["world"] == "MAIN" { None } else { Some(c(&own)) };
            let own = own.as_ref().map_or(std::ptr::null(), |w| w.as_ptr());
            let body = if op == "run" {
                match d["code"].as_str() {
                    Some(code) => code.to_owned(),
                    None => {
                        // Files run as they are, so that they can leave names behind for the next one.
                        text += d["source"].as_str().unwrap_or("");
                        let reply = webkit_script_message_reply_ref(a.reply);
                        webkit_web_view_evaluate_javascript(view, c(&text).as_ptr(), -1, own, std::ptr::null(), NIL, ran_file as P, reply);
                        return Ok(None);
                    }
                }
            } else {
                let css = Value::from(format!("{text}{}", d["css"].as_str().unwrap_or("")).replace("\n;\n", "\n").replace("__MSG_@@extension_id__", id));
                let list = format!("const all = globalThis.__vzStyles ??= new Map(), css = {css};");
                if op == "style" {
                    format!("{list} if (!all.has(css)) {{ const s = new CSSStyleSheet(); s.replaceSync(css); all.set(css, s); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; }}")
                } else {
                    format!("{list} const s = all.get(css); all.delete(css); document.adoptedStyleSheets = [...document.adoptedStyleSheets].filter((x) => x !== s);")
                }
            };
            let body = format!("const r = await (async () => {{ {body} }})(); return JSON.stringify(r) ?? 'null';");
            let reply = webkit_script_message_reply_ref(a.reply);
            webkit_web_view_call_async_javascript_function(view, c(&body).as_ptr(), -1, NIL, own, std::ptr::null(), NIL, ran, reply);
            Ok(None)
        }
        "register" | "unregister" => {
            {
                let mut all = REGISTERED.lock().unwrap();
                let mine = all.get_or_insert_default().entry(id.clone()).or_default();
                let gone: Option<Vec<&str>> = if op == "register" {
                    Some(d["list"].as_array().into_iter().flatten().filter_map(|s| s["id"].as_str()).collect())
                } else {
                    d["ids"].as_array().map(|i| i.iter().filter_map(Value::as_str).collect())
                };
                mine.retain(|s| gone.as_ref().is_some_and(|g| !g.contains(&s["id"].as_str().unwrap_or(""))));
                for s in d["list"].as_array().into_iter().flatten() {
                    // Only for sites that it may change.
                    let fine = words(s, &["matches"]).iter().all(|p| sites(&a.m).iter().any(|own| covers(own, p)));
                    if !fine {
                        return Err("The extension has no access to this site.".into());
                    }
                    mine.push(s.clone());
                }
            }
            shield::refresh();
            done
        }
        "registered" => {
            let all = REGISTERED.lock().unwrap();
            Ok(Some(all.as_ref().and_then(|a| a.get(id)).cloned().unwrap_or_default().into()))
        }
        "setpopup" => {
            RUN.with_borrow_mut(|s| s.popups.insert(id.clone(), d["page"].as_str().unwrap_or("").replace(&format!("chrome-extension://{id}/"), "")));
            done
        }
        "getpopup" => Ok(Some(format!("chrome-extension://{id}/{}", popup_of(id, &a.m)).into())),
        "showpopup" => Err("Not available on Linux.".into()),
        "allowed" => {
            let has = words(&a.m, &["permissions"]);
            let fine = words(d, &["permissions"]).iter().all(|p| has.contains(p)) && words(d, &["origins"]).iter().all(|p| sites(&a.m).iter().any(|own| covers(own, p)));
            Ok(Some(fine.into()))
        }
        "alarm" => {
            let back = RUN.with_borrow(|s| s.pages.iter().find(|p| p.id == *id && p.kind == Kind::Background).map(|p| p.view));
            if let Some(view) = back {
                tell(id, End { view, content: false }, "alarm", d);
            }
            done
        }
        "notify" => {
            let text = [d["title"].as_str().unwrap_or(""), d["text"].as_str().unwrap_or("")].join("  ·  ");
            toast(&text.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
            done
        }
        "download" => {
            let url = d["url"].as_str().filter(|u| allowed(u)).ok_or("This address cannot be downloaded.")?;
            g_object_unref(webkit_web_view_download_uri(a.view, c(url).as_ptr()));
            Ok(Some(1.into()))
        }
        _ => Err(format!("{op} is not available on Linux.")),
    }
}
fn no_tab(n: &Value) -> String {
    format!("No tab with id: {n}.")
}
// Whether all addresses of the second pattern also fit the first.
fn covers(own: &str, other: &str) -> bool {
    if own == "<all_urls>" || own == other {
        return true;
    }
    let parts = |p: &str| p.split_once("://").map(|(s, r)| (s.to_owned(), r.split('/').next().unwrap_or("").to_owned()));
    let (Some((s, h)), Some((os, oh))) = (parts(own), parts(if other == "<all_urls>" { "*://*/*" } else { other })) else { return false };
    let host = h == "*" || h == oh || h.strip_prefix("*.").is_some_and(|end| oh == end || oh.strip_suffix(end).is_some_and(|o| o.ends_with('.')));
    (s == "*" || s == os) && host
}
unsafe extern "C" fn shut_popup(_: P) -> i32 {
    close_popup();
    0
}
unsafe extern "C" fn restart(id: P) -> i32 {
    changed(&Box::from_raw(id.cast::<String>()));
    0
}
unsafe extern "C" fn ran(view: P, result: P, reply: P) {
    let mut error = NIL;
    let value = webkit_web_view_call_async_javascript_function_finish(view, result, (&mut error as *mut P).cast());
    if value.is_null() {
        if !error.is_null() {
            g_error_free(error);
        }
        answer(reply, serde_json::json!({ "error": "The script could not run on this page." }));
    } else {
        let v: Value = words_of(value).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        answer(reply, serde_json::json!({ "value": [{ "frameId": 0, "documentId": "0", "result": v }] }));
        g_object_unref(value);
    }
    webkit_script_message_reply_unref(reply);
}
unsafe extern "C" fn ran_file(view: P, result: P, reply: P) {
    let mut error = NIL;
    let value = webkit_web_view_evaluate_javascript_finish(view, result, (&mut error as *mut P).cast());
    if value.is_null() {
        if !error.is_null() {
            g_error_free(error);
        }
        answer(reply, serde_json::json!({ "error": "The script stopped with an error." }));
    } else {
        let p = jsc_value_to_json(value, 0);
        let v: Value = if p.is_null() { Value::Null } else { serde_json::from_str(&string(p)).unwrap_or(Value::Null) };
        g_free(p.cast());
        answer(reply, serde_json::json!({ "value": [{ "frameId": 0, "documentId": "0", "result": v }] }));
        g_object_unref(value);
    }
    webkit_script_message_reply_unref(reply);
}
pub fn options(m: &Value) -> Option<String> {
    let page = m["options_ui"]["page"].as_str().or(m["options_page"].as_str())?;
    Some(page.trim_start_matches('/').to_owned()).filter(|p| !p.is_empty())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patterns_fit_addresses() {
        for (p, url, yes) in [
            ("<all_urls>", "https://a.com/", true),
            ("<all_urls>", "chrome-extension://a/", false),
            ("*://*/*", "http://a.com", true),
            ("https://*/*", "http://a.com/", false),
            ("https://*.a.com/*", "https://b.a.com/x", true),
            ("https://*.a.com/*", "https://a.com/x", true),
            ("https://*.a.com/*", "https://bada.com/x", false),
            ("https://a.com/one/*", "https://a.com/two/", false),
            ("https://a.com/*/x*y", "https://a.com/1/xaay?b", false),
            ("https://a.com/*/x*y", "https://a.com/1/xaay", true),
            ("https://a.com/*", "https://a.com.evil.example/", false),
        ] {
            assert_eq!(fits(p, url), yes, "{p} {url}");
        }
        assert!(covers("*://*/*", "https://a.com/*") && covers("https://*.a.com/*", "https://b.a.com/x"));
        assert!(!covers("https://a.com/*", "<all_urls>") && !covers("https://a.com/*", "https://b.com/*"));
    }
    #[test]
    fn files_stay_in_their_folder() {
        let dir = std::env::temp_dir().join(format!("vz-files-{}", std::process::id()));
        fs::create_dir_all(dir.join("in")).unwrap();
        fs::write(dir.join("in/a b.js"), "1").unwrap();
        fs::write(dir.join("out.js"), "2").unwrap();
        std::os::unix::fs::symlink(dir.join("out.js"), dir.join("in/link.js")).unwrap();
        let base = dir.join("in");
        assert!(file(&base, &decoded("/a%20b.js")).is_some());
        for bad in ["../out.js", "link.js", "/etc/passwd", "", "none.js"] {
            assert!(file(&base, bad).is_none(), "{bad}");
        }
        assert_eq!(decoded("%2e%2e/%zz%"), "../%zz%");
        fs::remove_dir_all(dir).unwrap();
    }
}
