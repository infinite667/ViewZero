// Find in page: the bar with the words, the count and the arrows. The engine searches and marks.
use super::*;
use darkus::{accent, font, rect, rgb, Canvas};
pub const OPEN: u32 = 211;
pub const NEXT: u32 = 212;
pub const PREVIOUS: u32 = 213;
const WIDTH: i32 = 386;
const HIGH: i32 = 48;
const COUNT: i32 = 84;
const BACK: u32 = 0x16141c;

struct Bar {
    win: HWND,
    edit: HWND,
    font: HFONT,
    // The tab that is searched.
    tab: u64,
    web: ICoreWebView2,
    find: ICoreWebView2Find,
    // What takes back the three listeners.
    tokens: [i64; 3],
    // Which match is lit, counted from 1, and how many there are.
    at: i32,
    count: i32,
    searched: bool,
    hover: Option<usize>,
}
thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    // The next search starts with these words, as in other browsers.
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
}

fn searcher(web: &ICoreWebView2) -> Option<ICoreWebView2Find> {
    unsafe { web.cast::<ICoreWebView2_28>().ok()?.Find().ok() }
}
// An older engine cannot search for ViewZero. There its own box opens as before.
pub fn able() -> bool {
    SCREEN.with_borrow(|s| !s.home && s.err.is_none()) && actions::page().is_some_and(|w| searcher(&w).is_some())
}
pub fn field() -> HWND {
    BAR.with_borrow(|b| b.as_ref().map_or(null_mut(), |b| b.edit))
}
fn window() -> HWND {
    BAR.with_borrow(|b| b.as_ref().map_or(null_mut(), |b| b.win))
}
pub fn tool(key: u32) {
    match key {
        OPEN => unsafe { open() },
        _ => step(key == PREVIOUS),
    }
}
unsafe fn open() {
    if BAR.with_borrow(|b| b.is_none()) && !create() {
        return;
    }
    let edit = field();
    SetFocus(edit);
    SendMessageW(edit, 0xb1, 0, -1);
}
unsafe fn create() -> bool {
    let Some(web) = actions::page() else { return false };
    let Some(find) = searcher(&web) else { return false };
    let class = windows::core::w!("ViewZeroFind").0;
    let module = GetModuleHandleW(null());
    // Registering it a second time fails, which is fine.
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hInstance: module,
        lpszClassName: class,
        ..Default::default()
    });
    let title = wide("Find in page");
    let win = CreateWindowExW(WS_EX_TOOLWINDOW, class, title.as_ptr(), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, hwnd(), null_mut(), module, null());
    if win.is_null() {
        return false;
    }
    for (attr, val) in [(20, 1u32), (34, rgb(0x484057)), (33, 2)] {
        DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4);
    }
    let style = WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32;
    let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), style, 0, 0, 10, 10, win, null_mut(), module, null());
    SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    SendMessageW(edit, 0xc5, 500, 0);
    let mut tokens = [0; 3];
    let _ = find.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(|_, _| { count(); Ok(()) })), &mut tokens[0]);
    let _ = find.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(|_, _| { count(); Ok(()) })), &mut tokens[1]);
    // Another page, but not another place on the same one.
    let _ = web.add_ContentLoading(
        &ContentLoadingEventHandler::create(Box::new(move |_, _| {
            PostMessageW(win as HWND, WM_CLOSE, 0, 0);
            Ok(())
        })),
        &mut tokens[2],
    );
    let tab = SCREEN.with_borrow(|s| s.page);
    BAR.with_borrow_mut(|b| {
        *b = Some(Bar { win, edit, font: null_mut(), tab, web, find, tokens, at: 0, count: 0, searched: false, hover: None })
    });
    place();
    ShowWindow(win, SW_SHOW);
    let last = LAST.with_borrow(Clone::clone);
    if !last.is_empty() {
        // This also starts the search, through EN_CHANGE.
        SetWindowTextW(edit, wide(&last).as_ptr());
    }
    true
}
// Follows the window. The scaling can be another one than before.
pub fn place() {
    let (win, edit) = (window(), field());
    if win.is_null() {
        return;
    }
    unsafe {
        let right = dimensions().0 - dock::width() - 22;
        let mut at = POINT { x: px((right - WIDTH).max(strip::side() + 6)), y: px(if site::full() { 8 } else { bar() + 8 }) };
        ClientToScreen(hwnd(), &mut at);
        let mut old = RECT::default();
        GetClientRect(win, &mut old);
        SetWindowPos(win, null_mut(), at.x, at.y, px(WIDTH), px(HIGH), SWP_NOACTIVATE | SWP_NOZORDER);
        if old.right == px(WIDTH) {
            return;
        }
        MoveWindow(edit, px(20), px(14), px(WIDTH - 20 - COUNT - 116), px(21), 1);
        let f = font(14, 400);
        SendMessageW(edit, WM_SETFONT, f as usize, 1);
        // No margins, so the hint and the words begin at the same place.
        SendMessageW(edit, 0xd3, 3, 0);
        let old = BAR.with_borrow_mut(|b| b.as_mut().map(|b| std::mem::replace(&mut b.font, f)));
        DeleteObject(old.unwrap_or(null_mut()));
        InvalidateRect(win, null(), 0);
    }
}
// Another tab, or the start page, is in front.
pub fn page(tab: u64, home: bool) {
    if BAR.with_borrow(|b| b.as_ref().is_some_and(|b| home || b.tab != tab)) {
        close();
    }
}
pub fn close() {
    let Some(b) = BAR.take() else { return };
    unsafe {
        let _ = b.find.Stop();
        let _ = b.find.remove_MatchCountChanged(b.tokens[0]);
        let _ = b.find.remove_ActiveMatchIndexChanged(b.tokens[1]);
        let _ = b.web.remove_ContentLoading(b.tokens[2]);
        let focus = GetFocus();
        let back = focus == b.edit || focus == b.win;
        if back {
            SetFocus(hwnd());
        }
        DestroyWindow(b.win);
        DeleteObject(b.font);
        if let Some(c) = SCREEN.with_borrow(|s| s.controller.clone()).filter(|_| back) {
            let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
}
// Reads the numbers again. The engine tells about both, and never at the same time.
fn count() {
    let Some(find) = BAR.with_borrow(|b| b.as_ref().map(|b| b.find.clone())) else { return };
    let (mut at, mut count) = (0, 0);
    unsafe {
        let _ = find.ActiveMatchIndex(&mut at);
        let _ = find.MatchCount(&mut count);
    }
    BAR.with_borrow_mut(|b| {
        if let Some(b) = b {
            (b.at, b.count) = (at.max(0), count.max(0));
        }
    });
    refresh();
}
fn refresh() {
    unsafe { InvalidateRect(window(), null(), 0) };
}
fn search() {
    let Some((edit, web, find)) = BAR.with_borrow(|b| b.as_ref().map(|b| (b.edit, b.web.clone(), b.find.clone()))) else { return };
    let words = unsafe { suggest::content(edit) };
    LAST.with_borrow_mut(|l| *l = words.clone());
    BAR.with_borrow_mut(|b| {
        if let Some(b) = b {
            (b.at, b.count, b.searched) = (0, 0, false);
        }
    });
    refresh();
    let _ = (|| -> WinResult<()> {
        unsafe {
            find.Stop()?;
            if words.is_empty() {
                return Ok(());
            }
            let o = web.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
            o.SetFindTerm(PCWSTR(wide(&words).as_ptr()))?;
            o.SetSuppressDefaultFindDialog(true)?;
            o.SetShouldHighlightAllMatches(true)?;
            let done = FindStartCompletedHandler::create(Box::new(move |_| {
                // The person may have typed on while the engine searched.
                if LAST.with_borrow(|l| *l == words) {
                    BAR.with_borrow_mut(|b| {
                        if let Some(b) = b {
                            b.searched = true;
                        }
                    });
                    count();
                }
                Ok(())
            }));
            find.Start(&o, &done)
        }
    })();
}
fn step(back: bool) {
    let Some((find, any)) = BAR.with_borrow(|b| b.as_ref().map(|b| (b.find.clone(), b.count > 0))) else {
        // F3 without a bar opens it with the last words.
        return unsafe { open() };
    };
    if any {
        unsafe {
            let _ = if back { find.FindPrevious() } else { find.FindNext() };
        }
    }
}
// Returns true when the key was for the bar.
pub fn key(win: HWND, key: u32) -> bool {
    if win.is_null() || (win != field() && win != window()) {
        return false;
    }
    unsafe {
        match key {
            13 => step(GetKeyState(16) < 0),
            27 => close(),
            65 if GetKeyState(17) < 0 && GetKeyState(18) >= 0 => {
                SendMessageW(field(), 0xb1, 0, -1);
            }
            _ => return false,
        }
    }
    true
}
fn label(searched: bool, at: i32, count: i32) -> String {
    match count {
        0 if searched => "No matches".into(),
        0 => String::new(),
        _ => format!("{} of {count}", at.max(1)),
    }
}
// Previous, next and close, from the left.
fn button(i: usize) -> RECT {
    rect(WIDTH - 108 + i as i32 * 34, 9, 30, 30)
}
unsafe fn paint(b: &Bar, dc: HDC) {
    let g = Canvas::new(dc);
    g.panel(rect(0, 0, WIDTH + 2, HIGH + 2), 0, BACK);
    if GetFocus() == b.edit {
        g.panel(rect(7, 7, WIDTH - 122, 34), 10, accent());
    }
    g.panel(rect(8, 8, WIDTH - 124, 32), 9, ADDRESS);
    let none = b.searched && b.count == 0;
    let r = rect(WIDTH - 116 - COUNT, 8, COUNT - 10, 32);
    let mut words = wide(&label(b.searched, b.at, b.count));
    let f = font(12, 400);
    let old = SelectObject(dc, f);
    SetTextColor(dc, rgb(if none { 0xff8b9b } else { 0xa39eaf }));
    DrawTextW(dc, words.as_mut_ptr(), -1, &mut { r }, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(f);
    for (i, icon) in [0xe70e, 0xe70d, 0xe711].into_iter().enumerate() {
        let off = i < 2 && b.count == 0;
        if b.hover == Some(i) && !off {
            g.panel(button(i), 8, 0x353043);
        }
        g.glyph(button(i), icon, 11, if off { 0x5d576b } else { 0xe4dff0 });
    }
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_CLOSE => close(),
        WM_ERASEBKGND => return 1,
        WM_COMMAND if w >> 16 == 0x300 => search(),
        WM_CTLCOLOREDIT => {
            let (dc, color) = (w as HDC, rgb(ADDRESS));
            SetTextColor(dc, rgb(0xf8f6ff));
            SetBkColor(dc, color);
            SetDCBrushColor(dc, color);
            return GetStockObject(DC_BRUSH) as isize;
        }
        // 0x02a3: the mouse left the window.
        WM_MOUSEMOVE | WM_LBUTTONUP | 0x02a3 => {
            let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
            let inside = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            let hit = (m != 0x02a3).then(|| (0..3).find(|i| inside(button(*i)))).flatten();
            if m == WM_LBUTTONUP {
                match hit {
                    Some(2) => close(),
                    Some(i) => step(i == 0),
                    None => {}
                }
                // The keyboard stays in the field.
                SetFocus(field());
                return 0;
            }
            let changed = BAR.with_borrow_mut(|b| b.as_mut().is_some_and(|b| std::mem::replace(&mut b.hover, hit) != hit));
            if changed {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: win, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                refresh();
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(win, &mut ps);
            let (wide, high) = (px(WIDTH), px(HIGH));
            let mem = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, wide, high);
            let old = SelectObject(mem, bitmap);
            SetBkMode(mem, TRANSPARENT as i32);
            BAR.with_borrow(|b| {
                if let Some(b) = b {
                    paint(b, mem);
                }
            });
            BitBlt(dc, 0, 0, wide, high, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bitmap);
            DeleteDC(mem);
            EndPaint(win, &ps);
        }
        _ => return DefWindowProcW(win, m, w, l),
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_what_was_found() {
        assert_eq!(label(false, 0, 0), "");
        assert_eq!(label(true, 0, 0), "No matches");
        assert_eq!(label(true, 0, 4), "1 of 4");
        assert_eq!(label(false, 3, 12), "3 of 12");
    }
}
