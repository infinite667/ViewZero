// Behaviour that a site can trigger: popups, permissions, full screen, crashes and
// upgrades to HTTPS. Handlers only queue work. Dialogs open from the message loop.
use super::*;
use std::{
    collections::HashSet,
    rc::Rc,
    time::Instant,
};
use windows_sys::Win32::{System::DataExchange::COPYDATASTRUCT, UI::Shell::ShellExecuteW};

pub struct Popup {
    pub url: String,
    // The page that opened it.
    pub opener: u64,
    // Opened with Ctrl, so the page in front stays.
    pub behind: bool,
    from: String,
    // The frame that asked for an empty tab after a doubtful click.
    embed: Option<String>,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}
impl Popup {
    unsafe fn finish(self, web: Option<&ICoreWebView2>) {
        if let Some(web) = web {
            let _ = self.args.SetNewWindow(web);
        }
        let _ = self.args.SetHandled(true);
        let _ = self.deferral.Complete();
    }
}
struct Prompt {
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    web: ICoreWebView2,
    origin: String,
    kind: i32,
}
thread_local! {
    static ASKING: Cell<bool> = const { Cell::new(false) };
    static POPUPS: RefCell<Vec<(u64, Popup)>> = const { RefCell::new(vec![]) };
    static PROMPTS: RefCell<Vec<Prompt>> = const { RefCell::new(vec![]) };
    static UPGRADES: RefCell<Vec<(ICoreWebView2, String)>> = const { RefCell::new(vec![]) };
    static ALLOW_HTTP: RefCell<HashSet<String>> = RefCell::default();
    static MIGRATED: Cell<bool> = const { Cell::new(false) };
    static KEY_FULL: Cell<bool> = const { Cell::new(false) };
    static FULL: Cell<bool> = const { Cell::new(false) };
    static PLACE: Cell<Option<WINDOWPLACEMENT>> = const { Cell::new(None) };
    static CHOSEN: Cell<Option<Instant>> = const { Cell::new(None) };
    static MENU: RefCell<Option<Context>> = const { RefCell::new(None) };
    static NOTICE: Cell<HWND> = const { Cell::new(null_mut()) };
}
pub const PROMPT: u32 = WM_APP + 6;
pub const UPGRADE: u32 = WM_APP + 7;
pub const SCREEN_MODE: u32 = WM_APP + 8;
pub const ENGINE_LOST: u32 = WM_APP + 9;
pub const BLOCKED: u32 = WM_APP + 11;
const DECIDE: usize = 0x565a50;
pub const CONTEXT: u32 = WM_APP + 12;
pub const NOTICE_TIMER: usize = 4;

