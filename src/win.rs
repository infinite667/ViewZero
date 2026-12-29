use crate::browser::{Command::*, *};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{Interface, Result as WinResult, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND as Window, RECT as Bounds},
        System::Com::*,
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*, GdiPlus as gp},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

thread_local! {
    static HWND_MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static SEARCH: Cell<HWND> = const { Cell::new(null_mut()) };
    static EDIT: Cell<HWND> = const { Cell::new(null_mut()) };
    static SCREEN: RefCell<Screen> = RefCell::default();
    // Someone moves the window or one of its edges.
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
    // While the first picture of the window is made.
    static OPENING: Cell<bool> = const { Cell::new(false) };
    static STARTING: Cell<bool> = const {Cell::new(false)};
    static ENV: RefCell<Option<ICoreWebView2Environment>> = const { RefCell::new(None) };
    static PENDING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static POSTED: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static SCALE: Cell<i32> = const { Cell::new(96) };
}
// How many frames the web engine gets before the window grows.
const EARLY: usize = 3;
fn hwnd() -> HWND {
    HWND_MAIN.get()
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn px(x: i32) -> i32 {
    x * SCALE.get() / 96
}
fn post(e: Event) {
    POSTED.with_borrow_mut(|q| q.push(e));
    unsafe {
        PostMessageW(hwnd(), WM_APP, 0, 0);
    }
}

#[path = "actions.rs"]
mod actions;
#[path = "cipher.rs"]
pub mod cipher;
#[path = "profiles.rs"]
mod profiles;
#[path = "picker.rs"]
mod picker;
#[path = "login.rs"]
mod login;
#[path = "reader.rs"]
mod reader;
#[path = "translate.rs"]
mod translate;
#[path = "vault.rs"]
mod vault;
#[path = "import.rs"]
mod import;
#[path = "permit.rs"]
mod permit;
#[path = "notes.rs"]
mod notes;
#[path = "suggest.rs"]
mod suggest;
#[path = "clear.rs"]
mod clear;
#[path = "extension.rs"]
mod extension;
#[path = "lists.rs"]
mod lists;
#[path = "panel.rs"]
mod panel;
#[path = "find.rs"]
mod find;
#[path = "grabber.rs"]
pub mod grabber;
#[path = "question.rs"]
mod question;
#[path = "stray.rs"]
mod stray;
#[path = "protection.rs"]
mod protection;
#[path = "outside.rs"]
mod outside;
#[path = "record.rs"]
mod record;
#[path = "site.rs"]
mod site;
#[path = "store.rs"]
mod store;
#[path = "torrent.rs"]
mod torrent;
#[path = "update.rs"]
mod update;
pub use profiles::guest;
pub use site::{expect as popup, requested, Popup};
pub fn another_window(incognito: bool) -> bool {
    profiles::open(profiles::me(), &[if incognito { "--private" } else { "--new" }])
}
pub fn utility(key: u32) {
    unsafe {
        PostMessageW(hwnd(), WM_APP + 5, key as usize, 0);
    }
}
pub struct Engine {
    pub name: &'static str,
    // Where a search goes.
    pub page: &'static str,
    // Where suggestions come from. The words follow as "q=".
    pub host: &'static str,
    pub words: &'static str,
}
// The first one is used without a choice.
const ENGINES: [Engine; 3] = [
    Engine { name: "Google", page: "https://www.google.com/search", host: "www.google.com", words: "/complete/search?client=firefox&ie=utf-8&oe=utf-8&" },
    Engine { name: "DuckDuckGo", page: "https://duckduckgo.com/", host: "duckduckgo.com", words: "/ac/?type=list&" },
    Engine { name: "Brave", page: "https://search.brave.com/search", host: "search.brave.com", words: "/api/suggest?" },
];
fn chosen() -> usize {
    if store::pref("brave") {
        2
    } else {
        store::pref("duck") as usize
    }
}
pub fn engine() -> &'static Engine {
    &ENGINES[chosen()]
}
// Changes to the one after it, and from the last to the first.
pub fn next_engine() {
    let next = (chosen() + 1) % ENGINES.len();
    for (i, key) in [(1, "duck"), (2, "brave")] {
        if store::pref(key) != (i == next) {
            store::flip(key);
        }
    }
}
pub fn provider() -> &'static str {
    engine().page
}
use protection::Shield;
use std::{rc::Rc, time::Instant};
#[cfg(test)]
#[path = "webview_tests.rs"]
mod integration;
pub struct View {
    // True when a hidden page holds typed text, so it is never unloaded automatically.
    typed: Rc<Cell<bool>>,
    shield: Rc<Shield>,
    ctrl: ICoreWebView2Controller,
    web: ICoreWebView2,
    id: u64,
}
impl Drop for View {
    fn drop(&mut self) {
        actions::close(self.id, &self.ctrl);
    }
}
impl View {
    pub fn navigate(&self, s: &str) {
        // The person chose this address, so it cannot be an advert.
        self.shield.opened.set(None);
        unsafe {
            if self.web.Navigate(PCWSTR(wide(s).as_ptr())).is_err() {
                post(Event::Failed(self.id));
            }
        }
    }
    pub fn command(&self, c: Command) {
        unsafe {
            let _ = match c {
                Back => self.web.GoBack(),
                Forward => self.web.GoForward(),
                _ => self.web.Reload(),
            };
        }
    }
    pub fn visible(&self, show: bool) {
        if !show {
            self.shield.shown_at.set(None);
        } else if self.shield.shown_at.get().is_none() {
            self.shield.shown_at.set(Some(Instant::now()));
        }
        unsafe {
            if show {
                bounds(&self.ctrl);
            }
            let _ = self.ctrl.SetIsVisible(show);
            if show {
                if let Ok(w) = self.web.cast::<ICoreWebView2_3>() {
                    let _ = w.Resume();
                }
                return;
            }
            // Check for typed text first: a suspended page cannot answer.
            let (typed, ctrl, web) = (self.typed.clone(), self.ctrl.clone(), self.web.clone());
            typed.set(true);
            login::evaluate(&self.web, TYPED, move |result| {
                let _ = (|| -> WinResult<()> {
                    typed.set(result != false);
                    let mut shown = windows::core::BOOL::default();
                    ctrl.IsVisible(&mut shown)?;
                    if !shown.as_bool() && store::pref("sleep") && !audible(&web) {
                        web.cast::<ICoreWebView2_3>()?
                            .TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| {
                                Ok(())
                            })))?;
                    }
                    Ok(())
                })();
            });
        }
    }
    // A site can be silenced in its settings.
    pub fn sound(&self, muted: bool) {
        self.shield.muted.set(muted);
        let quiet = muted || permit::blocked(&self.shield.address(), "sound");
        unsafe {
            let _ = self.web.cast::<ICoreWebView2_8>().and_then(|w| w.SetIsMuted(quiet));
        }
    }
    pub fn show(&self, show: bool) {
        unsafe {
            if show {
                bounds(&self.ctrl);
            }
            let _ = self.ctrl.SetIsVisible(show);
        }
    }
    pub fn idle(&self) -> bool {
        !self.typed.get() && !audible(&self.web)
    }
    unsafe fn configure(&self) -> WinResult<()> {
        let w = &self.web;
        let mut actual = windows::core::BOOL::default();
        w.cast::<ICoreWebView2_13>()?
            .Profile()?
            .IsInPrivateModeEnabled(&mut actual)?;
        if actual.as_bool() != private() {
            return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
        }
        self.shield.install(w, self.id)?;
        let s = w.Settings()?.cast::<ICoreWebView2Settings4>()?;
        s.SetAreHostObjectsAllowed(false)?;
        s.SetIsWebMessageEnabled(false)?;
        s.SetIsPasswordAutosaveEnabled(false)?;
        s.SetIsGeneralAutofillEnabled(false)?;
        s.SetAreDevToolsEnabled(true)?;
        s.SetIsBuiltInErrorPageEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(true)?;
        s.SetAreBrowserAcceleratorKeysEnabled(true)?;
        let profile = w.cast::<ICoreWebView2_13>()?.Profile()?;
        let _ = profile.SetPreferredColorScheme(COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK);
        if let Ok(p) = profile.cast::<ICoreWebView2Profile3>() {
            let _ = p.SetPreferredTrackingPreventionLevel(if store::pref("strict") {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
            } else {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
            });
        }
        self.ctrl
            .cast::<ICoreWebView2Controller4>()?
            .SetAllowExternalDrop(false)?;
        let mut token = 0;
        let id = self.id;
        w.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(w) = sender {
                    let mut url = PWSTR::null();
                    w.Source(&mut url)?;
                    post(Event::Source(id, take_pwstr(url)));
                    reader::soon();
                }
                Ok(())
            })),
            &mut token,
        )?;
        stray::watch(w);
        site::install(w, id, &self.shield)?;
        strip::install(w, id)?;
        w.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(
            &DOMContentLoadedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    login::attach(&w, id);
                }
                Ok(())
            })),
            &mut token,
        )?;
        let v = w.cast::<ICoreWebView2_18>()?;
        actions::install(&v, self.id)?;
        let shield = self.shield.clone();
        w.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                shield.loading.set(false);
                redraw();
                reader::soon();
                if let (Some(w), Some(a)) = (sender, args) {
                    login::attach(&w, id);
                    let mut success = windows::core::BOOL::default();
                    a.IsSuccess(&mut success)?;
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    a.WebErrorStatus(&mut status)?;
                    let mut http = 0;
                    if let Ok(a) = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                        a.HttpStatusCode(&mut http)?;
                    }
                    // A download replaces the navigation and is reported as an abort.
                    let untrusted = shield.untrusted.get();
                    let ended = !untrusted && matches!(
                        status,
                        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                            | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
                    );
                    if success.as_bool() || http != 0 {
                        shield.upgraded.take();
                        if http >= 400 && shield.failed.get() {
                            let text = site::refused(http);
                            post(Event::Broken(id, Some((text, shield.address()))));
                        }
                    } else if ended {
                    } else if let Some(url) = shield.upgraded.take() {
                        post(Event::Broken(id, Some((site::INSECURE, url))));
                    } else {
                        let text = site::explain(if untrusted {
                            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
                        } else {
                            status
                        });
                        post(Event::Broken(id, Some((text, shield.address()))));
                    }
                    if success.as_bool() {
                        grabber::page(&w, &shield.address());
                    }
                    if success.as_bool() && !private() {
                        let mut uri = PWSTR::null();
                        w.Source(&mut uri)?;
                        let url = take_pwstr(uri);
                        store::record("history", &url);
                        let mut title = PWSTR::null();
                        w.DocumentTitle(&mut title)?;
                        store::title(&url, &take_pwstr(title));
                        extension::store_page(&w);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let shield = self.shield.clone();
        v.add_ServerCertificateErrorDetected(
            &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut uri = PWSTR::null();
                    a.RequestUri(&mut uri)?;
                    if shield.loading.get()
                        && crate::shield::hostname(&take_pwstr(uri)) == *shield.host.borrow()
                    {
                        shield.untrusted.set(true);
                    }
                    a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        v.add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(|web, a| {
                if let (Some(web), Some(a)) = (web, a) {
                    // The web engine never opens an app by itself. ViewZero asks in its own window.
                    a.SetCancel(true)?;
                    let (mut uri, mut from) = (PWSTR::null(), PWSTR::null());
                    a.Uri(&mut uri)?;
                    a.InitiatingOrigin(&mut from)?;
                    let mut clicked = windows::core::BOOL::default();
                    a.IsUserInitiated(&mut clicked)?;
                    outside::offer(&web, &take_pwstr(uri), &take_pwstr(from), clicked.as_bool());
                }
                Ok(())
            })),
            &mut token,
        )?;
        self.ctrl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    let mut key = 0;
                    a.KeyEventKind(&mut kind)?;
                    a.VirtualKey(&mut key)?;
                    if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    {
                        if let Some(cmd) = shortcut(key) {
                            a.SetHandled(true)?;
                            post(Event::Cmd(cmd));
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }
}
const TYPED: &str = r#"(()=>{for(const e of document.querySelectorAll("input,textarea")){if(/^(hidden|search|submit|button|reset|image|checkbox|radio|range|color)$/.test(e.type)){if(/^(checkbox|radio)$/.test(e.type)&&e.checked!==e.defaultChecked)return true;continue}if(e.value)return true}for(const e of document.querySelectorAll("[contenteditable]"))if(e.isContentEditable&&e.textContent.trim())return true;return false})()"#;
fn audible(web: &ICoreWebView2) -> bool {
    let mut playing = windows::core::BOOL::default();
    unsafe {
        let _ = web
            .cast::<ICoreWebView2_8>()
            .and_then(|w| w.IsDocumentPlayingAudio(&mut playing));
    }
    playing.as_bool()
}
fn failed(id: u64) {
    site::attach(id, None);
    post(Event::Failed(id));
}
unsafe fn controller(env: &ICoreWebView2Environment, id: u64) {
    let cb = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, ctrl| {
        if let Some(ctrl) = ctrl {
            if let Ok(web) = ctrl.CoreWebView2() {
                let view = View {
                    ctrl,
                    web,
                    id,
                    typed: Rc::default(),
                    shield: Rc::default(),
                };
                if view.configure().is_ok() {
                    traces::watch(&view.web);
                    site::attach(id, Some(&view));
                    post(Event::Ready(id, view));
                    return Ok(());
                }
            }
        }
        failed(id);
        Ok(())
    }));
    let result = (|| -> WinResult<()> {
        let e = env.cast::<ICoreWebView2Environment10>()?;
        let options = e.CreateCoreWebView2ControllerOptions()?;
        if private() {
            options.SetProfileName(windows::core::w!("ViewZeroPrivate"))?;
            options.SetIsInPrivateModeEnabled(true)?;
        }
        e.CreateCoreWebView2ControllerWithOptions(Window(hwnd()), &options, &cb)
    })();
    if result.is_err() {
        failed(id);
    }
}
fn complete(env: Option<ICoreWebView2Environment>) {
    STARTING.set(false);
    ENV.with_borrow_mut(|e| *e = env.clone());
    for id in PENDING.take() {
        if let Some(ref e) = env {
            unsafe { controller(e, id) }
        } else {
            failed(id);
        }
    }
    if env.is_some() {
        unsafe { extension::work() };
    } else {
        extension::failed();
    }
}
pub fn restore() -> Session {
    store::session()
}
pub fn create(id: u64) {
    if let Some(e) = ENV.with_borrow(Clone::clone) {
        unsafe { controller(&e, id) };
        return;
    }
    PENDING.with_borrow_mut(|p| p.push(id));
    warm();
}
// The engine searches the local network for screens to cast to, and calls hide the local
// address behind a name that is announced there. Both make Windows Firewall ask about public
// and private networks. Without them, calls leave out the local address altogether.
// The features that are on make the engine ask before a website reaches this PC or the network
// at home. It knows the real address behind a name, also after a redirect.
// The last two are the buttons of the developer tools that send the page to an online assistant.
fn engine_options() -> ICoreWebView2EnvironmentOptions {
    let o = CoreWebView2EnvironmentOptions::default();
    unsafe {
        // Every window has to ask for the same, because they share one engine.
        o.set_are_browser_extensions_enabled(true);
        o.set_additional_browser_arguments(format!(
            "--disk-cache-size={} --enable-features=msWebViewAllowLocalNetworkAccessChecks,LocalNetworkAccessChecks:LocalNetworkAccessChecksWarn/false,LocalNetworkAccessChecksWebSockets,LocalNetworkAccessForWorkers,LocalNetworkAccessForSubframeNavigations --disable-features=MediaRouter,WebRtcHideLocalIpsWithMdns,msEdgeCSSCopilot,msEdgeAIExplainConsoleError --force-webrtc-ip-handling-policy=default_public_interface_only --webrtc-ip-handling-policy=default_public_interface_only",
            safe::MOST
        ));
    }
    o.into()
}
fn warm() {
    if ENV.with_borrow(|e| e.is_some()) || STARTING.replace(true) {
        return;
    }
    clear::used();
    lists::start(false);
    let path = profiles::folder().join("WebView2");
    safe::wait();
    traces::prepare(&path);
    let cb = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|_, e| {
        complete(e);
        Ok(())
    }));
    unsafe {
        if CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(wide(&path.to_string_lossy()).as_ptr()),
            &engine_options(),
            &cb,
        )
        .is_err()
        {
            complete(None);
        }
    }
}

