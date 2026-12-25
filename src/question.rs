// The questions and messages of the browser, in its own style. They wait for an answer as the
// message box of Windows does, and leave the window behind them open.
use super::*;
use std::time::Instant;
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    // Enter agrees.
    Plain,
    // Enter refuses, because the answer opens something up.
    Careful,
    // Enter refuses, and the button is red.
    Danger,
}
struct Ask {
    title: String,
    body: String,
    // The first one agrees. A message has only that one.
    buttons: Vec<String>,
    kind: Kind,
    focus: usize,
    hover: Option<usize>,
    since: Instant,
    yes: bool,
}
// The last one is in front. A question can come up while another one waits.
thread_local! {static OPEN: RefCell<Vec<(HWND, Ask)>> = const { RefCell::new(vec![]) };}
const WIDTH: i32 = 420;
const PAD: i32 = 22;
const CLASS: windows::core::PCWSTR = windows::core::w!("ViewZeroQuestion");
pub fn init() {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: CLASS.0,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
}
pub fn open() -> bool {
    OPEN.with_borrow(|o| !o.is_empty())
}
pub fn tell(text: &str) {
    run(text, vec!["OK".into()], Kind::Plain, false);
}
pub fn ask(text: &str, yes: &str, no: &str, kind: Kind) -> bool {
    run(text, vec![yes.into(), no.into()], kind, false)
}
// A question that a page raised. It is under the address bar, where the site is named.
pub fn site(text: &str, yes: &str, no: &str, kind: Kind) -> bool {
    run(text, vec![yes.into(), no.into()], kind, true)
}
// The first paragraph is the question, and the rest explains it.
fn parts(text: &str) -> (String, String) {
    let (a, b) = text.split_once("\n\n").unwrap_or((text, ""));
    (a.trim().into(), b.trim().into())
}
fn run(text: &str, buttons: Vec<String>, kind: Kind, site: bool) -> bool {
    let (title, body) = parts(text);
    let last = buttons.len() - 1;
    let ask = Ask {
        title,
        body,
        buttons,
        kind,
        focus: if kind == Kind::Plain { 0 } else { last },
        hover: None,
        since: Instant::now(),
        yes: false,
    };
    unsafe {
        let main = hwnd();
        let owner = OPEN.with_borrow(|o| o.last().map(|x| x.0)).or_else(panel::front).unwrap_or(main);
        let h = {
            let dc = GetDC(null_mut());
            let h = height(dc, &ask);
            ReleaseDC(null_mut(), dc);
            h
        };
        let (w, h) = (px(WIDTH), px(h));
        let mut r = RECT::default();
        GetWindowRect(main, &mut r);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut info);
        let area = info.rcWork;
        // What a menu asks stays in the middle, over that menu.
        let (x, y) = if site || owner == main {
            let (left, width) = address_box(dimensions().0);
            let mut at = POINT { x: px(left + width / 2) - w / 2, y: px(bar() + 6) };
            ClientToScreen(main, &mut at);
            (at.x, at.y)
        } else {
            ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2)
        };
        let x = x.min(area.right - w).max(area.left);
        let y = y.min(area.bottom - h).max(area.top);
        // The name of the window is what a screen reader says.
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS.0,
            wide(text).as_ptr(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if win.is_null() {
            return false;
        }
        let mut smooth = false;
        for (attr, val) in [(20, 1u32), (34, rgb(0x484057)), (33, 2)] {
            smooth = DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4) == 0;
        }
        if !smooth {
            let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, px(23), px(23));
            if SetWindowRgn(win, region, 0) == 0 {
                DeleteObject(region);
            }
        }
        // Nothing behind it takes input until there is an answer.
        let off: Vec<HWND> = [main, owner].into_iter().filter(|w| IsWindowEnabled(*w) != 0).collect();
        OPEN.with_borrow_mut(|o| o.push((win, ask)));
        for w in &off {
            EnableWindow(*w, 0);
        }
        ShowWindow(win, SW_SHOW);
        SetFocus(win);
        let mut msg = MSG::default();
        while IsWindow(win) != 0 && !answered(win) {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let yes = OPEN.with_borrow_mut(|o| {
            let i = o.iter().position(|x| x.0 == win);
            i.is_some_and(|i| o.remove(i).1.yes)
        });
        // First the others, or Windows would bring another program to the front.
        for w in &off {
            EnableWindow(*w, 1);
        }
        if IsWindow(win) != 0 {
            let front = GetForegroundWindow() == win;
            DestroyWindow(win);
            if front && IsWindow(owner) != 0 {
                SetFocus(owner);
            }
        }
        yes
    }
}
thread_local! {static DONE: Cell<HWND> = const { Cell::new(null_mut()) };}
fn answered(win: HWND) -> bool {
    if DONE.get() != win {
        return false;
    }
    DONE.set(null_mut());
    true
}
fn answer(win: HWND, button: usize) {
    // A click or key that was meant for the page must not answer.
    if button == 0 && with(win, |a| a.buttons.len() > 1 && a.since.elapsed().as_millis() < 350).unwrap_or(true) {
        return;
    }
    with(win, |a| a.yes = button == 0);
    DONE.set(win);
}
fn with<T>(win: HWND, f: impl FnOnce(&mut Ask) -> T) -> Option<T> {
    OPEN.with_borrow_mut(|o| o.iter_mut().find(|x| x.0 == win).map(|x| f(&mut x.1)))
}
unsafe fn words(dc: HDC, y: i32, s: &str, look: (i32, i32, u32), draw: bool) -> i32 {
    if s.is_empty() {
        return 0;
    }
    let f = darkus::font(look.0, look.1);
    let old = SelectObject(dc, f);
    let mut text = wide(s);
    let mut r = rect(PAD, y, WIDTH - 2 * PAD, 0);
    // A long address breaks anywhere, so that no part of it is hidden.
    let flags = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL;
    DrawTextW(dc, text.as_mut_ptr(), -1, &mut r, flags | DT_CALCRECT);
    let h = (r.bottom - r.top) * 96 / SCALE.get() + 1;
    if draw {
        r.right = px(WIDTH - PAD);
        SetTextColor(dc, rgb(look.2));
        DrawTextW(dc, text.as_mut_ptr(), -1, &mut r, flags);
    }
    SelectObject(dc, old);
    DeleteObject(f);
    h
}
const TITLE: (i32, i32, u32) = (16, 700, 0xf7f5ff);
const BODY: (i32, i32, u32) = (13, 400, 0xbab5c9);
unsafe fn text_height(dc: HDC, a: &Ask, draw: bool) -> i32 {
    let mut y = PAD - 2;
    y += words(dc, y, &a.title, TITLE, draw);
    if !a.body.is_empty() {
        y += 10;
        y += words(dc, y, &a.body, BODY, draw);
    }
    y
}
unsafe fn height(dc: HDC, a: &Ask) -> i32 {
    text_height(dc, a, false) + 20 + 38 + PAD
}
// The buttons are at the right, and the one that agrees comes first.
fn button(count: usize, i: usize, h: i32) -> RECT {
    let w = 116;
    let left = WIDTH - PAD - (count - i) as i32 * (w + 10) + 10;
    rect(left, h - PAD - 38, w, 38)
}
unsafe fn paint(dc: HDC, a: &Ask, h: i32) {
    let g = darkus::Canvas::new(dc);
    g.panel(rect(0, 0, WIDTH, h + 1), 0, 0x14121b);
    text_height(dc, a, true);
    for (i, label) in a.buttons.iter().enumerate() {
        let r = button(a.buttons.len(), i, h);
        let hot = a.hover == Some(i);
        if a.focus == i {
            let e = px(2);
            g.panel(RECT { left: r.left - e, top: r.top - e, right: r.right + e, bottom: r.bottom + e }, 11, 0xd9d2ea);
            let e = px(1).max(1);
            g.panel(RECT { left: r.left - e, top: r.top - e, right: r.right + e, bottom: r.bottom + e }, 10, 0x14121b);
        }
        let color = match (i, a.kind, hot) {
            (0, Kind::Danger, false) => 0xb3364a,
            (0, Kind::Danger, true) => 0xc9465b,
            (0, _, false) => tone(),
            (_, _, true) => 0x514561,
            _ => 0x353043,
        };
        g.panel(r, 9, color);
        darkus::text(dc, r, label, 13, 600, 0xf7f5ff, true);
    }
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    let size = || {
        let mut r = RECT::default();
        GetClientRect(win, &mut r);
        (r.right, r.bottom)
    };
    match m {
        WM_ERASEBKGND => return 1,
        WM_CLOSE => {
            // Closing a message or a question is never a yes.
            let last = with(win, |a| a.buttons.len() - 1).unwrap_or(0);
            answer(win, last);
        }
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
            let h = size().1 * 96 / SCALE.get();
            let hot = with(win, |a| {
                let n = a.buttons.len();
                let hot = (0..n).find(|i| {
                    let r = button(n, *i, h);
                    x >= r.left && x < r.right && y >= r.top && y < r.bottom
                });
                let changed = a.hover != hot;
                a.hover = hot;
                (hot, changed)
            });
            let Some((hot, changed)) = hot else { return 0 };
            if hot.is_some() {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            }
            if changed {
                InvalidateRect(win, null(), 0);
            }
            if let (WM_LBUTTONUP, Some(i)) = (m, hot) {
                answer(win, i);
            }
        }
        WM_KEYDOWN => match w {
            27 => {
                SendMessageW(win, WM_CLOSE, 0, 0);
            }
            13 | 32 => {
                // A key that is held down since before the question does not count.
                if l & (1 << 30) == 0 {
                    let i = with(win, |a| a.focus).unwrap_or(0);
                    answer(win, i);
                }
            }
            9 | 37 | 39 => {
                with(win, |a| a.focus = (a.focus + 1) % a.buttons.len());
                InvalidateRect(win, null(), 0);
            }
            _ => {}
        },
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(win, &mut ps);
            let (w, h) = size();
            let mem = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, w, h);
            let old = SelectObject(mem, bitmap);
            SetBkMode(mem, TRANSPARENT as i32);
            with(win, |a| paint(mem, a, h * 96 / SCALE.get()));
            BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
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
    fn splits_the_question_from_its_explanation() {
        assert_eq!(parts("Delete it?\n\nThis cannot be undone."), ("Delete it?".into(), "This cannot be undone.".into()));
        assert_eq!(parts("Saved:\nC:\\x"), ("Saved:\nC:\\x".into(), String::new()));
    }
}