// Popups keep their link to the page that opened them. Sign-in windows depend on it.
pub fn expect(id: u64, popup: Popup) {
    POPUPS.with_borrow_mut(|p| p.push((id, popup)));
}
pub fn attach(id: u64, view: Option<&View>) {
    let popup = POPUPS.with_borrow_mut(|p| {
        p.iter()
            .position(|(n, _)| *n == id)
            .map(|i| p.swap_remove(i).1)
    });
    if let Some(p) = popup {
        if let Some(v) = view {
            v.shield.opened_by(&p.from, p.embed.clone());
        }
        unsafe { p.finish(view.map(|v| &v.web)) }
    }
}
use crate::rules::origin;
pub unsafe fn prompts() {
    // More can arrive while a question is open. They wait, so that none is asked twice.
    if ASKING.replace(true) {
        return;
    }
    while let Some(p) = PROMPTS.with_borrow_mut(|q| (!q.is_empty()).then(|| q.remove(0))) {
        let kind = COREWEBVIEW2_PERMISSION_KIND(p.kind);
        // An earlier question in this list may have settled it.
        let allow = permit::answer(&p.origin, kind).unwrap_or_else(|| {
            // A page in the background never gets to raise a dialog.
            if actions::page().as_ref() != Some(&p.web) {
                return false;
            }
            let Some((key, what)) = permit::question(kind) else { return false };
            let yes = question::site(&format!(
                "Allow {} to {what}?\n\nViewZero remembers your answer. You can change it with the button at the left of the address.",
                p.origin
            ), "Allow", "Block", actions::Kind::Careful);
            permit::choose(&p.origin, key, if yes { permit::Choice::Allow } else { permit::Choice::Block });
            yes
        });
        let _ = p.args.SetState(if allow {
            COREWEBVIEW2_PERMISSION_STATE_ALLOW
        } else {
            COREWEBVIEW2_PERMISSION_STATE_DENY
        });
        let _ = p.deferral.Complete();
    }
    ASKING.set(false);
}
// Earlier versions stored a permanent "deny" in the profile, which would hide the question.
// Forgets what the person chose for every site.
pub fn forget() {
    store::reset_site(None);
    crate::browser::sound();
    ALLOW_HTTP.take();
    MIGRATED.set(false);
    let profile = actions::page()
        .and_then(|p| unsafe { p.cast::<ICoreWebView2_13>().and_then(|p| p.Profile()).ok() });
    if let Some(p) = profile {
        unsafe { reset_saved(&p) };
    }
}
unsafe fn reset_saved(profile: &ICoreWebView2Profile) {
    let Ok(p) = profile.cast::<ICoreWebView2Profile4>() else {
        return;
    };
    if MIGRATED.replace(true) {
        return;
    }
    let target = p.clone();
    let _ = p.GetNonDefaultPermissionSettings(
        &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
            let Some(list) = list else { return Ok(()) };
            let mut n = 0;
            list.Count(&mut n)?;
            for i in 0..n {
                let s = list.GetValueAtIndex(i)?;
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                let mut site = PWSTR::null();
                s.PermissionKind(&mut kind)?;
                s.PermissionOrigin(&mut site)?;
                target.SetPermissionState(
                    kind,
                    PCWSTR(wide(&take_pwstr(site)).as_ptr()),
                    COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
                    &SetPermissionStateCompletedHandler::create(Box::new(|_| Ok(()))),
                )?;
            }
            Ok(())
        })),
    );
}
pub use crate::rules::{local, INSECURE};
// Returns true when the navigation must be cancelled because a secure one replaces it.
pub fn upgrade(web: &ICoreWebView2, id: u64, url: &str, last: &RefCell<Option<String>>) -> bool {
    let host = crate::shield::hostname(url);
    let insecure = url
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"));
    let looped = last
        .borrow()
        .as_ref()
        .is_some_and(|u| crate::shield::hostname(u) == host);
    if !insecure {
        if !looped {
            last.take();
        }
        return false;
    }
    if local(&host) || !store::pref("secure") || ALLOW_HTTP.with_borrow(|a| a.contains(&host)) {
        last.take();
        return false;
    }
    // A secure page that sends the visitor back to HTTP would otherwise loop forever.
    if looped {
        last.take();
        post(Event::Broken(id, Some((INSECURE, url.into()))));
        return true;
    }
    let Ok(mut secure) = url::Url::parse(url) else {
        return true;
    };
    // An HTTP port rarely answers HTTPS, but trying it is harmless.
    if secure.set_scheme("https").is_ok() {
        *last.borrow_mut() = Some(url.into());
        UPGRADES.with_borrow_mut(|q| q.push((web.clone(), secure.into())));
        unsafe {
            PostMessageW(hwnd(), UPGRADE, 0, 0);
        }
    }
    true
}
pub fn accept_http() {
    let url = actions::address();
    if SCREEN.with_borrow(|s| s.err) != Some(INSECURE) || !allowed(&url) {
        return;
    }
    if let Some(web) = actions::page() {
        ALLOW_HTTP.with_borrow_mut(|a| a.insert(crate::shield::hostname(&url)));
        unsafe {
            let _ = web.Navigate(PCWSTR(wide(&url).as_ptr()));
        }
    }
}
pub fn leave_error() {
    let shield = SCREEN.with_borrow(|s| s.shield.clone());
    let (Some(web), Some(shield)) = (actions::page(), shield) else {
        return;
    };
    unsafe {
        if shield.failed.get() {
            // The failed attempt is an entry in the page history. Step over it.
            let mut can = windows::core::BOOL::default();
            let _ = web.CanGoBack(&mut can);
            if can.as_bool() {
                let _ = web.GoBack();
                return;
            }
        } else {
            let mut uri = PWSTR::null();
            if web.Source(&mut uri).is_ok() {
                let url = take_pwstr(uri);
                if opens(&url) {
                    post(Event::Restore(shield.tab.get(), url));
                    return;
                }
            }
        }
    }
    command(Home);
}
pub unsafe fn upgrades() {
    for (web, url) in UPGRADES.take() {
        let _ = web.Navigate(PCWSTR(wide(&url).as_ptr()));
    }
}
pub fn full() -> bool {
    FULL.get()
}
pub fn toggle_full() {
    // The home screen has no page to fill the display, so F11 maximizes it as before.
    if actions::page().is_none() {
        KEY_FULL.set(false);
        unsafe { act(Action::Max) };
        return;
    }
    KEY_FULL.set(!KEY_FULL.get());
    sync_full();
}
// The window follows F11 and the visible page. Hidden pages have no say.
pub fn sync_full() {
    let mut element = windows::core::BOOL::default();
    if let Some(web) = actions::page() {
        unsafe {
            let _ = web.ContainsFullScreenElement(&mut element);
        }
    }
    let want = actions::page().is_some() && (element.as_bool() || KEY_FULL.get());
    if want == FULL.get() {
        return;
    }
    let win = hwnd();
    unsafe {
        if want {
            let mut place = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(win, &mut place) == 0
                || GetMonitorInfoW(MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            {
                return;
            }
            PLACE.set(Some(place));
            FULL.set(true);
            let style = GetWindowLongPtrW(win, GWL_STYLE);
            SetWindowLongPtrW(win, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW as isize));
            let r = info.rcMonitor;
            SetWindowPos(
                win,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
            notice(
                r,
                if element.as_bool() {
                    "Full screen   ·   Press Esc to exit"
                } else {
                    "Full screen   ·   Press F11 to exit"
                },
            );
        } else {
            FULL.set(false);
            KEY_FULL.set(false);
            end_notice();
            let style = GetWindowLongPtrW(win, GWL_STYLE);
            SetWindowLongPtrW(win, GWL_STYLE, style | WS_OVERLAPPEDWINDOW as isize);
            if let Some(place) = PLACE.take() {
                SetWindowPlacement(win, &place);
            }
            SetWindowPos(
                win,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
        let bar = if FULL.get() { SW_HIDE } else { SW_SHOWNA };
        ShowWindow(EDIT.get(), bar);
    }
    layout();
}
// A page that fills the screen could imitate the browser, so say how to leave.
// Clicks go through it.
unsafe fn notice(screen: RECT, message: &str) {
    end_notice();
    let edge = px(question::EDGE);
    let (w, h) = question::notice_size(message, screen.right - screen.left - px(24));
    let win = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        question::NOTICE.0,
        wide(message).as_ptr(),
        WS_POPUP,
        screen.left + (screen.right - screen.left - w) / 2 - edge,
        screen.top + px(20) - edge,
        w + 2 * edge,
        h + 2 * edge,
        hwnd(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if win.is_null() {
        return;
    }
    question::notice(win, message);
    ShowWindow(win, SW_SHOWNOACTIVATE);
    NOTICE.set(win);
    SetTimer(hwnd(), NOTICE_TIMER, 3500, None);
}
// A short message that goes away by itself.
pub fn tell(message: &str) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd(), &mut r);
        let mut at = POINT { x: px(strip::side()), y: px(bar()) };
        r.right -= at.x;
        ClientToScreen(hwnd(), &mut at);
        r.left += at.x;
        r.right += at.x;
        r.top = at.y;
        notice(r, message);
    }
}
pub fn end_notice() {
    unsafe {
        KillTimer(hwnd(), NOTICE_TIMER);
        let win = NOTICE.replace(null_mut());
        if !win.is_null() {
            DestroyWindow(win);
        }
    }
}
// The address of the visible link under the mouse, or of the one that the keyboard is on.
const HOVERED: &str = "(()=>{let r=document,a;for(;;){a=r.querySelector('a[href]:hover')||a;const h=[...r.querySelectorAll(':hover')].pop();if(!h||!h.shadowRoot)break;r=h.shadowRoot}a=a||(document.activeElement&&document.activeElement.closest('a[href]'));return a&&(a.innerText.trim()||a.querySelector('img,svg,picture,video'))?a.href:''})()";
// Who asks for a new window.
struct Asker {
    // The address of the frame, or of the one around it when it is empty.
    source: String,
    // The number of the frame itself.
    id: u32,
    empty: bool,
}
unsafe fn asker(a: &ICoreWebView2NewWindowRequestedEventArgs) -> Option<Asker> {
    let mut info = a.cast::<ICoreWebView2NewWindowRequestedEventArgs3>().ok()?.OriginalSourceFrameInfo().ok()?;
    let mut first = None;
    for _ in 0..8 {
        let more = info.cast::<ICoreWebView2FrameInfo2>().ok()?;
        let (mut uri, mut id) = (PWSTR::null(), 0);
        info.Source(&mut uri).ok()?;
        more.FrameId(&mut id).ok()?;
        let source = take_pwstr(uri);
        let empty = first.is_some();
        let id = *first.get_or_insert(id);
        if allowed(&source) {
            return Some(Asker { source, id, empty });
        }
        info = more.ParentFrameInfo().ok()?;
    }
    None
}
// The page waits, and can answer nothing, until ViewZero has decided about its new window. The report of the
// click is on its way by then, so the decision follows a moment later.
type Held = (Popup, String, Rc<Shield>);
thread_local! { static HELD: RefCell<Vec<Held>> = const { RefCell::new(vec![]) }; }
unsafe extern "system" fn decide(win: HWND, _: u32, id: usize, _: u32) {
    KillTimer(win, id);
    for (mut popup, source, shield) in HELD.take() {
        if !shield.borrowed() {
            post(Event::Popup(popup));
        } else if blank(&popup.url) {
            popup.embed = Some(source);
            post(Event::Popup(popup));
        } else {
            refuse(&popup.args, &popup.deferral, &popup.url, &shield);
        }
    }
}
unsafe fn refuse(args: &ICoreWebView2NewWindowRequestedEventArgs, deferral: &ICoreWebView2Deferral, url: &str, shield: &Shield) {
    let _ = args.SetHandled(true);
    let _ = deferral.Complete();
    shield.note(url, "popup");
    PostMessageW(hwnd(), BLOCKED, 0, 0);
}
// Goes to the link under the mouse, because the page cancelled the click on it.
fn follow(web: &ICoreWebView2, shield: &Rc<Shield>) {
    let (target, shield) = (web.clone(), shield.clone());
    login::evaluate(web, "(document.querySelector('a[href]:hover')||{}).href||''", move |result| {
        let url = result.as_str().unwrap_or_default().to_owned();
        if torrent::magnet(&url) {
            torrent::offer(&url);
        } else if allowed(&url) && !crate::rules::copy_of(&shield.address(), &url) {
            shield.wanted.replace(url.clone());
            let _ = unsafe { target.Navigate(PCWSTR(wide(&url).as_ptr())) };
        }
    });
}
pub unsafe fn install(web: &ICoreWebView2, id: u64, shield: &Rc<Shield>) -> WinResult<()> {
    let mut token = 0;
    menu(web)?;
    reset_saved(&web.cast::<ICoreWebView2_13>()?.Profile()?);
    shield.frames(web)?;
    let shield = shield.clone();
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |web, a| {
            let (Some(web), Some(a)) = (web, a) else {
                return Ok(());
            };
            let mut user = windows::core::BOOL::default();
            a.IsUserInitiated(&mut user)?;
            let mut uri = PWSTR::null();
            a.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            if user.as_bool() && torrent::magnet(&url) {
                torrent::offer(&url);
                return a.SetHandled(true);
            }
            if user.as_bool() && outside::link(&url) {
                outside::offer(&web, &url, &shield.address(), true);
                return a.SetHandled(true);
            }
            let choice = permit::site(&shield.address())
                .map_or(permit::Choice::Default, |s| permit::choice(&s, "popups"));
            let free = choice == permit::Choice::Allow;
            if choice == permit::Choice::Block
                || !(user.as_bool() || free)
                || !(allowed(&url) || blank(&url) || crate::browser::local::local(&url) && crate::browser::local::local(&shield.address()))
            {
                return a.SetHandled(true);
            }
            let url = if url.is_empty() {
                "about:blank".into()
            } else {
                url
            };
            // "Open link in new tab" from the menu is a clear wish, so no rule applies to it.
            let chosen = CHOSEN.take().is_some_and(|t| t.elapsed().as_secs() < 2);
            let from = shield.address();
            if !chosen && !free && shield.enabled() {
                if lists::popup(&url, &from) {
                    shield.note(&url, "popup");
                    PostMessageW(hwnd(), BLOCKED, 0, 0);
                    return a.SetHandled(true);
                }
                shield.opened.set(Some(Instant::now()));
                if crate::rules::copy_of(&from, &url) {
                    shield.note(&url, "popup");
                    PostMessageW(hwnd(), BLOCKED, 0, 0);
                    follow(&web, &shield);
                    return a.SetHandled(true);
                }
            }
            let asker = asker(&a).filter(|_| !chosen && !free && shield.enabled());
            let deferral = a.GetDeferral()?;
            let held = |key: u16| GetAsyncKeyState(key as i32) < 0;
            let behind = held(VK_CONTROL) && !held(VK_SHIFT) && GetForegroundWindow() == hwnd();
            let mut popup = Popup { url, opener: id, behind, from, embed: None, args: a, deferral };
            let Some(asker) = asker.filter(|f| blank(&popup.url) || crate::rules::stranger(&popup.from, &f.source, &popup.url)) else {
                post(Event::Popup(popup));
                return Ok(());
            };
            if !shield.inside(asker.id) {
                HELD.with_borrow_mut(|h| h.push((popup, asker.source, shield.clone())));
                SetTimer(hwnd(), DECIDE, 60, Some(decide));
            } else if !asker.empty && crate::rules::same_site(&asker.source, &popup.from) {
                post(Event::Popup(popup));
            } else if blank(&popup.url) {
                popup.embed = Some(asker.source);
                post(Event::Popup(popup));
            } else {
                // The frame can answer again once its window is refused. A real link in it still opens.
                let _ = popup.args.SetHandled(true);
                let _ = popup.deferral.Complete();
                let page = shield.clone();
                shield.clone().ask(asker.id, HOVERED, move |link| {
                    if crate::rules::same_site(&link, &popup.url) {
                        post(Event::Open(popup.url));
                    } else {
                        page.note(&popup.url, "popup");
                        PostMessageW(hwnd(), BLOCKED, 0, 0);
                    }
                });
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            post(Event::CloseId(id));
            Ok(())
        })),
        &mut token,
    )?;
    web.add_DocumentTitleChanged(
        &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
            if let Some(w) = w {
                let mut title = PWSTR::null();
                w.DocumentTitle(&mut title)?;
                let title = take_pwstr(title);
                let mut uri = PWSTR::null();
                w.Source(&mut uri)?;
                store::title(&take_pwstr(uri), &title);
                post(Event::Title(id, title));
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_ContainsFullScreenElementChanged(
        &ContainsFullScreenElementChangedEventHandler::create(Box::new(|_, _| {
            PostMessageW(hwnd(), SCREEN_MODE, 0, 0);
            Ok(())
        })),
        &mut token,
    )?;
    web.add_ProcessFailed(
        &ProcessFailedEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            a.ProcessFailedKind(&mut kind)?;
            let engine = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            if engine {
                PostMessageW(hwnd(), ENGINE_LOST, 0, 0);
            }
            if engine || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                post(Event::Crashed(id));
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_PermissionRequested(
        &PermissionRequestedEventHandler::create(Box::new(|w, a| {
            let (Some(web), Some(a)) = (w, a) else {
                return Ok(());
            };
            if let Ok(a) = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                a.SetSavesInProfile(false)?;
            }
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            a.PermissionKind(&mut kind)?;
            let mut uri = PWSTR::null();
            a.Uri(&mut uri)?;
            let site = origin(&take_pwstr(uri));
            match site {
                Some(origin) if permit::answer(&origin, kind).is_none() => {
                    let deferral = a.GetDeferral()?;
                    PROMPTS.with_borrow_mut(|q| {
                        q.push(Prompt {
                            args: a,
                            deferral,
                            web,
                            origin,
                            kind: kind.0,
                        })
                    });
                    PostMessageW(hwnd(), PROMPT, 0, 0);
                    Ok(())
                }
                Some(origin) if permit::answer(&origin, kind) == Some(true) => {
                    a.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)
                }
                _ => a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY),
            }
        })),
        &mut token,
    )
}
pub fn explain(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => {
            "This site can't be found\nCheck the address for typing mistakes, or check your internet connection."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => {
            "You're offline\nCheck your network cable or Wi-Fi, then try again."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => {
            "This site took too long to answer\nIt may be busy or down. Try again in a moment."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
        | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS => {
            "This connection isn't private\nThe site could not prove its identity, so ViewZero did not open it."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => {
            "This page keeps redirecting\nClearing browsing data for the site may help."
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => {
            "This site didn't accept the connection\nIt may be down, or a firewall may be blocking it."
        }
        _ => "This page couldn't be opened\nTry again. If it keeps happening, the site may have a problem.",
    }
}
// Sites usually send their own page with an error. This covers those that send nothing.
pub fn refused(http: i32) -> &'static str {
    match http {
        404 | 410 => "This page doesn't exist\nThe site answered, but it has nothing at this address.",
        401 | 403 => "You don't have access to this page\nThe site refused the request.",
        500.. => "This site has a problem\nIts server reported an error. Try again later.",
        _ => "This page couldn't be opened\nThe site refused the request.",
    }
}
// The engine supplies back, forward, refresh, copy, spelling and link items for the spot
// that was clicked. ViewZero adds its own page items after them.
// ---- Right-click menu. The engine says what belongs in it, and ViewZero draws it.
#[derive(Clone)]
pub enum Pick {
    Tabs(Do),
    Reopen,
    Engine(i32),
    Tool(u32),
    Mark(marks::Do, String),
    // A message for the text field, with its two values.
    Text(usize, u32, usize, isize),
    More(Vec<Entry>),
}
#[derive(Clone)]
pub enum Entry {
    Line,
    Item {
        label: String,
        key: String,
        icon: u16,
        enabled: bool,
        pick: Pick,
    },
}
struct Context {
    entries: Vec<Entry>,
    at: POINT,
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}
fn icon(name: &str) -> u16 {
    match name {
        "back" => 0xe72b,
        "forward" => 0xe72a,
        "reload" => 0xe72c,
        "saveAs" | "saveImageAs" | "saveLinkAs" | "saveMediaAs" => 0xe74e,
        "print" => 0xe749,
        "cut" => 0xe8c6,
        "copy" | "copyImage" => 0xe8c8,
        "paste" | "pasteAndMatchStyle" => 0xe77f,
        "undo" => 0xe7a7,
        "redo" => 0xe7a6,
        "selectAll" => 0xe8b3,
        "openLinkInNewWindow" => 0xe8a7,
        "copyLinkLocation" | "copyImageLocation" | "copyVideoLocation" => 0xe71b,
        "inspectElement" => 0xec7a,
        _ => 0,
    }
}
unsafe fn entries(list: &ICoreWebView2ContextMenuItemCollection, top: bool) -> WinResult<Vec<Entry>> {
    let mut out = vec![];
    let mut n = 0;
    list.Count(&mut n)?;
    for i in 0..n {
        let item = list.GetValueAtIndex(i)?;
        let (mut name, mut label, mut key) = (PWSTR::null(), PWSTR::null(), PWSTR::null());
        item.Name(&mut name)?;
        item.Label(&mut label)?;
        item.ShortcutKeyDescription(&mut key)?;
        let (name, label, key) = (take_pwstr(name), take_pwstr(label), take_pwstr(key));
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
        item.Kind(&mut kind)?;
        // This submenu holds the engine maker's own tools.
        if name == "moreTools" {
            continue;
        }
        if name == "inspectElement" && top {
            page_tools(&mut out);
        }
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            out.push(Entry::Line);
            continue;
        }
        let (mut enabled, mut checked): (windows::core::BOOL, windows::core::BOOL) = Default::default();
        item.IsEnabled(&mut enabled)?;
        item.IsChecked(&mut checked)?;
        let pick = if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
            Pick::More(entries(&item.Children()?, false)?)
        } else {
            let mut id = 0;
            item.CommandId(&mut id)?;
            Pick::Engine(id)
        };
        out.push(Entry::Item {
            // ViewZero opens it in a tab.
            label: if name == "openLinkInNewWindow" {
                "Open link in new tab".into()
            } else {
                // "&" marks a letter for the keyboard, and "&&" is a real one.
                label.replace("&&", "\0").replace('&', "").replace('\0', "&")
            },
            key: if matches!(pick, Pick::More(_)) {
                "›".into()
            } else {
                key.replace(" arrow", "")
            },
            icon: if checked.as_bool() { 0xe73e } else { icon(&name) },
            enabled: enabled.as_bool(),
            pick,
        });
    }
    // No line at an end, and never two together.
    out.dedup_by(|a, b| matches!((a, b), (Entry::Line, Entry::Line)));
    if matches!(out.first(), Some(Entry::Line)) {
        out.remove(0);
    }
    if matches!(out.last(), Some(Entry::Line)) {
        out.pop();
    }
    Ok(out)
}
fn page_tools(out: &mut Vec<Entry>) {
    let url = actions::address();
    if !allowed(&url) {
        return;
    }
    let saved = !private() && store::contains("bookmarks", &url);
    let bookmark = if saved { "Remove bookmark" } else { "Bookmark this page" };
    let shown = reader::button() == Some(true);
    let changed = translate::state() != translate::State::Idle;
    let to = format!("Translate to {}", translate::name(&translate::mine()));
    for (label, key, icon, tool) in [
        (if shown { "Close reading mode" } else { "Reading mode" }, "F9", 0xe736, reader::READ),
        (if changed { "Show original" } else { to.as_str() }, "", 0xe8c1, TRANSLATE_NOW),
        (bookmark, "Ctrl+D", if saved { 0xe735 } else { 0xe734 }, 68),
        ("View page source", "Ctrl+U", 0xe943, VIEW_SOURCE),
        ("Open console", "Ctrl+Shift+J", 0xe756, CONSOLE),
    ] {
        if tool == 68 && private() {
            continue;
        }
        out.push(Entry::Item {
            label: label.into(),
            key: key.into(),
            icon,
            enabled: true,
            pick: Pick::Tool(tool),
        });
    }
}
unsafe fn menu(web: &ICoreWebView2) -> WinResult<()> {
    let mut token = 0;
    web.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(
        &ContextMenuRequestedEventHandler::create(Box::new(move |_, a| {
            let Some(args) = a else { return Ok(()) };
            let entries = entries(&args.MenuItems()?, true)?;
            if entries.is_empty() {
                return Ok(());
            }
            let mut at = windows::Win32::Foundation::POINT::default();
            args.Location(&mut at)?;
            let deferral = args.GetDeferral()?;
            args.SetHandled(true)?;
            close_menu(None);
            MENU.set(Some(Context {
                entries,
                at: POINT { x: at.x, y: at.y },
                args,
                deferral,
            }));
            PostMessageW(hwnd(), CONTEXT, 0, 0);
            Ok(())
        })),
        &mut token,
    )
}
pub fn open_menu() {
    let menu = MENU.with_borrow(|m| m.as_ref().map(|m| (m.entries.clone(), m.at)));
    if let Some((entries, mut at)) = menu {
        if !full() {
            at.x += px(strip::side());
            at.y += px(bar());
        }
        unsafe {
            ClientToScreen(hwnd(), &mut at);
        }
        panel::context(entries, at);
    }
}
// The menu of the address bar and of the search box on the start page.
pub unsafe fn text_menu(field: HWND, at: isize) {
    SetFocus(field);
    suggest::hide();
    let (mut from, mut to) = (0u32, 0u32);
    SendMessageW(field, 0xb0, &raw mut from as usize, &raw mut to as isize);
    let some = from != to;
    let any = GetWindowTextLengthW(field) > 0;
    let undo = SendMessageW(field, 0xc6, 0, 0) != 0;
    let paste = windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable(13) != 0;
    let item = |label: &str, icon: u16, key: &str, enabled: bool, m: u32, w: usize, l: isize| Entry::Item {
        label: label.into(),
        key: key.into(),
        icon,
        enabled,
        pick: Pick::Text(field as usize, m, w, l),
    };
    let list = vec![
        item("Undo", 0xe7a7, "Ctrl+Z", undo, WM_UNDO, 0, 0),
        Entry::Line,
        item("Cut", 0xe8c6, "Ctrl+X", some, WM_CUT, 0, 0),
        item("Copy", 0xe8c8, "Ctrl+C", some, WM_COPY, 0, 0),
        item("Paste", 0xe77f, "Ctrl+V", paste, WM_PASTE, 0, 0),
        item("Delete", 0xe74d, "Del", some, WM_CLEAR, 0, 0),
        Entry::Line,
        item("Select all", 0xe8b3, "Ctrl+A", any, 0xb1, 0, -1),
    ];
    // Opened with the keyboard, it has no place of its own.
    let mut p = POINT { x: at as i16 as i32, y: (at >> 16) as i16 as i32 };
    if at == -1 {
        let mut r = RECT::default();
        GetWindowRect(field, &mut r);
        p = POINT { x: r.left, y: r.bottom + px(6) };
    }
    panel::context(list, p);
}
// Every request needs an answer, or the page stays without a menu.
pub fn close_menu(command: Option<i32>) {
    let Some(m) = MENU.take() else { return };
    unsafe {
        if let Some(id) = command {
            CHOSEN.set(Some(Instant::now()));
            dock::expect();
            let _ = m.args.SetSelectedCommandId(id);
        }
        let _ = m.deferral.Complete();
    }
}
pub const VIEW_SOURCE: u32 = 21;
pub const CONSOLE: u32 = 22;
pub const TRANSLATE_NOW: u32 = 23;
pub fn view_source() {
    let url = actions::address();
    if allowed(&url) {
        dispatch(Event::ViewSource(url));
    }
}
// The engine opens its console only from the keyboard, so press its shortcut for the user.
pub fn console() {
    let Some(c) = actions::active() else { return };
    unsafe {
        // Never type into another program.
        if GetForegroundWindow() != hwnd() {
            return;
        }
        dock::expect();
        let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        let keys = [VK_CONTROL, VK_SHIFT, 0x4a];
        let press = |key: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    ..Default::default()
                },
            },
        };
        let mut list: Vec<INPUT> = keys.iter().map(|k| press(*k, false)).collect();
        list.extend(keys.iter().rev().map(|k| press(*k, true)));
        SendInput(
            list.len() as u32,
            list.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}
