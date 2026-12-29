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
const RADIUS: i32 = 16;
// The room for the shadow around it.
pub const EDGE: i32 = 18;
const BACK: u32 = 0x14121b;
const CLASS: windows::core::PCWSTR = windows::core::w!("ViewZeroQuestion");
pub const NOTICE: windows::core::PCWSTR = windows::core::w!("ViewZeroNotice");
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
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), lpszClassName: NOTICE.0, ..class });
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
            let mut at = POINT { x: px(left + width / 2) - w / 2, y: px(line() + 52) };
            ClientToScreen(main, &mut at);
            (at.x, at.y)
        } else {
            ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2)
        };
        let x = x.min(area.right - w).max(area.left);
        let y = y.min(area.bottom - h).max(area.top);
        // The name of the window is what a screen reader says.
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS.0,
            wide(text).as_ptr(),
            WS_POPUP,
            x - px(EDGE),
            y - px(EDGE),
            w + 2 * px(EDGE),
            h + 2 * px(EDGE),
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if win.is_null() {
            return false;
        }
        // It draws its own corners and border.
        for (attr, val) in [(33, 1u32), (34, 0xfffffffe)] {
            DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4);
        }
        // Nothing behind it takes input until there is an answer.
        let off: Vec<HWND> = [main, owner].into_iter().filter(|w| IsWindowEnabled(*w) != 0).collect();
        OPEN.with_borrow_mut(|o| o.push((win, ask)));
        for w in &off {
            EnableWindow(*w, 0);
        }
        draw(win);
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
    g.panel(rect(0, 0, WIDTH, h + 1), 0, BACK);
    text_height(dc, a, true);
    for (i, label) in a.buttons.iter().enumerate() {
        let r = button(a.buttons.len(), i, h);
        let hot = a.hover == Some(i);
        if a.focus == i {
            let e = px(2);
            g.panel(RECT { left: r.left - e, top: r.top - e, right: r.right + e, bottom: r.bottom + e }, 14, 0xd9d2ea);
            let e = px(1).max(1);
            g.panel(RECT { left: r.left - e, top: r.top - e, right: r.right + e, bottom: r.bottom + e }, 13, 0x14121b);
        }
        let color = match (i, a.kind, hot) {
            (0, Kind::Danger, false) => 0xb3364a,
            (0, Kind::Danger, true) => 0xc9465b,
            (0, _, false) => tone(),
            (_, _, true) => 0x514561,
            _ => 0x353043,
        };
        g.panel(r, 12, color);
        darkus::text(dc, r, label, 13, 600, 0xf7f5ff, true);
    }
}
unsafe fn size(win: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(win, &mut r);
    (r.right - 2 * px(EDGE), r.bottom - 2 * px(EDGE))
}
// A picture in memory whose dots can be read and written, from the top down.
unsafe fn picture(w: i32, h: i32) -> (HDC, HBITMAP, HGDIOBJ, *mut u32) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let (dc, mut dots) = (CreateCompatibleDC(null_mut()), null_mut());
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut dots, null_mut(), 0);
    let old = SelectObject(dc, bitmap);
    (dc, bitmap, old, dots.cast())
}
// How far a dot is outside a rounded box around the middle. Negative is inside.
fn outside(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let (x, y) = (x.abs() - w / 2. + radius, y.abs() - h / 2. + radius);
    x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - radius
}
// The color of a dot with its transparency, already multiplied as Windows wants it.
fn dot(color: u32, away: f32, line: f32, edge: f32) -> u32 {
    let shade = if away < edge { 0.38 * (1. - away.max(0.) / edge).powi(2) } else { 0. };
    let solid = (0.5 - away).clamp(0., 1.);
    let border = solid * (away + line + 0.5).clamp(0., 1.);
    let mut out = ((solid + shade * (1. - solid)) * 255. + 0.5) as u32;
    out <<= 24;
    for shift in [16, 8, 0] {
        let part = |c: u32| (c >> shift & 255) as f32;
        out |= ((part(color) * (solid - border) + part(0x484057) * border + 0.5) as u32) << shift;
    }
    out
}
unsafe fn draw(win: HWND) {
    card(win, |dc, h| {
        with(win, |a| paint(dc, a, h));
    });
}
const LINE: (i32, i32, u32) = (14, 600, 0xf7f5ff);
// The size of a notice with this text, in real dots and without the shadow.
pub unsafe fn notice_size(text: &str, most: i32) -> (i32, i32) {
    let dc = GetDC(null_mut());
    let f = darkus::font(LINE.0, LINE.1);
    let old = SelectObject(dc, f);
    let mut r = RECT::default();
    DrawTextW(dc, wide(text).as_mut_ptr(), -1, &mut r, DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT);
    SelectObject(dc, old);
    DeleteObject(f);
    ReleaseDC(null_mut(), dc);
    ((r.right + 2 * px(28)).min(most), px(48))
}
// A short message in the same style, without buttons.
pub unsafe fn notice(win: HWND, text: &str) {
    let w = size(win).0;
    card(win, |dc, h| {
        let g = darkus::Canvas::new(dc);
        g.panel(RECT { left: 0, top: 0, right: w, bottom: px(h + 1) }, 0, BACK);
        let f = darkus::font(LINE.0, LINE.1);
        let old = SelectObject(dc, f);
        let mut r = RECT { left: px(14), top: 0, right: w - px(14), bottom: px(h) };
        SetTextColor(dc, rgb(LINE.2));
        DrawTextW(dc, wide(text).as_mut_ptr(), -1, &mut r, DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        DeleteObject(f);
    });
}
// Puts a drawing on a window with smooth corners, a border and a shadow.
unsafe fn card(win: HWND, paint: impl FnOnce(HDC, i32)) {
    let (w, h) = size(win);
    let edge = px(EDGE);
    let (wide, high) = (w + 2 * edge, h + 2 * edge);
    let (card, card_map, card_old, from) = picture(w, h);
    let (all, all_map, all_old, to) = picture(wide, high);
    if !from.is_null() && !to.is_null() {
        SetBkMode(card, TRANSPARENT as i32);
        paint(card, h * 96 / SCALE.get());
        GdiFlush();
        for y in 0..high {
            for x in 0..wide {
                let away = outside(
                    x as f32 + 0.5 - wide as f32 / 2.,
                    y as f32 + 0.5 - high as f32 / 2.,
                    w as f32,
                    h as f32,
                    px(RADIUS) as f32,
                );
                let (cx, cy) = (x - edge, y - edge);
                let color = if cx >= 0 && cy >= 0 && cx < w && cy < h { *from.add((cy * w + cx) as usize) } else { 0 };
                *to.add((y * wide + x) as usize) = dot(color, away, px(1).max(1) as f32, edge as f32);
            }
        }
        let size = SIZE { cx: wide, cy: high };
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        UpdateLayeredWindow(win, null_mut(), null(), &size, all, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
    }
    for (dc, map, old) in [(card, card_map, card_old), (all, all_map, all_old)] {
        SelectObject(dc, old);
        DeleteObject(map);
        DeleteDC(dc);
    }
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_ERASEBKGND => return 1,
        WM_CLOSE => {
            // Closing a message or a question is never a yes.
            let last = with(win, |a| a.buttons.len() - 1).unwrap_or(0);
            answer(win, last);
        }
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let (x, y) = (l as i16 as i32 - px(EDGE), (l >> 16) as i16 as i32 - px(EDGE));
            let h = size(win).1 * 96 / SCALE.get();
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
                draw(win);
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
                draw(win);
            }
            _ => {}
        },
        _ => return DefWindowProcW(win, m, w, l),
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_are_smooth() {
        let at = |x, y| outside(x, y, 100., 60., 16.);
        assert_eq!(at(0., 0.), -30.);
        assert_eq!((at(50., 0.), at(0., 34.)), (0., 4.));
        assert!(at(50., 30.) > 6.);
        // Solid inside, partly clear on the edge, nothing beyond the shadow.
        assert_eq!(dot(0x14121b, -9., 1., 18.), 0xff14121b);
        assert!((1..255).contains(&(dot(0x14121b, 0.2, 1., 18.) >> 24)));
        assert_eq!(dot(0, 18., 1., 18.), 0);
    }
    #[test]
    fn splits_the_question_from_its_explanation() {
        assert_eq!(parts("Delete it?\n\nThis cannot be undone."), ("Delete it?".into(), "This cannot be undone.".into()));
        assert_eq!(parts("Saved:\nC:\\x"), ("Saved:\nC:\\x".into(), String::new()));
    }
}
