// Reading mode, and what ViewZero knows about the page in front: its language and whether it
// holds an article. The scripts run in a world of their own inside the page.
use super::*;
use serde_json::{json, Value};
use std::collections::HashMap;
pub const TIMER: usize = 71;
pub const READ: u32 = 209;
pub const TRANSLATE: u32 = 210;
const WORLD: &str = "ViewZero page";
#[derive(Default)]
pub struct Page {
    // The address these facts are about.
    url: String,
    pub lang: String,
    read: bool,
    pub open: bool,
    // The document that holds the script.
    context: i64,
    document: String,
}
thread_local! {
    static PAGES: RefCell<HashMap<u64, Page>> = RefCell::default();
}
// The page scripts, the article finder, the glue of the engine and the script around it.
pub fn script(n: usize) -> &'static str {
    static ALL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| {
        let text = lists::unpack(include_bytes!(concat!(env!("OUT_DIR"), "/scripts.lzms"))).unwrap_or_default();
        String::from_utf8_lossy(&text).split('\0').map(String::from).collect()
    });
    all.get(n).map_or("", |s| s)
}
fn front() -> Option<(u64, ICoreWebView2, String)> {
    let web = actions::page()?;
    SCREEN.with_borrow(|s| (!s.home && s.err.is_none() && allowed(&s.url)).then(|| (s.page, web, s.url.clone())))
}
// Runs code in the page of a tab. `done` gets nothing when the page is gone.
pub fn ask(id: u64, web: &ICoreWebView2, code: String, done: impl FnOnce(Value) + 'static) {
    let page = web.clone();
    login::call(web, "Page.getFrameTree", json!({}), move |v| {
        let frame = &v["frameTree"]["frame"];
        let document = frame["loaderId"].as_str().unwrap_or_default().to_owned();
        let Some(frame) = frame["id"].as_str() else { return done(Value::Null) };
        let next = page.clone();
        login::call(&page, "Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": WORLD }), move |v| {
            let Some(context) = v["executionContextId"].as_i64() else { return done(Value::Null) };
            let known = PAGES.with_borrow_mut(|p| {
                let p = p.entry(id).or_default();
                let same = p.context == context && p.document == document;
                (p.context, p.document) = (context, document);
                same
            });
            if known {
                return run(&next, context, &code, done);
            }
            let web = next.clone();
            run(&next, context, script(0), move |_| run(&web, context, &code, done));
        });
    });
}
fn run(web: &ICoreWebView2, context: i64, code: &str, done: impl FnOnce(Value) + 'static) {
    let p = json!({ "expression": code, "contextId": context, "awaitPromise": true, "returnByValue": true });
    login::call(web, "Runtime.evaluate", p, move |mut v| done(v["result"]["value"].take()));
}
// A page has settled, or another one came to the front. The look waits, so that it never
// takes time from a page that is still loading.
pub fn soon() {
    unsafe { SetTimer(hwnd(), TIMER, 700, None) };
}
pub fn look() {
    unsafe { KillTimer(hwnd(), TIMER) };
    let Some((id, web, url)) = front() else { return };
    ask(id, &web, "vzPage.look()".into(), move |v| {
        let Some(lang) = v["lang"].as_str() else { return };
        let lang = translate::norm(lang);
        PAGES.with_borrow_mut(|p| {
            let p = p.entry(id).or_default();
            (p.url, p.lang) = (url.clone(), lang.clone());
            (p.read, p.open) = (v["read"] == true, v["open"] == true);
        });
        translate::seen(id, &url, &lang, v["on"] == true);
        layout();
    });
}
pub fn closed(open: &[u64]) {
    PAGES.with_borrow_mut(|p| p.retain(|id, _| open.contains(id)));
}
fn about<T>(what: impl FnOnce(&Page) -> T) -> Option<T> {
    let (id, _, url) = front()?;
    PAGES.with_borrow(|p| p.get(&id).filter(|p| p.url == url).map(what))
}
pub fn language() -> String {
    about(|p| p.lang.clone()).unwrap_or_default()
}
// Whether the button for reading mode shows, and whether the reading view is open.
pub fn button() -> Option<bool> {
    about(|p| (p.read || p.open).then_some(p.open)).flatten()
}
pub fn toggle() {
    let Some((id, web, url)) = front() else { return };
    let page = web.clone();
    // The article finder is only loaded when it is used.
    ask(id, &web, "vzPage.ready()".into(), move |ready| {
        let number = |name, n: i64| store::number(name).unwrap_or(n);
        let (size, theme) = (number("read_size", 20).clamp(14, 32), number("read_theme", 0).clamp(0, 2));
        let read = format!("vzPage.read({size},{theme})");
        let code = if ready == true { read } else { format!("{}\n;{read}", script(1)) };
        let next = page.clone();
        ask(id, &page, code, move |v| {
            let Some(open) = v.as_bool() else { return };
            let was = PAGES.with_borrow_mut(|p| {
                let p = p.entry(id).or_default();
                p.url = url;
                std::mem::replace(&mut p.open, open)
            });
            if open {
                listen(id, next);
                if let Some(c) = actions::active() {
                    let _ = unsafe { c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
                }
            } else if !was {
                site::tell("There is no article on this page to read");
            }
            layout();
        });
    });
}
fn listen(id: u64, web: ICoreWebView2) {
    let next = web.clone();
    ask(id, &web, "vzPage.heard()".into(), move |v| {
        let open = v["open"] == true;
        if let (Some(size), Some(theme)) = (v["size"].as_i64(), v["theme"].as_i64()) {
            store::put("read_size", size);
            store::put("read_theme", theme);
        }
        if open {
            return listen(id, next);
        }
        PAGES.with_borrow_mut(|p| {
            if let Some(p) = p.get_mut(&id) {
                p.open = false;
            }
        });
        layout();
    });
}