#[path = "strip.rs"]
mod strip;
#[path = "marks.rs"]
mod marks;
#[path = "dock.rs"]
mod dock;
#[path = "traces.rs"]
mod traces;
#[path = "safe.rs"]
mod safe;
#[path = "darkus.rs"]
mod darkus;
use darkus::*;
// The height of everything above the page.
fn bar() -> i32 {
    line() + 46 + marks::high()
}
// Where the row with the address begins. With tabs at the side it is the first one.
fn line() -> i32 {
    if strip::upright() { 0 } else { 40 }
}
// How much of the width that row has. The window buttons share it when it is the only one.
fn row(w: i32) -> i32 {
    if strip::upright() { w - 137 - 30 } else { w }
}
thread_local! {
    // The tab that was looked at last.
    static LOOKED: Cell<u64> = const { Cell::new(0) };
}
const PRIVATE: i32 = 88;
const UNLOAD_AFTER: u64 = 30 * 60;
const ADDRESS: u32 = 0x101016;
const FIELD: u32 = 0x191821;
#[derive(Clone, Copy)]
enum Action {
    Run(Command),
    // The name of a tab group, and the speaker on a tab.
    Folder(u32),
    Sound(usize),
    // A place in the bookmarks bar.
    Mark(usize),
    Go,
    Protect,
    Min,
    Max,
    Exit,
    Menu,
}
#[derive(Default)]
struct Screen {
    tools: Vec<(u32, u16, bool)>,
    url: String,
    saved: bool,
    clock: bool,
    photo: bool,
    shortcuts: bool,
    // The search engine.
    engine: &'static str,
    shield: Option<Rc<Shield>>,
    strip: strip::Strip,
    // The page in front, by the number of its tab.
    page: u64,
    // The key for passwords shows in the address bar.
    key: bool,
    // What was under each place before the last drawing began.
    last: Vec<Action>,
    at: usize,
    home: bool,
    insecure: bool,
    err: Option<&'static str>,
    controller: Option<ICoreWebView2Controller>,
    hover: Option<usize>,
    hits: Vec<(RECT, Action)>,
    wallpaper: Option<Wallpaper>,
}
impl Screen {
    fn options(&mut self) {
        self.clock = store::pref("clock");
        self.photo = store::pref("wallpaper");
        self.shortcuts = store::pref("shortcuts");
        self.engine = engine().name;
        strip::settle();
        marks::settle();
        if !self.photo {
            self.wallpaper = None;
        }
    }
}
fn dimensions() -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd(), &mut r);
    }
    units(r.right, r.bottom)
}
fn units(wide: i32, high: i32) -> (i32, i32) {
    ((wide * 96 + 95) / SCALE.get(), (high * 96 + 95) / SCALE.get())
}
fn bounds(c: &ICoreWebView2Controller) {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd(), &mut r) };
    bounds_in(c, r.right, r.bottom);
}
fn bounds_in(c: &ICoreWebView2Controller, right: i32, bottom: i32) {
    let r = RECT { left: 0, top: 0, right, bottom };
    unsafe {
        record::PAGE_TOP.store(
            if site::full() { 0 } else { px(bar()) },
            std::sync::atomic::Ordering::Relaxed,
        );
        record::PAGE_LEFT.store(px(strip::side()), std::sync::atomic::Ordering::Relaxed);
        record::PAGE_SIDE.store(px(dock::width()), std::sync::atomic::Ordering::Relaxed);
        let _ = c.SetBounds(Bounds {
            left: px(strip::side()),
            top: if site::full() { 0 } else { px(bar()) },
            right: (r.right - px(dock::width())).max(px(strip::side())),
            bottom: r.bottom.max(px(bar())),
        });
    }
}
fn center(h: i32) -> i32 {
    bar() + ((h - bar()) * 26 / 100).max(106)
}
fn address_box(w: i32) -> (i32, i32) {
    let w = row(w);
    // Private windows and windows of one of several profiles have a label beside the buttons.
    let used = 364 + if profiles::chip().is_some() { PRIVATE } else { 0 };
    let span = (w - used).min(1050);
    ((w - used - span) / 2 + 153, span)
}
// The buttons inside the address box, from the right: number, icon, and whether it is lit.
fn tools() -> Vec<(u32, u16, bool)> {
    let (home, saved, key) = SCREEN.with_borrow(|s| (s.home, s.saved, s.key));
    let mut out = vec![];
    if home {
        return out;
    }
    if !private() {
        out.push((68, if saved { 0xe735 } else { 0xe734 }, false));
    }
    if key {
        out.push((panel::KEY, 0xe8d7, false));
    }
    if let Some(lit) = translate::button() {
        out.push((reader::TRANSLATE, 0xe8c1, lit));
    }
    if let Some(lit) = reader::button() {
        out.push((reader::READ, 0xe736, lit));
    }
    out
}
fn layout() {
    let (w, h) = dimensions();
    if w < 1 || h < 1 {
        return;
    }
    let key = panel::passwords::key();
    SCREEN.with_borrow_mut(|s| s.key = key);
    let (home, http, c) = SCREEN.with_borrow(|s| (s.home, s.insecure, s.controller.clone()));
    let (x, width) = address_box(w);
    let pad = if http { 99 } else { 36 };
    // In a narrow window the address keeps its room, and the last buttons make way.
    let mut buttons = tools();
    buttons.truncate(((width - pad - 60 - 120) / 32).max(1) as usize);
    SCREEN.with_borrow_mut(|s| s.tools = buttons.clone());
    unsafe {
        MoveWindow(
            EDIT.get(),
            px(x + pad),
            px(line() + 12),
            px((width - pad - 60 - 32 * buttons.len() as i32).max(30)),
            px(21),
            1,
        );
        MoveWindow(
            SEARCH.get(),
            px((strip::side() + w) / 2 - 211),
            px(center(h) - 11),
            px(410),
            px(23),
            1,
        );
        ShowWindow(SEARCH.get(), if home { SW_SHOWNA } else { SW_HIDE });
    }
    if let Some(c) = c {
        bounds(&c);
    }
    dock::place();
    find::place();
    redraw();
}
fn redraw() {
    unsafe {
        InvalidateRect(hwnd(), null(), 0);
    }
}
pub fn render(b: &Browser, update: bool) {
    let t = b.current();
    SCREEN.with_borrow_mut(|s| {
        s.strip.set(b);
        s.at = b.at;
        s.page = t.generation;
        s.controller = t.view.as_ref().map(|v| v.ctrl.clone());
        s.shield = t.view.as_ref().map(|v| v.shield.clone());
        s.url = t.url.clone();
        s.options();
        s.saved = !t.url.is_empty() && store::contains("bookmarks", &t.url);
        s.err = t.error;
        s.home = t.url.is_empty();
        s.hover = None;
        s.insecure = t.url.starts_with("http://");
        if !s.home {
            s.wallpaper = None;
        }
    });
    let open: Vec<_> = b.tabs.iter().map(|t| t.generation).collect();
    login::closed(&open);
    reader::closed(&open);
    translate::closed(&open);
    let shown = t.generation;
    if LOOKED.replace(shown) != shown {
        reader::soon();
    }
    dock::tabs(&open, t.generation);
    find::page(shown, t.url.is_empty() || t.error.is_some());
    if update {
        panel::passwords::page_changed();
        suggest::hide();
        unsafe {
            SetWindowTextW(EDIT.get(), wide(&t.url).as_ptr());
            SetWindowTextW(SEARCH.get(), wide("").as_ptr());
        }
    }
    site::sync_full();
    layout();
}
pub fn focus() {
    unsafe {
        SetFocus(EDIT.get());
        SendMessageW(EDIT.get(), 0xb1, 0, -1);
    }
}
pub fn quit() {
    unsafe {
        PostMessageW(hwnd(), WM_CLOSE, 0, 0);
    }
}
pub fn invalid() {
    question::tell("Enter a search or a web address.\n\nAn address with a user name or password in it is not opened.");
    focus();
}
fn submit(edit: HWND) {
    let mut buf = [0u16; 8194];
    let n = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 {
        unsafe {
            SetFocus(hwnd());
        }
        let typed = String::from_utf16_lossy(&buf[..n as usize]);
        if torrent::magnet(typed.trim()) {
            torrent::offer(typed.trim());
        } else {
            dispatch(Event::Input(typed));
        }
    } else {
        unsafe {
            SetFocus(edit);
        }
    }
}
fn shortcut(key: u32) -> Option<Command> {
    unsafe {
        if GetKeyState(VK_CONTROL as i32) < 0 {
            let shift = GetKeyState(16) < 0;
            return match key {
                83 if shift => Some(Utility(83)),
                69 if shift => Some(Utility(69)),
                46 if shift => Some(Utility(46)),
                66 if shift => Some(Utility(66)),
                // The engine opens these itself.
                67 | 74 if shift => {
                    dock::expect();
                    None
                }
                73 if shift => Some(Utility(123)),
                85 => Some(Utility(site::VIEW_SOURCE)),
                68 | 72 | 74 | 80 | 187 | 189 | 48 | 188 => Some(Utility(key)),
                78 => Some(WindowMode(shift)),
                70 if !shift && find::able() => Some(Utility(find::OPEN)),
                71 if find::able() => Some(Utility(if shift { find::PREVIOUS } else { find::NEXT })),
                76 => Some(Focus),
                84 => Some(if shift { Reopen } else { New }),
                87 => Some(Close),
                82 => Some(Reload),
                9 => Some(if shift { Previous } else { Next }),
                _ => None,
            };
        }
        if GetKeyState(VK_MENU as i32) < 0 {
            return match key {
                37 => Some(Back),
                39 => Some(Forward),
                36 => Some(Home),
                _ => None,
            };
        }
        if key == 114 && find::able() {
            return Some(Utility(if GetKeyState(16) < 0 { find::PREVIOUS } else { find::NEXT }));
        }
        if key == 122 || key == 123 {
            Some(Utility(key))
        } else if key == 120 {
            Some(Utility(reader::READ))
        } else {
            (key == 116).then_some(Reload)
        }
    }
}
unsafe fn act(a: Action) {
    match a{
        Action::Protect=>panel::open(panel::Page::Shield),
        Action::Go=>submit(SEARCH.get()),
        Action::Folder(id)=>dispatch(Event::Tabs(Do::Fold(id))),
        Action::Sound(i)=>if let Some(key)=SCREEN.with_borrow(|s|s.strip.tabs.get(i).map(|t|t.key)){dispatch(Event::Tabs(Do::Mute(key)))},
        Action::Mark(i)=>marks::click(i),
        Action::Min=>{ShowWindow(hwnd(),SW_MINIMIZE);}
        Action::Max=>{ShowWindow(hwnd(),if IsZoomed(hwnd())!=0{SW_RESTORE}else{SW_MAXIMIZE});}
        Action::Exit=>quit(),
        Action::Menu=>panel::open(panel::Page::Menu),
        Action::Run(Release)=>if question::ask("Unload background pages?\n\nTheir addresses stay in the tab bar. Unsaved forms and page history in those tabs will be lost.","Unload","Cancel",question::Kind::Plain){command(Release)},
        Action::Run(c)=>command(c)
    }
}
unsafe extern "system" fn edit_proc(
    win: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    _: usize,
) -> isize {
    if msg == WM_CONTEXTMENU {
        site::text_menu(win, lp);
        return 0;
    }
    let result = DefSubclassProc(win, msg, wp, lp);
    // Asking for the length is a message too, so only ask where it matters.
    let empty = || GetWindowTextLengthW(win) == 0;
    // Windows wipes the hint on these, except for its lowest row, so draw all of it again.
    let wiped = match msg {
        WM_SETFOCUS | WM_KILLFOCUS | WM_CHAR | WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_SETTEXT | WM_CUT | WM_CLEAR | WM_UNDO | WM_SETFONT | 0xb1 => true,
        WM_MOUSEMOVE => wp & 1 != 0,
        _ => false,
    };
    if wiped && empty() {
        InvalidateRect(win, null(), 1);
    }
    if msg == WM_PAINT && empty() {
        HideCaret(win);
        let dc = GetDC(win);
        let mut r = RECT::default();
        GetClientRect(win, &mut r);
        SetBkMode(dc, TRANSPARENT as i32);
        let main = win == SEARCH.get();
        let hint = if win == find::field() {
            "Find in page".into()
        } else {
            format!("Search {} or {}", engine().name, if main { "type a URL" } else { "enter an address" })
        };
        text(
            dc,
            r,
            &hint,
            if main { 16 } else { 14 },
            400,
            0xa39eaf,
            false,
        );
        ReleaseDC(win, dc);
        ShowCaret(win);
    }
    if msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
        redraw();
        InvalidateRect(GetParent(win), null(), 0);
    }
    // The rest is for addresses and searches.
    if win == find::field() {
        return result;
    }
    match msg {
        WM_KILLFOCUS => suggest::hide(),
        WM_CHAR if wp >= 32 && wp != 127 => suggest::changed(win, true),
        WM_CHAR if wp == 8 => suggest::changed(win, false),
        WM_KEYDOWN if wp == 46 => suggest::changed(win, false),
        WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO => suggest::changed(win, false),
        _ => {}
    }
    result
}
// The small text fields in ViewZero's windows keep the menu that Windows draws. This makes it dark.
unsafe fn dark_menus() {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    let lib = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    // It has only a number. 2 is "always dark".
    if let Some(f) = (!lib.is_null()).then(|| GetProcAddress(lib, 135 as *const u8)).flatten() {
        let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
        mode(2);
    }
}
// How wide the unseen edge of a window is, where the mouse resizes it.
unsafe fn edge(win: HWND) -> i32 {
    let dpi = GetDpiForWindow(win);
    GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
}
// Which side a point resizes, or 0. The corners reach further along the sides, so they are easy to hit.
fn border(x: i32, y: i32, w: i32, h: i32, thin: i32, corner: i32) -> u32 {
    let (l, r, t, b) = (x < thin, x >= w - thin, y < thin, y >= h - thin);
    if !(l || r || t || b) {
        return 0;
    }
    match (x < corner, x >= w - corner, y < corner, y >= h - corner) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        _ if l => HTLEFT,
        _ if r => HTRIGHT,
        _ if t => HTTOP,
        _ => HTBOTTOM,
    }
}
unsafe extern "system" fn procedure(win: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        // The sides and the bottom keep the unseen edge that Windows draws around every window. The
        // web page cannot cover it, so the window can be resized there. The top is all ViewZero.
        WM_NCCALCSIZE if wp != 0 => {
            let all = &mut *(lp as *mut [RECT; 3]);
            if !site::full() {
                let r = &mut all[0];
                let edge = edge(win);
                r.left += edge;
                r.right -= edge;
                r.bottom -= edge;
                if IsZoomed(win) != 0 {
                    r.top += edge;
                }
            }
            let size = |r: &RECT| (r.right - r.left, r.bottom - r.top);
            // Before the start is over, nobody sees the window.
            let seen = IsWindowVisible(win) != 0 || OPENING.get();
            if !hwnd().is_null() && seen && IsIconic(win) == 0 && size(&all[0]) != size(&all[2]) {
                let (w, h) = size(&all[0]);
                let (old_w, old_h) = size(&all[2]);
                if (w > old_w || h > old_h) && !DRAGGING.get() {
                    // The web engine needs a few frames for a larger page. It gets them while the
                    // old window still shows, so the new one does not open with an empty part.
                    let page = SCREEN.with(|s| {
                        s.try_borrow().ok().and_then(|s| s.err.is_none().then(|| s.controller.clone()).flatten())
                    });
                    if let Some(c) = page {
                        bounds_in(&c, w, h);
                        for _ in 0..EARLY {
                            windows_sys::Win32::Graphics::Dwm::DwmFlush();
                        }
                    }
                }
                darkus::prepare(w, h);
                // Windows would copy the old picture into the corner of the new window.
                let none = RECT { left: all[0].left, top: all[0].top, right: all[0].left + 1, bottom: all[0].top + 1 };
                (all[1], all[2]) = (none, none);
                return WVR_VALIDRECTS as isize;
            }
        }
        // Before WM_SIZE, which Windows sends from here.
        WM_WINDOWPOSCHANGED if !hwnd().is_null() => {
            darkus::show();
            return DefWindowProcW(win, msg, wp, lp);
        }
        WM_ENTERSIZEMOVE => {
            DRAGGING.set(true);
            darkus::dragging(true);
        }
        WM_EXITSIZEMOVE => {
            DRAGGING.set(false);
            darkus::dragging(false);
        }
        WM_NCHITTEST if site::full() => return HTCLIENT as isize,
        WM_NCHITTEST if !hwnd().is_null() => {
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(win, &mut pt);
            let (x, y) = (pt.x, pt.y);
            let (w, h) = dimensions();
            if IsZoomed(win) == 0 {
                let hit = border(x, y, px(w), px(h), px(5), px(14));
                if hit != 0 {
                    return hit as isize;
                }
            }
            let (left, wide) = address_box(w);
            let address = y >= px(line()) && x >= px(left) && x < px(left + wide);
            if y < px(40) && !address && SCREEN.with_borrow(|s| s.hit(x, y).is_none()) {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_GETMINMAXINFO => {
            let edge = edge(win);
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: px(if strip::upright() { 880 } else { 795 }) + 2 * edge,
                y: px(475) + edge,
            };
        }
        WM_SIZE if !EDIT.get().is_null() => {
            if let Some(c) = SCREEN.with_borrow(|s| {
                s.err
                    .is_none()
                    .then(|| s.controller.clone())
                    .flatten()
            }) {
                let _ = c.SetIsVisible(wp != SIZE_MINIMIZED as usize);
            }
            suggest::hide();
            if wp != SIZE_MINIMIZED as usize {
                panel::follow();
                layout();
                for w in [EDIT.get(), SEARCH.get()] {
                    RedrawWindow(w, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
                }
            }
        }
        // The scaling changed in Windows, or the window went to a screen with another one. The web
        // engine follows at once, so the window has to follow too.
        WM_DPICHANGED => {
            SCALE.set((wp & 65535) as i32);
            panel::shut();
            suggest::hide();
            fonts();
            SCREEN.with_borrow_mut(|s| s.wallpaper = None);
            let r = &*(lp as *const RECT);
            SetWindowPos(win, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            layout();
        }
        WM_MOVE => {
            suggest::hide();
            panel::follow();
            if let Some(c) = SCREEN.with_borrow(|s| s.controller.clone()) {
                let _ = c.NotifyParentWindowPositionChanged();
            }
            find::place();
            dock::place();
        }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            let color = rgb(if lp as HWND == EDIT.get() {
                ADDRESS
            } else {
                FIELD
            });
            SetTextColor(dc, rgb(0xf8f6ff));
            SetBkColor(dc, color);
            SetDCBrushColor(dc, color);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_PAINT if !hwnd().is_null() => paint(),
        WM_COMMAND
            if wp >> 16 == 0x300
                && lp as HWND == GetFocus()
                && !STARTING.get()
                && ENV.with_borrow(|e| e.is_none()) =>
        {
            if GetWindowTextLengthW(lp as HWND) > 0 && store::pref("warm") {
                warm();
            }
        }
        login::OFFER => panel::passwords::offer(wp),
        login::FORM => panel::passwords::recommend(),
        panel::passwords::DONE => panel::passwords::finish(lp),
        WM_TIMER if wp == panel::passwords::CLEAN => panel::passwords::clean(),
        // 7: Windows was locked.
        WM_WTSSESSION_CHANGE if wp == 7 && !store::pref("vault_stay") => panel::passwords::lock(),
        import::DONE => import::finish(lp),
        permit::CHANGED => panel::refresh_site(),
        suggest::CHANGED => suggest::news(),
        WM_TIMER if wp == suggest::ASK_TIMER => suggest::ask(),
        extension::CHANGED => extension::news(),
        grabber::CHANGED => grabber::news(),
        torrent::CHANGED => {
            if wp == 1 {
                panel::ask_torrent();
            } else {
                torrent::news();
            }
        }
        update::CHANGED => {
            panel::updated();
            if wp == 1 {
                if let Some(v) = update::waiting() {
                    site::tell(&format!("ViewZero {v} is available. Open the menu to install it."));
                }
            } else if wp == 2 {
                update::hand_over();
            }
            redraw();
        }
        WM_TIMER if wp == 1 => {
            lists::start(false);
        }
        WM_TIMER if wp == 2 => {
            actions::metrics();
            panel::passwords::tick();
            if store::pref("unload") && !actions::busy() {
                dispatch(Event::Sweep(std::time::Duration::from_secs(UNLOAD_AFTER)));
            }
        }
        WM_TIMER if wp == actions::TICK => actions::trim(),
        WM_TIMER if wp == site::NOTICE_TIMER => site::end_notice(),
        WM_COPYDATA => return site::receive(lp),
        site::PROMPT => site::prompts(),
        site::UPGRADE => site::upgrades(),
        outside::ASK => outside::ask(),
        site::BLOCKED => {
            site::tell(if wp == 0 {
                "ViewZero blocked a pop-up ad"
            } else {
                "ViewZero stopped an ad from replacing this page"
            });
            redraw();
        }
        site::CONTEXT => site::open_menu(),
        site::SCREEN_MODE => site::sync_full(),
        WM_TIMER if wp == reader::TIMER => reader::look(),
        WM_TIMER if wp == translate::REST => translate::rest(),
        translate::NEWS => translate::news(wp, lp),
        site::ENGINE_LOST => {
            translate::lost();
            ENV.take();
        }
        WM_TIMER if wp == 3 => {
            KillTimer(win, 3);
            quit();
        }
        m if m == WM_APP + 2 => actions::process(),
        m if m == WM_APP + 3 => match wp {
            2 => site::tell("Screenshot saved in Pictures\\ViewZero"),
            _ => actions::alert("The operation could not be completed."),
        },
        record::DONE => record::finished(wp),
        m if m == WM_APP + 4 => actions::trim(),
        m if m == WM_APP + 5 => panel::tool(wp as u32),
        WM_APP => {
            for e in POSTED.take() {
                dispatch(e)
            }
        }
        WM_CAPTURECHANGED if lp as HWND != win => {
            dock::release();
            strip::release_edge();
            strip::release();
        }
        WM_MOUSEWHEEL => {
            let mut at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ScreenToClient(win, &mut at);
            if strip::over(at) {
                strip::wheel((wp >> 16) as i16 as i32);
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONUP => {
            if msg == WM_LBUTTONDOWN {
                panel::pressed();
            }
            let mut at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            let action = SCREEN.with_borrow(|s| s.hit(at.x, at.y).map(|i| s.hits[i].1));
            if msg == WM_LBUTTONDOWN && (dock::press(at.x, at.y) || strip::press_edge(at.x, at.y)) {
            } else if msg == WM_LBUTTONDOWN {
                strip::press(at, action);
            } else {
                ClientToScreen(win, &mut at);
                let _ = strip::menu(action, at) || marks::menu(action, (lp >> 16) as i16 as i32, at);
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONUP | WM_MBUTTONUP => {
            let x = lp as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            if msg == WM_MOUSEMOVE && (dock::moved(x) || strip::moved_edge(x) || strip::moved(x, y)) {
                return 0;
            }
            if msg == WM_LBUTTONUP && (dock::release() || strip::release_edge() || strip::release()) {
                return 0;
            }
            let (idx, action) = SCREEN.with_borrow(|s| {
                let i = s.hit(x, y);
                (i, i.map(|i| s.hits[i].1))
            });
            if msg == WM_MOUSEMOVE {
                if SCREEN.with_borrow_mut(|s| {
                    let changed = s.hover != idx;
                    s.hover = idx;
                    changed
                }) {
                    let mut tr = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: win,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tr);
                    redraw();
                }
                if idx.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                } else if dock::on_edge(x, y) || strip::on_edge(x, y) {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                }
            } else if msg == WM_MBUTTONUP {
                if let Some(Action::Run(Select(i) | CloseAt(i)) | Action::Sound(i)) = action {
                    command(CloseAt(i))
                } else if let Some(Action::Mark(i)) = action {
                    marks::middle(i, true);
                }
            } else if let Some(a) = action {
                act(a);
                return 0;
            } else if y > px(line()) && y < px(line() + 46) {
                focus();
            } else if SCREEN.with_borrow(|s| s.home)
                && (y - px(center(dimensions().1))).abs() < px(28)
            {
                SetFocus(SEARCH.get());
            }
            if msg == WM_LBUTTONUP {
                panel::released();
            }
        }
        0x02a3 => {
            SCREEN.with_borrow_mut(|s| s.hover = None);
            redraw();
        }
        WM_CLOSE => {
            if clear::leaving() {
                return 0;
            }
            if !actions::busy() || actions::ask("Close ViewZero while a download is active?\n\nThe download stops.", "Close", "Stay", actions::Kind::Danger) {
                record::finish_now();
                store::save_session(session());
                let wait = clear::leave();
                crate::grab::shutdown();
                shutdown();
                if wait {
                    // Pages end first, so that they cannot store anything again.
                    ShowWindow(win, SW_HIDE);
                    extension::close();
                    SCREEN.with_borrow_mut(|s| s.controller = None);
                    SetTimer(win, clear::LATE, 10000, None);
                    clear::leave_engine();
                } else {
                    DestroyWindow(win);
                }
            }
        }
        // Windows shuts down or signs out, and ends ViewZero without closing its window.
        WM_ENDSESSION if wp != 0 => store::save_session(session()),
        clear::DONE => {
            DestroyWindow(win);
        }
        // The next start tries again.
        WM_TIMER if wp == clear::LATE => {
            DestroyWindow(win);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(win, msg, wp, lp),
    }
    0
}
thread_local! {static FONTS: Cell<[HFONT; 2]> = const { Cell::new([null_mut(); 2]) };}
unsafe fn fonts() {
    let new = [(EDIT.get(), 14), (SEARCH.get(), 16)].map(|(edit, size)| {
        let f = font(size, 400);
        SendMessageW(edit, WM_SETFONT, f as usize, 1);
        f
    });
    for f in FONTS.replace(new) {
        DeleteObject(f);
    }
}
// The same size as another window, a little lower and to the right. At the end of the screen it
// starts again in the corner.
fn next_to(r: RECT, area: RECT, step: i32) -> RECT {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (mut x, mut y) = (r.left + step, r.top + step);
    if x + w > area.right {
        x = area.left;
    }
    if y + h > area.bottom {
        y = area.top;
    }
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
pub fn run() {
    unsafe {
        // Libraries of Windows come from Windows only, never from the folder of the program.
        use windows_sys::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        if site::hand_over() {
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SCALE.set(GetDpiForSystem() as i32);
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        let mut token = 0;
        gp::GdiplusStartup(
            &mut token,
            &gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        if !profiles::begin() {
            gp::GdiplusShutdown(token);
            CoUninitialize();
            return;
        }
        if site::requested().is_none() {
            darkus::early();
            dark_menus();
        }
        let module = GetModuleHandleW(null());
        let name = wide("ViewZero");
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(module, 1usize as *const u16),
            ..Default::default()
        };
        RegisterClassW(&class);
        profiles::refresh();
        let title = wide(&match profiles::chip() {
            Some((name, _)) => format!("ViewZero • {name}"),
            None => "ViewZero".into(),
        });
        let win = CreateWindowExW(
            0,
            name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(1140),
            px(760),
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if win.is_null() {
            return;
        }
        // The first window is maximized. Another one follows the window that is open.
        let beside = profiles::smaller();
        if let Some(r) = beside {
            let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut m);
            // Counted from the free part of the main screen, as this kind of position is.
            let area = m.rcWork;
            let (x, y) = (area.right - area.left, area.bottom - area.top);
            let own = RECT { left: m.rcMonitor.left, top: m.rcMonitor.top, right: m.rcMonitor.left + x, bottom: m.rcMonitor.top + y };
            let p = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE as u32,
                rcNormalPosition: next_to(r, own, 32 * GetDpiForWindow(win) as i32 / 96),
                ..Default::default()
            };
            // Twice, because a screen with another scaling changes the size the first time.
            SetWindowPlacement(win, &p);
            SetWindowPlacement(win, &p);
        }
        HWND_MAIN.set(win);
        // The window can open on a screen with another scaling than the main one.
        SCALE.set(GetDpiForWindow(win) as i32);
        let edge = edge(win);
        if beside.is_none() {
            SetWindowPos(win, null_mut(), 0, 0, px(1140) + 2 * edge, px(760) + edge, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        profiles::mark(win);
        safe::begin();
        SetWindowPos(
            win,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        for (attr, val) in [(20, 1u32), (33, 2), (34, rgb(0x393346))] {
            DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4);
        }
        for is_search in [false, true] {
            let edit = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                null(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                0,
                0,
                10,
                10,
                win,
                null_mut(),
                module,
                null(),
            );
            if is_search {
                SEARCH.set(edit)
            } else {
                EDIT.set(edit)
            }
            SetWindowSubclass(edit, Some(edit_proc), 1, 0);
        }
        fonts();
        panel::init();
        question::init();
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(win, 0);
        if !private() {
            SetTimer(win, 1, 3600000, None);
        }
        if private() && std::env::args_os().any(|s| s == "--15min") {
            SetTimer(win, 3, 900000, None);
        }
        SetTimer(win, 2, 5000, None);
        clear::begin();
        dispatch(Event::Start);
        OPENING.set(true);
        ShowWindow(win, if beside.is_some() { SW_SHOW } else { SW_MAXIMIZE });
        OPENING.set(false);
        darkus::forget_early();
        if SCREEN.with_borrow(|s| s.home) {
            SetFocus(SEARCH.get());
        }
        update::check(true);
        extension::check();
        if let Some(old) = notes::updated() {
            panel::notes(old);
        }
        if let Some(Err(name)) = site::asked() {
            question::tell(&crate::browser::local::refusal(&name));
        }
        actions::metrics();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                if find::key(msg.hwnd, msg.wParam as u32) {
                    continue;
                }
                let edit = msg.hwnd == EDIT.get() || msg.hwnd == SEARCH.get();
                if edit && suggest::key(msg.hwnd, msg.wParam as u32) {
                    continue;
                }
                if edit && msg.wParam == 13 {
                    submit(msg.hwnd);
                    continue;
                }
                if edit && msg.wParam == 65 && GetKeyState(17) < 0 {
                    SendMessageW(msg.hwnd, 0xb1, 0, -1);
                    continue;
                }
                if let Some(c) = shortcut(msg.wParam as u32) {
                    command(c);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        panel::passwords::end();
        crate::grab::shutdown();
        shutdown();
        site::shutdown();
        POSTED.take();
        SCREEN.take();
        strip::forget();
        marks::forget();
        ENV.take();
        for f in FONTS.replace([null_mut(); 2]) {
            DeleteObject(f);
        }
        gp::GdiplusShutdown(token);
        CoUninitialize();
        safe::wait();
        traces::sweep();
    }
}
#[cfg(test)]
mod border_tests {
    use super::*;
    #[test]
    fn searches_go_to_the_chosen_engine() {
        assert_eq!(ENGINES[0].name, "Google");
        for e in ENGINES {
            assert!(allowed(e.page) && allowed(&format!("https://{}{}q=a", e.host, e.words)), "{}", e.name);
            assert!(e.words.ends_with(['?', '&']));
        }
    }
    #[test]
    fn another_window_has_the_same_size() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let at = |l, t, w, h| {
            let r = next_to(RECT { left: l, top: t, right: l + w, bottom: t + h }, area, 32);
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        };
        assert_eq!(at(100, 80, 1140, 760), (132, 112, 1140, 760));
        // No room below, and then none at the side either.
        assert_eq!(at(100, 260, 1140, 760), (132, 0, 1140, 760));
        assert_eq!(at(770, 260, 1140, 760), (0, 0, 1140, 760));
    }
    #[test]
    fn every_side_resizes() {
        let at = |x, y| border(x, y, 1000, 700, 5, 14);
        assert_eq!([at(-3, 300), at(1003, 300), at(500, 1), at(500, 703)], [HTLEFT, HTRIGHT, HTTOP, HTBOTTOM]);
        assert_eq!([at(-3, 10), at(995, 2), at(8, 702), at(1002, 690)], [HTTOPLEFT, HTTOPRIGHT, HTBOTTOMLEFT, HTBOTTOMRIGHT]);
        assert_eq!([at(500, 300), at(10, 10)], [0, 0]);
    }
}
