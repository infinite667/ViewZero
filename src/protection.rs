use super::*;
use crate::shield::hostname;
use std::{
    collections::{BTreeMap, HashSet},
    rc::Rc,
};
thread_local! {static EXEMPT:RefCell<HashSet<String>>=RefCell::default();}
#[derive(Default)]
pub struct Shield {
    pub host: RefCell<String>,
    origin: RefCell<String>,
    pub count: Cell<u32>,
    pub loading: Cell<bool>,
    pub details: RefCell<BTreeMap<(String, &'static str), u32>>,
    pub cosmetic: Cell<usize>,
    navigation: Cell<u64>,
    // The HTTP address behind an automatic HTTPS attempt, until that attempt ends.
    pub upgraded: RefCell<Option<String>>,
    // The engine is about to show its own error page.
    pub failed: Cell<bool>,
    pub untrusted: Cell<bool>,
    pub tab: Cell<u64>,
}
impl Shield {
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
                    post(Event::Broken(id, None));
                    if site::blank(&url) || site::source_of(&url).is_some() {
                        return Ok(());
                    }
                    if !allowed(&url) || site::upgrade(&web, id, &url, &state.upgraded) {
                        a.SetCancel(true)?;
                        return Ok(());
                    }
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
                if !state.enabled() {
                    return Ok(());
                }
                let req = a.Request()?;
                let mut uri = PWSTR::null();
                req.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                a.ResourceContext(&mut context)?;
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
                let response = env.CreateWebResourceResponse(
                    None,
                    403,
                    windows::core::w!("Blocked by ViewZero"),
                    windows::core::w!("Cache-Control: no-store\r\nContent-Type: text/plain"),
                )?;
                a.SetResponse(&response)?;
                let n = state.count.get().saturating_add(1);
                state.count.set(n);
                let mut log = state.details.borrow_mut();
                let mut key = (hostname(&uri), ty);
                if log.len() >= 200 && !log.contains_key(&key) {
                    key = ("Other domains".into(), "other");
                }
                let value = log.entry(key).or_default();
                *value = value.saturating_add(1);
                if n <= 100
                    && SCREEN
                        .try_with(|s| {
                            s.try_borrow().is_ok_and(|s| {
                                s.shield.as_ref().is_some_and(|p| Rc::ptr_eq(p, &state))
                            })
                        })
                        .unwrap_or(false)
                {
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
                        state.hide(&web);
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
    unsafe fn hide(self: &Rc<Self>, w: &ICoreWebView2) {
        // No JS from updates. Pass bounded class/ID tokens to the matcher and
        // use insertRule for individual, JSON-encoded hide selectors.
        let js = r#"(()=>{const c=new Set,i=new Set;let n=0;for(const e of document.getElementsByTagName('*')){if(++n>2400||c.size+i.size>=1500)break;if(e.id&&e.id.length<90)i.add(e.id);for(const a of e.classList){if(a.length<90)c.add(a);if(c.size>1500)break}}return [[...c],[...i]]})()"#;
        let state = self.clone();
        let seq = self.navigation.get();
        let web = w.clone();
        let _=w.ExecuteScript(PCWSTR(wide(js).as_ptr()),&ExecuteScriptCompletedHandler::create(Box::new(move|ok,result|{
            if ok.is_err()||seq!=state.navigation.get()||!state.enabled()||result.len()>300000{return Ok(())}
            let (classes,ids):(Vec<String>,Vec<String>)=serde_json::from_str(&result).unwrap_or_default();
            let selectors=lists::selectors(&state.origin.borrow(),&classes,&ids);
            state.cosmetic.set(selectors.len());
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
