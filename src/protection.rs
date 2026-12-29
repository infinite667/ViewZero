use super::*;
use crate::shield::hostname;
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet},
    rc::{Rc, Weak},
    time::Instant,
};
thread_local! {
    static EXEMPT: RefCell<HashSet<String>> = RefCell::default();
    // New for each start of ViewZero, and for each private window.
    static SECRET: String = cipher::random::<16>().iter().map(|b| format!("{b:02x}")).collect();
    // The open tabs.
    static ALL: RefCell<Vec<(Weak<Shield>, ICoreWebView2)>> = RefCell::default();
}
pub fn forget() {
    EXEMPT.take();
}
// A switch was used. Every tab gets the new script now, so that the next page has it from the start.
pub unsafe fn renew() {
    let list = ALL.with_borrow_mut(|l| {
        l.retain(|t| t.0.strong_count() > 0);
        l.iter().filter_map(|(s, w)| Some((s.upgrade()?, w.clone()))).collect::<Vec<_>>()
    });
    for (shield, web) in list {
        let _ = shield.renew(&web);
    }
}
// What every page gets before its own code runs.
fn early() -> String {
    let list = EXEMPT.with_borrow(serde_json::to_string).unwrap_or_else(|_| "[]".into());
    include_str!("start.js")
        .replace("SECRET", &SECRET.with(Clone::clone))
        .replace("FINGERS", if store::pref("fingers") { "true" } else { "false" })
        .replace("EXEMPT", &list)
}
#[derive(Default)]
pub struct Shield {
    pub host: RefCell<String>,
    origin: RefCell<String>,
    pub count: Cell<u32>,
    pub loading: Cell<bool>,
    pub details: RefCell<BTreeMap<(String, &'static str), u32>>,
    pub cosmetic: Cell<usize>,
    no_images: Cell<bool>,
    // The person silenced this tab.
    pub muted: Cell<bool>,
    // The document whose boxes are being watched.
    watched: RefCell<(i64, String)>,
    // The script for the start of every page, and the name the engine gave it.
    early: RefCell<String>,
    early_id: RefCell<String>,
    navigation: Cell<u64>,
    // The HTTP address behind an automatic HTTPS attempt, until that attempt ends.
    pub upgraded: RefCell<Option<String>>,
    // The engine is about to show its own error page.
    pub failed: Cell<bool>,
    pub untrusted: Cell<bool>,
    pub tab: Cell<u64>,
    // When this page last opened a tab.
    pub opened: Cell<Option<Instant>>,
    // The link behind a click that an advert took away. It is always followed.
    pub wanted: RefCell<String>,
    // When the person last came to this page.
    pub shown_at: Cell<Option<Instant>>,
    // The page that opened this tab, while the tab may still turn out to be an advert.
    opener: RefCell<Option<(String, Option<String>, Instant)>>,
    // The world inside the page that reports clicks, or 0, and the last click: when, and if it was on anything.
    clicks: Cell<i64>,
    clicked: Cell<Option<(Instant, bool)>>,
    // The frames of the page, each with its number.
    inner: RefCell<Vec<(u32, ICoreWebView2Frame)>>,
}
impl Shield {
    // `embed` is set for an empty tab from a doubtful click. Its first address decides what it is.
    pub fn opened_by(&self, page: &str, embed: Option<String>) {
        *self.opener.borrow_mut() = Some((page.into(), embed, Instant::now()));
    }
    pub unsafe fn frames(self: &Rc<Self>, web: &ICoreWebView2) -> WinResult<()> {
        let state = Rc::downgrade(self);
        let mut token = 0;
        web.cast::<ICoreWebView2_4>()?.add_FrameCreated(
            &FrameCreatedEventHandler::create(Box::new(move |_, a| state.upgrade().map_or(Ok(()), |s| s.frame(a)))),
            &mut token,
        )
    }
    unsafe fn frame(self: Rc<Self>, args: Option<ICoreWebView2FrameCreatedEventArgs>) -> WinResult<()> {
        let Some(args) = args else { return Ok(()) };
        let frame = args.Frame()?;
        let (mut id, mut token) = (0, 0);
        frame.cast::<ICoreWebView2Frame5>()?.FrameId(&mut id)?;
        self.inner.borrow_mut().push((id, frame.clone()));
        let state = Rc::downgrade(&self);
        frame.add_Destroyed(
            &FrameDestroyedEventHandler::create(Box::new(move |_, _| {
                if let Some(s) = state.upgrade() {
                    // The frame is let go only after the list is free again.
                    let at = s.inner.borrow().iter().position(|f| f.0 == id);
                    let _gone = at.map(|i| s.inner.borrow_mut().swap_remove(i));
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Frames inside this one. An older web engine does not report them.
        if let Ok(more) = frame.cast::<ICoreWebView2Frame7>() {
            let state = Rc::downgrade(&self);
            more.add_FrameCreated(
                &FrameChildFrameCreatedEventHandler::create(Box::new(move |_, a| state.upgrade().map_or(Ok(()), |s| s.frame(a)))),
                &mut token,
            )?;
        }
        Ok(())
    }
    // No click of the person on this page explains a new tab. False when that is unknown.
    pub fn borrowed(&self) -> bool {
        let mine = self.clicked.get().is_some_and(|(at, useful)| useful && at.elapsed().as_secs() < 6);
        self.clicks.get() != 0 && !mine
    }
    fn follow_clicks(self: Rc<Self>, w: ICoreWebView2, context: i64) {
        let p = json!({ "expression": "vzClicks()", "contextId": context, "awaitPromise": true, "returnByValue": true });
        let web = w.clone();
        login::call(&w, "Runtime.evaluate", p, move |v| {
            if self.clicks.get() != context {
                return;
            }
            let Some(useful) = v["result"]["value"].as_bool() else {
                // The document is gone.
                self.clicks.set(0);
                return;
            };
            self.clicked.set(Some((Instant::now(), useful)));
            self.follow_clicks(web, context);
        });
    }
    pub fn inside(&self, id: u32) -> bool {
        self.inner.borrow().iter().any(|f| f.0 == id)
    }
    // Runs a short script in one frame. The answer is empty when the frame is gone.
    pub unsafe fn ask(self: Rc<Self>, id: u32, script: &str, done: impl FnOnce(String) + 'static) {
        let frame = self.inner.borrow().iter().find(|f| f.0 == id).map(|f| f.1.clone());
        let Some(frame) = frame.and_then(|f| f.cast::<ICoreWebView2Frame2>().ok()) else {
            return done(String::new());
        };
        let done = Rc::new(Cell::new(Some(done)));
        let last = done.clone();
        let sent = frame.ExecuteScript(
            PCWSTR(wide(script).as_ptr()),
            &ExecuteScriptCompletedHandler::create(Box::new(move |_, text| {
                if let Some(done) = done.take() {
                    done(serde_json::from_str(&text).unwrap_or_default());
                }
                Ok(())
            })),
        );
        if sent.is_err() {
            if let Some(done) = last.take() {
                done(String::new());
            }
        }
    }
    fn shown(self: &Rc<Self>) -> bool {
        SCREEN
            .try_with(|s| {
                s.try_borrow()
                    .is_ok_and(|s| s.shield.as_ref().is_some_and(|p| Rc::ptr_eq(p, self)))
            })
            .unwrap_or(false)
    }
    // Returns true when an advert is behind this navigation.
    unsafe fn advert(self: &Rc<Self>, id: u64, url: &str, clicked: bool) -> bool {
        if !self.enabled() || *self.wanted.borrow() == url {
            return false;
        }
        let since = self.opened.get().map(|t| t.elapsed());
        let seen = self.shown_at.get().map(|t| t.elapsed());
        if crate::rules::tab_under(since, seen, clicked, &self.address(), url) {
            self.note(url, "popup");
            PostMessageW(hwnd(), site::BLOCKED, 1, 0);
            return true;
        }
        // Adverts often open on a harmless address first and move on from there.
        let opener = self.opener.borrow().clone();
        if let Some((page, embed, at)) = opener {
            let paused = EXEMPT.with_borrow(|list| list.contains(&hostname(&page)));
            if at.elapsed().as_secs() < 10 && !paused && (lists::popup(url, &page) || embed.is_some_and(|f| crate::rules::stranger(&page, &f, url))) {
                post(Event::CloseId(id));
                PostMessageW(hwnd(), site::BLOCKED, 0, 0);
                return true;
            }
        }
        false
    }
    pub fn note(&self, uri: &str, ty: &'static str) -> u32 {
        let n = self.count.get().saturating_add(1);
        self.count.set(n);
        let mut log = self.details.borrow_mut();
        let mut key = (hostname(uri), ty);
        if log.len() >= 200 && !log.contains_key(&key) {
            key = ("Other domains".into(), "other");
        }
        let value = log.entry(key).or_default();
        *value = value.saturating_add(1);
        n
    }
    pub fn address(&self) -> String {
        self.origin.borrow().clone()
    }
}
fn kind(c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match c {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xhr",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        _ => "other",
    }
}
impl Shield {
    pub fn enabled(&self) -> bool {
        EXEMPT.with_borrow(|list| !list.contains(&*self.host.borrow()))
    }
    pub fn toggle(&self) {
        let h = self.host.borrow().clone();
        if !h.is_empty() {
            EXEMPT.with_borrow_mut(|list| {
                if !list.remove(&h) {
                    list.insert(h);
                }
            });
        }
    }
    pub unsafe fn install(self: &Rc<Self>, w: &ICoreWebView2, id: u64) -> WinResult<()> {
        let mut token = 0;
        self.tab.set(id);
        ALL.with_borrow_mut(|l| {
            l.retain(|t| t.0.strong_count() > 0);
            l.push((Rc::downgrade(self), w.clone()));
        });
        self.renew(w)?;
        let state = self.clone();
        w.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                if let (Some(web), Some(a)) = (sender, args) {
                    let mut uri = PWSTR::null();
                    a.Uri(&mut uri)?;
                    let url = take_pwstr(uri);
                    let mut clicked = windows::core::BOOL::default();
                    a.IsUserInitiated(&mut clicked)?;
                    if torrent::magnet(&url) {
                        a.SetCancel(true)?;
                        // A page in the background never gets to ask.
                        if clicked.as_bool() && actions::page().as_ref() == Some(&web) {
                            torrent::offer(&url);
                        }
                        return Ok(());
                    }
                    if let Some(id) = url.strip_prefix("viewzero-add:") {
                        a.SetCancel(true)?;
                        // Only the store's own page, and only for the extension it shows.
                        let mut uri = PWSTR::null();
                        web.Source(&mut uri)?;
                        if clicked.as_bool()
                            && actions::page().as_ref() == Some(&web)
                            && extension::offered(&take_pwstr(uri)).as_deref() == Some(id)
                        {
                            utility(panel::ADD);
                        }
                        return Ok(());
                    }
                    if let Some(order) = url.strip_prefix("viewzero-save:") {
                        a.SetCancel(true)?;
                        let mut uri = PWSTR::null();
                        web.Source(&mut uri)?;
                        if clicked.as_bool() && actions::page().as_ref() == Some(&web) {
                            grabber::order(order, &take_pwstr(uri));
                        }
                        return Ok(());
                    }
                    // The page stays, and the web engine reports the link before it opens an app.
                    if outside::link(&url) {
                        return Ok(());
                    }
                    if allowed(&url) && state.advert(id, &url, clicked.as_bool()) {
                        a.SetCancel(true)?;
                        return Ok(());
                    }
                    post(Event::Broken(id, None));
                    if site::blank(&url) || site::source_of(&url).is_some() {
                        return Ok(());
                    }
                    if !opens(&url) || site::upgrade(&web, id, &url, &state.upgraded) {
                        a.SetCancel(true)?;
                        return Ok(());
                    }
                    let settings = web.Settings()?;
                    settings.SetIsScriptEnabled(!permit::blocked(&url, "javascript"))?;
                    state.no_images.set(permit::blocked(&url, "images"));
                    web.cast::<ICoreWebView2_8>()?.SetIsMuted(state.muted.get() || permit::blocked(&url, "sound"))?;
                    *state.host.borrow_mut() = hostname(&url);
                    *state.origin.borrow_mut() = url;
                    state.navigation.set(state.navigation.get().wrapping_add(1));
                    state.loading.set(true);
                    state.failed.set(false);
                    state.untrusted.set(false);
                    state.count.set(0);
                    state.cosmetic.set(0);
                    state.details.borrow_mut().clear();
                    redraw();
                }
                Ok(())
            })),
            &mut token,
        )?;
        let state = self.clone();
        w.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |sender, args| {
                if let Some(web) = sender {
                    state.watch(&web);
                }
                if let Some(a) = args {
                    let mut error = windows::core::BOOL::default();
                    a.IsErrorPage(&mut error)?;
                    if error.as_bool() {
                        // Cover it before it is drawn. The reason follows on completion.
                        state.failed.set(true);
                        let page = match state.upgraded.borrow().clone() {
                            Some(url) => (site::INSECURE, url),
                            None => (
                                site::explain(COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN),
                                state.address(),
                            ),
                        };
                        post(Event::Broken(id, Some(page)));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let v = w.cast::<ICoreWebView2_2>()?;
        let env = v.Environment()?;
        let state = self.clone();
        w.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = args else { return Ok(()) };
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                a.ResourceContext(&mut context)?;
                if state.no_images.get() && context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
                    let none = env.CreateWebResourceResponse(None, 204, windows::core::w!("Images are off"), windows::core::w!("Cache-Control: no-store"))?;
                    return a.SetResponse(&none);
                }
                if !state.enabled() {
                    return Ok(());
                }
                let req = a.Request()?;
                let mut uri = PWSTR::null();
                req.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                    && hostname(&uri) == *state.host.borrow()
                {
                    return Ok(());
                }
                let mut method = PWSTR::null();
                req.Method(&mut method)?;
                let ty = kind(context);
                if !lists::matches(&uri, &state.origin.borrow(), ty, &take_pwstr(method)) {
                    return Ok(());
                }
                // A page can take any answer, even a refusal, as a sign that the request went out.
                // The engine never follows this redirect, so the request fails like a lost connection.
                // A frame gets a plain answer instead, because a failure would draw an error page in it.
                let (code, headers) = if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    (
                        403,
                        windows::core::w!("Cache-Control: no-store\r\nContent-Type: text/plain"),
                    )
                } else {
                    (
                        307,
                        windows::core::w!("Cache-Control: no-store\r\nLocation: data:,"),
                    )
                };
                let response = env.CreateWebResourceResponse(
                    None,
                    code,
                    windows::core::w!("Blocked by ViewZero"),
                    headers,
                )?;
                a.SetResponse(&response)?;
                if state.note(&uri, ty) <= 100 && state.shown() {
                    // Only the badge needs repainting. Coalesce bursts in the Windows paint queue.
                    let (x, width) = address_box(dimensions().0);
                    InvalidateRect(
                        hwnd(),
                        &RECT {
                            left: px(x + width - 60),
                            top: px(line() + 6),
                            right: px(x + width),
                            bottom: px(line() + 41),
                        },
                        0,
                    );
                }
                Ok(())
            })),
            &mut token,
        )?;
        let state = self.clone();
        v.add_DOMContentLoaded(
            &DOMContentLoadedEventHandler::create(Box::new(move |sender, _| {
                if let Some(web) = sender {
                    state.watch(&web);
                }
                Ok(())
            })),
            &mut token,
        )?;
        let resource = w.cast::<ICoreWebView2_22>()?;
        for pattern in ["https://*", "http://*", "wss://*", "ws://*"] {
            resource.AddWebResourceRequestedFilterWithRequestSourceKinds(
                PCWSTR(wide(pattern).as_ptr()),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        }
        Ok(())
    }
    // Gives the engine the script for the next page, when it is not the one it has.
    unsafe fn renew(self: &Rc<Self>, w: &ICoreWebView2) -> WinResult<()> {
        let script = early();
        if *self.early.borrow() == script {
            return Ok(());
        }
        let old = self.early_id.take();
        if !old.is_empty() {
            w.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(wide(&old).as_ptr()))?;
        }
        *self.early.borrow_mut() = script.clone();
        let (state, web, mine) = (self.clone(), w.clone(), script.clone());
        w.AddScriptToExecuteOnDocumentCreated(
            PCWSTR(wide(&script).as_ptr()),
            &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                if *state.early.borrow() == mine {
                    *state.early_id.borrow_mut() = id;
                    return Ok(());
                }
                // A newer one was asked for in the meantime.
                web.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(wide(&id).as_ptr()))
            })),
        )
    }
    // Watches the clicks and boxes on a page from its start, and hides those of adverts as soon as they appear.
    fn watch(self: &Rc<Self>, w: &ICoreWebView2) {
        if !self.enabled() || !allowed(&self.address()) {
            return;
        }
        let (state, page, now) = (self.clone(), w.clone(), self.navigation.get());
        login::call(w, "Page.getFrameTree", json!({}), move |v| {
            let frame = &v["frameTree"]["frame"];
            let document = frame["loaderId"].as_str().unwrap_or_default().to_owned();
            let Some(frame) = frame["id"].as_str() else { return };
            let next = page.clone();
            login::call(&page, "Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": "ViewZero boxes" }), move |v| {
                let Some(context) = v["executionContextId"].as_i64() else { return };
                let this = (context, document);
                if now != state.navigation.get() || *state.watched.borrow() == this {
                    return;
                }
                *state.watched.borrow_mut() = this;
                let (clicks, tab) = (state.clone(), next.clone());
                login::call(&next, "Runtime.evaluate", json!({ "expression": include_str!("clicks.js"), "contextId": context }), move |_| {
                    clicks.clicks.set(context);
                    clicks.clicked.set(None);
                    clicks.follow_clicks(tab, context);
                });
                if !store::pref("cosmetic") {
                    return;
                }
                let web = next.clone();
                login::call(&next, "Runtime.evaluate", json!({ "expression": include_str!("boxes.js"), "contextId": context }), move |_| {
                    state.boxes(web, context, now, vec![]);
                });
            });
        });
    }
    // The page only gets rules that hide, never code from a list. It answers when it has new names.
    fn boxes(self: Rc<Self>, w: ICoreWebView2, context: i64, now: u64, rules: Vec<String>) {
        let code = format!("vzBoxes({})", serde_json::to_string(&rules).unwrap());
        let p = json!({ "expression": code, "contextId": context, "awaitPromise": true, "returnByValue": true });
        let web = w.clone();
        login::call(&w, "Runtime.evaluate", p, move |mut v| {
            // Nothing comes back when the document is gone.
            let Ok((classes, ids)) = serde_json::from_value::<(Vec<String>, Vec<String>)>(v["result"]["value"].take()) else { return };
            if now != self.navigation.get() || classes.len().max(ids.len()) > 3000 || !self.enabled() {
                return;
            }
            let rules = lists::selectors(&self.address(), &classes, &ids);
            self.cosmetic.set(self.cosmetic.get() + rules.len());
            self.boxes(web, context, now, rules);
        });
    }
    pub fn status(&self) -> String {
        if !self.enabled() {
            "Off".into()
        } else if self.count.get() > 99 {
            "99+".into()
        } else {
            self.count.get().to_string()
        }
    }
}
