// The page side of the password manager. The script lives in a world of its own inside the
// page. What it reports is only used to show a button or to ask, never to fill by itself.
use super::*;
use std::collections::HashMap;
use zeroize::Zeroize;
pub const OFFER: u32 = WM_APP + 21;
pub const FORM: u32 = WM_APP + 22;
const WORLD: &str = "ViewZero";
#[derive(Clone)]
pub struct Typed {
    pub site: String,
    pub user: String,
    pub pass: String,
    at: Instant,
}
impl Drop for Typed {
    fn drop(&mut self) {
        self.pass.zeroize();
    }
}
#[derive(Default)]
struct Page {
    // The document that is open now. A fill meant for another one fails.
    context: i64,
    // The numbers above start again in a new engine process, so the document is kept too.
    document: String,
    site: String,
    form: u8,
    // It is there to sign in, and not to register or to change a password.
    enter: bool,
    // From the first step of a sign-in with two steps.
    user: Option<(String, String, Instant)>,
    typed: Option<Typed>,
}
thread_local! {
    static PAGES: RefCell<HashMap<u64, Page>> = RefCell::default();
    static WAITING: RefCell<Option<Typed>> = const { RefCell::new(None) };
}
// Passwords belong only to encrypted pages, and to pages from this PC for developers.
pub fn safe(site: &str) -> bool {
    crate::rules::origin(site).is_some()
}
// Unlike ExecuteScript, this does not count as a click of the person. After a click a page may
// open a new tab.
pub fn evaluate(web: &ICoreWebView2, script: &str, done: impl FnOnce(serde_json::Value) + 'static) {
    let p = serde_json::json!({ "expression": script, "returnByValue": true });
    call(web, "Runtime.evaluate", p, move |mut v| done(v["result"]["value"].take()));
}
pub fn call(web: &ICoreWebView2, method: &str, p: serde_json::Value, done: impl FnOnce(serde_json::Value) + 'static) {
    unsafe {
        let _ = web.CallDevToolsProtocolMethod(
            PCWSTR(wide(method).as_ptr()),
            PCWSTR(wide(&p.to_string()).as_ptr()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |ok, mut text| {
                done(if ok.is_ok() {
                    serde_json::from_str(&text).unwrap_or_default()
                } else {
                    serde_json::Value::Null
                });
                text.zeroize();
                Ok(())
            })),
        );
    }
}
// The usual ways to talk to a page can be seen by the page, and some sites take a browser
// that uses them for a robot. This one only waits for an answer inside the separate world.
pub fn attach(web: &ICoreWebView2, id: u64) {
    if !panel::passwords::wanted() {
        return;
    }
    let page = web.clone();
    call(web, "Page.getFrameTree", serde_json::json!({}), move |v| {
        let frame = &v["frameTree"]["frame"];
        let document = frame["loaderId"].as_str().unwrap_or_default().to_owned();
        let Some(frame) = frame["id"].as_str() else { return };
        let p = serde_json::json!({ "frameId": frame, "worldName": WORLD });
        let next = page.clone();
        call(&page, "Page.createIsolatedWorld", p, move |v| {
            let Some(context) = v["executionContextId"].as_i64() else { return };
            // The same document answers with the same number.
            let known = PAGES.with_borrow_mut(|p| {
                let p = p.entry(id).or_default();
                let same = p.context == context && p.document == document;
                if !same {
                    // The new page says itself what it is. Until then nothing may be offered.
                    p.site.clear();
                    (p.form, p.enter) = (0, false);
                }
                (p.context, p.document) = (context, document);
                same
            });
            if !known {
                let p = serde_json::json!({ "expression": include_str!("login.js"), "contextId": context });
                let web = next.clone();
                call(&next, "Runtime.evaluate", p, move |_| listen(web, id, context));
            }
        });
    });
}
fn listen(web: ICoreWebView2, id: u64, context: i64) {
    let p = serde_json::json!({ "expression": "vzNext()", "contextId": context, "awaitPromise": true });
    let next = web.clone();
    call(&web, "Runtime.evaluate", p, move |v| {
        // Nothing comes back when the document is gone.
        let Some(text) = v["result"]["value"].as_str() else { return };
        let list: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
        for v in &list {
            heard(id, context, v);
        }
        listen(next, id, context);
    });
}
fn heard(id: u64, context: i64, v: &serde_json::Value) {
    let text = |k: &str| v[k].as_str().unwrap_or_default().chars().take(1000).collect::<String>();
    let site = text("o");
    let mut offer = false;
    PAGES.with_borrow_mut(|all| {
        let p = all.entry(id).or_default();
        let kind = v["k"].as_str().unwrap_or_default();
        if context != p.context {
            return;
        }
        if kind == "page" {
            (p.site, p.form, p.enter) = (site.clone(), 0, false);
            p.typed.take_if(|t| t.at.elapsed().as_secs() > 90);
            return;
        }
        match kind {
            "form" => {
                p.form = v["f"].as_u64().unwrap_or(0) as u8;
                p.enter = v["s"] == true;
            }
            "user" => p.user = Some((site.clone(), text("u"), Instant::now())),
            "try" if safe(&site) && !text("p").is_empty() => {
                let mut user = text("u");
                if user.is_empty() {
                    let known = p.user.as_ref().filter(|u| u.0 == site && u.2.elapsed().as_secs() < 600);
                    user = known.map_or(String::new(), |u| u.1.clone());
                }
                p.typed = Some(Typed { site: site.clone(), user, pass: text("p"), at: Instant::now() });
            }
            // The form went away, so the site most likely accepted it.
            "gone" => offer = p.typed.is_some(),
            "settled" => offer = v["f"].as_u64() != Some(2) && p.typed.is_some(),
            _ => {}
        }
        if offer {
            let typed = p.typed.take();
            WAITING.with_borrow_mut(|w| *w = typed);
        }
    });
    unsafe {
        if offer {
            PostMessageW(hwnd(), OFFER, id as usize, 0);
        } else if v["k"] == "form" {
            PostMessageW(hwnd(), FORM, 0, 0);
        }
    }
    if SCREEN.with_borrow(|s| s.page) == id {
        layout();
    }
}
pub fn closed(open: &[u64]) {
    PAGES.with_borrow_mut(|p| p.retain(|id, _| open.contains(id)));
}
pub fn waiting() -> Option<Typed> {
    WAITING.with_borrow(|w| w.clone())
}
pub fn done() {
    WAITING.take();
}
// The site in front and what kind of form it shows: 2 has a password, 1 only a name.
pub fn front() -> Option<(String, u8)> {
    let id = SCREEN.with_borrow(|s| s.page);
    PAGES.with_borrow(|p| p.get(&id).filter(|p| safe(&p.site)).map(|p| (p.site.clone(), p.form)))
}
// The page in front when it asks for a login: its site, its document and the kind of form.
pub fn entrance() -> Option<(String, String, u8)> {
    let id = SCREEN.with_borrow(|s| s.page);
    PAGES.with_borrow(|p| {
        p.get(&id).filter(|p| safe(&p.site) && p.form > 0 && p.enter).map(|p| (p.site.clone(), p.document.clone(), p.form))
    })
}
fn run(call: &str, args: serde_json::Value, site: &str) -> bool {
    let id = SCREEN.with_borrow(|s| s.page);
    let context = PAGES.with_borrow(|p| p.get(&id).filter(|p| p.site == site).map(|p| p.context));
    let (Some(context), Some(web)) = (context, actions::page()) else { return false };
    let mut list = args.to_string();
    let mut code = format!("{call}(...{list})");
    let p = serde_json::json!({ "expression": code, "contextId": context });
    self::call(&web, "Runtime.evaluate", p, |_| ());
    list.zeroize();
    code.zeroize();
    if let Some(c) = actions::active() {
        unsafe {
            let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
    true
}
pub fn fill(site: &str, user: &str, pass: &str) -> bool {
    run("vzFill", serde_json::json!([site, user, pass]), site)
}
pub fn fill_new(site: &str, pass: &str) -> bool {
    run("vzNew", serde_json::json!([site, pass]), site)
}
