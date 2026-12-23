use super::*;
use crate::shield::hostname;
use std::{
    collections::{BTreeMap, HashSet},
    rc::Rc,
    time::Instant,
};
thread_local! {static EXEMPT:RefCell<HashSet<String>>=RefCell::default();}
pub fn forget() {
    EXEMPT.take();
}
pub const LATER_TIMER: usize = 11;
struct Later {
    due: Instant,
    navigation: u64,
    shield: Rc<Shield>,
    web: ICoreWebView2,
}
thread_local! {static LATER:RefCell<Vec<Later>>=RefCell::default();}
pub unsafe fn later() {
    let now = Instant::now();
    let due = LATER.with_borrow_mut(|list| {
        list.retain(|l| l.navigation == l.shield.navigation.get());
        list.extract_if(.., |l| l.due <= now).collect::<Vec<_>>()
    });
    for l in due {
        if l.shield.shown() && l.shield.enabled() {
            l.shield.hide(&l.web, true);
        }
    }
    if LATER.with_borrow(Vec::is_empty) {
        KillTimer(hwnd(), LATER_TIMER);
    }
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
    // Class names, IDs and hiding rules this page has been through already.
    seen: RefCell<HashSet<String>>,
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
    opener: RefCell<Option<(String, Instant)>>,
}
impl Shield {
    pub fn opened_by(&self, page: &str) {
        *self.opener.borrow_mut() = Some((page.into(), Instant::now()));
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
        if let Some((page, at)) = opener {
            let paused = EXEMPT.with_borrow(|list| list.contains(&hostname(&page)));
            if at.elapsed().as_secs() < 10 && !paused && lists::popup(url, &page) {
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
                    if allowed(&url) && state.advert(id, &url, clicked.as_bool()) {
                        a.SetCancel(true)?;
                        return Ok(());
                    }
                    post(Event::Broken(id, None));
                    if site::blank(&url) || site::source_of(&url).is_some() {
                        return Ok(());
                    }
                    if !allowed(&url) || site::upgrade(&web, id, &url, &state.upgraded) {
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
                    state.seen.borrow_mut().clear();
                    state.details.borrow_mut().clear();
                    redraw();
                }
                Ok(())
            })),
            &mut token,
        )?;
        let state = self.clone();
        w.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |_, args| {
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
                            top: px(46),
                            right: px(x + width),
                            bottom: px(81),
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
                    if state.enabled() && store::pref("cosmetic") {
                        state.hide(&web, false);
                        state.look_again(&web);
                    }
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
    // Many adverts arrive after the page itself, so look for them a few more times.
    unsafe fn look_again(self: &Rc<Self>, w: &ICoreWebView2) {
        let now = Instant::now();
        LATER.with_borrow_mut(|list| {
            list.retain(|l| !Rc::ptr_eq(&l.shield, self));
            for wait in [600, 2000, 5000, 12000] {
                list.push(Later {
                    due: now + std::time::Duration::from_millis(wait),
                    navigation: self.navigation.get(),
                    shield: self.clone(),
                    web: w.clone(),
                });
            }
        });
        SetTimer(hwnd(), LATER_TIMER, 300, None);
    }
    unsafe fn hide(self: &Rc<Self>, w: &ICoreWebView2, again: bool) {
        // No JS from updates. Pass bounded class/ID tokens to the matcher and
        // use insertRule for individual, JSON-encoded hide selectors.
        // A later look starts from the end of the page, where new content usually is.
        let js = r#"(()=>{const c=new Set,i=new Set,l=document.getElementsByTagName('*'),t=l.length;for(let n=0;n<t&&n<2400;n++){const e=l[LATE?t-1-n:n];if(c.size+i.size>=1500)break;if(e.id&&e.id.length<90)i.add(e.id);for(const a of e.classList){if(a.length<90)c.add(a);if(c.size>1500)break}}return [[...c],[...i]]})()"#
            .replace("LATE", if again { "1" } else { "0" });
        let state = self.clone();
        let seq = self.navigation.get();
        let web = w.clone();
        let _=w.ExecuteScript(PCWSTR(wide(&js).as_ptr()),&ExecuteScriptCompletedHandler::create(Box::new(move|ok,result|{
            if ok.is_err()||seq!=state.navigation.get()||!state.enabled()||result.len()>300000{return Ok(())}
            let (mut classes,mut ids):(Vec<String>,Vec<String>)=serde_json::from_str(&result).unwrap_or_default();
            let mut seen=state.seen.borrow_mut();
            if seen.len()>20000{return Ok(())}
            classes.retain(|c|seen.insert(format!("c{c}")));
            ids.retain(|i|seen.insert(format!("i{i}")));
            if again&&classes.is_empty()&&ids.is_empty(){return Ok(())}
            let mut selectors=lists::selectors(&state.origin.borrow(),&classes,&ids);
            selectors.retain(|s|seen.insert(format!("s{s}")));
            state.cosmetic.set(state.cosmetic.get()+selectors.len());
            if selectors.is_empty(){return Ok(())}
            let js=format!(r#"(()=>{{if(location.hostname.replace(/\.$/,'')!=={})return;const s=document.createElement("style");(document.head||document.documentElement).append(s);for(const rule of {})try{{s.sheet.insertRule(rule+"{{display:none!important}}")}}catch{{}}}})()"#,serde_json::to_string(&*state.host.borrow()).unwrap(),serde_json::to_string(&selectors).unwrap());
            web.ExecuteScript(PCWSTR(wide(&js).as_ptr()),None)
        })));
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