pub fn source_of(url: &str) -> Option<&str> {
    url.strip_prefix("view-source:").filter(|u| allowed(u))
}
pub fn blank(url: &str) -> bool {
    url.is_empty() || url == "about:blank"
}
pub fn shutdown() {
    actions::shutdown();
    end_notice();
    PROMPTS.take();
    UPGRADES.take();
    POPUPS.take();
    extension::close();
    extension::forget();
}
// "ViewZero.exe --open <address or file>" is how Windows hands over a link or a file.
pub fn requested() -> Option<String> {
    asked()?.ok()
}
// Err names a file that no browser can show.
pub fn asked() -> Option<std::result::Result<String, String>> {
    static ASKED: std::sync::OnceLock<Option<std::result::Result<String, String>>> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| crate::browser::local::wanted(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()))).clone()
}
const LINK: usize = 0x565a4c31;
pub unsafe fn hand_over() -> bool {
    let Some(url) = requested() else {
        return false;
    };
    let Some(win) = profiles::for_links() else {
        return false;
    };
    let data = COPYDATASTRUCT {
        dwData: LINK,
        cbData: url.len() as u32,
        lpData: url.as_ptr() as *mut _,
    };
    let mut taken = 0;
    SetForegroundWindow(win);
    SendMessageTimeoutW(
        win,
        WM_COPYDATA,
        0,
        &data as *const _ as isize,
        SMTO_ABORTIFHUNG,
        3000,
        &mut taken,
    ) != 0
        && taken == 1
}
pub unsafe fn receive(data: isize) -> isize {
    let d = &*(data as *const COPYDATASTRUCT);
    if d.dwData != LINK || d.lpData.is_null() || d.cbData > 8192 || private() {
        return 0;
    }
    let bytes = std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize);
    let Ok(url) = std::str::from_utf8(bytes) else {
        return 0;
    };
    if !opens(url) {
        return 0;
    }
    if IsIconic(hwnd()) != 0 {
        ShowWindow(hwnd(), SW_RESTORE);
    }
    post(Event::Open(url.into()));
    1
}
pub fn default_apps() {
    unsafe {
        ShellExecuteW(
            hwnd(),
            null(),
            windows::core::w!("ms-settings:defaultapps").0,
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_hosts() {
        for h in ["localhost", "192.168.1.1", "nas", "printer.local", "[::1]"] {
            assert!(local(h), "{h}");
        }
        for h in ["example.com", "1.2.3.4.example.com", "local.example.org"] {
            assert!(!local(h), "{h}");
        }
    }
    #[test]
    fn permission_origins() {
        assert_eq!(
            origin("https://meet.example.com:8443/room?x").as_deref(),
            Some("https://meet.example.com:8443")
        );
        assert!(origin("http://example.com/").is_none());
        assert!(origin("http://localhost:3000/").is_some());
    }
}
