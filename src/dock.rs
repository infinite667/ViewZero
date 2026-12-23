// Keeps the developer tools at the side of the page. The engine only opens them as a window of
// its own. That window loses its frame, belongs to ours and follows it, one for each tab.
use super::*;
use windows_sys::Win32::UI::Accessibility::*;
pub const HEAD: i32 = 32;
const EDGE: i32 = 6;
const LEAST: i32 = 300;
const FRAME: u32 = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
pub const LOOSE: u32 = 204;
pub const SHUT: u32 = 205;
struct Tools {
    tab: u64,
    win: HWND,
    style: isize,
}
thread_local! {
    static ALL: RefCell<Vec<Tools>> = const { RefCell::new(vec![]) };
    // Several windows share one engine, so only what this window asked for is taken.
    static ASKED: Cell<Option<(u64, Instant)>> = const { Cell::new(None) };
    static HOOK: Cell<(u32, HWINEVENTHOOK)> = const { Cell::new((0, null_mut())) };
    static FRONT: Cell<u64> = const { Cell::new(0) };
    static WIDE: Cell<i32> = const { Cell::new(0) };
    static DRAG: Cell<bool> = const { Cell::new(false) };
}
// Drawing asks for this too, so it must not look at the screen itself.
fn front() -> u64 {
    FRONT.get()
}
fn at_front() -> Option<HWND> {
    let id = front();
    ALL.with_borrow(|a| a.iter().find(|t| t.tab == id).map(|t| t.win))
}
// How wide the tools are now, with the edge to drag. Zero when they are not at the side.
pub fn width() -> i32 {
    if site::full() || at_front().is_none() {
        return 0;
    }
    if WIDE.get() == 0 {
        WIDE.set(store::number("tools_width").map_or(480, |n| n as i32));
    }
    WIDE.get().min(dimensions().0 - LEAST).max(LEAST)
}
// The next tools window belongs to the page in front.
pub fn expect() {
    let mut engine = 0;
    let Some(page) = actions::page() else { return };
    if !store::pref("tools_side") || unsafe { page.BrowserProcessId(&mut engine) }.is_err() {
        return;
    }
    ASKED.set(Some((front(), Instant::now())));
    let (old, hook) = HOOK.get();
    if old != engine {
        unsafe {
            if !hook.is_null() {
                UnhookWinEvent(hook);
            }
            // From "destroyed" to "renamed". It only listens to the engine.
            let hook = SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_NAMECHANGE,
                null_mut(),
                Some(event),
                engine,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            HOOK.set((engine, hook));
        }
    }
}
// The tools window may come at any moment.
pub fn expected() -> bool {
    ASKED.get().is_some_and(|a| a.1.elapsed().as_secs() < 8)
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, what: u32, win: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != 0 || win.is_null() {
        return;
    }
    let known = ALL.with_borrow(|a| a.iter().any(|t| t.win == win));
    if what == EVENT_OBJECT_DESTROY {
        if known {
            ALL.with_borrow_mut(|a| a.retain(|t| t.win != win));
            layout();
        }
    } else if !known && matches!(what, EVENT_OBJECT_SHOW | EVENT_OBJECT_NAMECHANGE) {
        take(win);
    }
}
unsafe fn take(win: HWND) {
    let Some((tab, _)) = ASKED.get().filter(|a| a.1.elapsed().as_secs() < 8) else { return };
    let mut name = [0u16; 64];
    let n = GetClassNameW(win, name.as_mut_ptr(), 64) as usize;
    if String::from_utf16_lossy(&name[..n]) != "Chrome_WidgetWin_1" {
        return;
    }
    let n = GetWindowTextW(win, name.as_mut_ptr(), 64) as usize;
    let style = GetWindowLongPtrW(win, GWL_STYLE);
    if !String::from_utf16_lossy(&name[..n]).starts_with("DevTools") || style as u32 & WS_CAPTION != WS_CAPTION {
        return;
    }
    ASKED.set(None);
    if IsZoomed(win) != 0 {
        ShowWindow(win, SW_SHOWNOACTIVATE);
    }
    let style = GetWindowLongPtrW(win, GWL_STYLE);
    ALL.with_borrow_mut(|a| a.push(Tools { tab, win, style }));
    SetWindowLongPtrW(win, GWL_STYLE, style & !(FRAME as isize) | WS_POPUP as isize);
    SetWindowLongPtrW(win, GWLP_HWNDPARENT, hwnd() as isize);
    layout();
}
// The engine draws a title bar and borders even without a frame. This is their size, as left,
// top, right and bottom around the part that is worth showing.
unsafe fn trim(win: HWND) -> [i32; 4] {
    let page = FindWindowExW(win, null_mut(), wide("Chrome_RenderWidgetHostHWND").as_ptr(), null());
    let (mut all, mut part) = (RECT::default(), RECT::default());
    if page.is_null() || GetWindowRect(win, &mut all) == 0 || GetWindowRect(page, &mut part) == 0 {
        return [px(7), px(31), px(7), px(7)];
    }
    let cut = [part.left - all.left, part.top - all.top, all.right - part.right, all.bottom - part.bottom];
    cut.map(|n| n.clamp(0, px(60)))
}
// Puts each one where it belongs, or out of sight.
pub fn place() {
    let w = dimensions().0;
    let wide = width();
    let (front, page) = (front(), !SCREEN.with_borrow(|s| s.home));
    let list: Vec<(u64, HWND)> = ALL.with_borrow(|a| a.iter().map(|t| (t.tab, t.win)).collect());
    for (tab, win) in list {
        unsafe {
            if tab != front || wide == 0 || !page {
                ShowWindowAsync(win, SW_HIDE);
                continue;
            }
            let mut at = POINT { x: px(w - wide + EDGE), y: px(bar() + HEAD) };
            let mut end = RECT::default();
            GetClientRect(hwnd(), &mut end);
            let (x, y) = (at.x, at.y);
            ClientToScreen(hwnd(), &mut at);
            let cut = trim(win);
            let (wide, high) = (end.right - x, (end.bottom - y).max(1));
            SetWindowRgn(win, CreateRectRgn(cut[0], cut[1], cut[0] + wide, cut[1] + high), 1);
            SetWindowPos(
                win,
                null_mut(),
                at.x - cut[0],
                at.y - cut[1],
                wide + cut[0] + cut[2],
                high + cut[1] + cut[3],
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}
pub fn tabs(open: &[u64], front: u64) {
    FRONT.set(front);
    let gone: Vec<HWND> =
        ALL.with_borrow(|a| a.iter().filter(|t| !open.contains(&t.tab)).map(|t| t.win).collect());
    for win in gone {
        unsafe { PostMessageW(win, WM_CLOSE, 0, 0) };
    }
}
pub fn shut() -> bool {
    let win = at_front();
    if let Some(win) = win {
        unsafe { PostMessageW(win, WM_CLOSE, 0, 0) };
    }
    win.is_some()
}
// F12 opens and closes them.
pub fn toggle() {
    if !shut() {
        expect();
        if let Some(page) = actions::page() {
            let _ = unsafe { page.OpenDevToolsWindow() };
        }
    }
}
// Gives the tools their own window back.
pub fn loose() {
    let id = front();
    let Some(t) = ALL.with_borrow_mut(|a| a.iter().position(|t| t.tab == id).map(|i| a.remove(i))) else {
        return;
    };
    unsafe {
        SetWindowRgn(t.win, null_mut(), 1);
        SetWindowLongPtrW(t.win, GWLP_HWNDPARENT, 0);
        SetWindowLongPtrW(t.win, GWL_STYLE, t.style | WS_VISIBLE as isize);
        let mut at = POINT { x: px(60), y: px(bar() + 30) };
        ClientToScreen(hwnd(), &mut at);
        let flags = SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
        SetWindowPos(t.win, null_mut(), at.x, at.y, px(900), px(600), flags);
    }
    layout();
}

// ---- The edge between the page and the tools
pub fn on_edge(x: i32, y: i32) -> bool {
    let wide = width();
    let left = px(dimensions().0 - wide);
    wide > 0 && y >= px(bar()) && x >= left && x < left + px(EDGE)
}
pub fn press(x: i32, y: i32) -> bool {
    let on = on_edge(x, y);
    if on {
        DRAG.set(true);
        unsafe { SetCapture(hwnd()) };
    }
    on
}
pub fn moved(x: i32) -> bool {
    if DRAG.get() {
        let w = dimensions().0;
        WIDE.set((w - x * 96 / SCALE.get()).clamp(LEAST, (w - LEAST).max(LEAST)));
        layout();
    }
    DRAG.get()
}
pub fn release() -> bool {
    let was = DRAG.replace(false);
    if was {
        unsafe { ReleaseCapture() };
        store::put("tools_width", WIDE.get() as i64);
    }
    was
}
impl Screen {
    pub(super) unsafe fn dock(&mut self, g: &Canvas, dc: HDC, w: i32, h: i32) {
        let wide = width();
        if wide == 0 || self.home {
            return;
        }
        let x = w - wide;
        g.panel(rect(x, bar(), wide, h - bar()), 0, PANEL);
        text(dc, rect(x + 16, bar(), wide - 90, HEAD), "Developer tools", 13, 600, 0xd6d2e1, false);
        self.button(g, rect(w - 70, bar() + 2, 30, 28), Action::Run(Utility(LOOSE)), 0xe8a7, 13);
        self.button(g, rect(w - 37, bar() + 2, 30, 28), Action::Run(Utility(SHUT)), 0xe711, 12);
    }
}
