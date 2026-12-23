// The window at the start that asks which profile to open. It runs before anything of a
// profile is read, so it uses colours of its own and no settings.
use super::*;
use profiles::Me;
const W: i32 = 760;
const H: i32 = 500;
const BASE: u32 = 0x14121b;
const WHITE: u32 = 0xf7f5ff;
const MUTED: u32 = 0xbab5c9;
const CARD: (i32, i32) = (156, 158);
const GAP: i32 = 14;
const TOP: i32 = 128;
// The bar with the two buttons.
const FOOT: i32 = 78;
#[derive(Clone, Copy, PartialEq)]
enum Do {
    Open(u32),
    Guest,
    New,
    Color(usize),
    Create,
    Back,
    Close,
}
#[derive(Default)]
struct Picker {
    all: Option<profiles::All>,
    hits: Vec<(RECT, Do)>,
    // Where the arrow keys are.
    at: Option<usize>,
    scroll: i32,
    max: i32,
    // The form for a new profile, and its colour.
    form: Option<usize>,
    edit: HWND,
    chosen: Option<Me>,
    done: bool,
}
thread_local! {static UI: RefCell<Picker> = RefCell::default();}
const CLASS: windows::core::PCWSTR = windows::core::w!("ViewZeroStart");
pub fn run() -> Option<Me> {
    unsafe {
        let module = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hInstance: module,
            hIcon: LoadIconW(module, 1usize as *const u16),
            lpszClassName: CLASS.0,
            ..Default::default()
        });
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY), &mut info);
        let area = info.rcWork;
        let (w, h) = (px(W).min(area.right - area.left), px(H).min(area.bottom - area.top));
        UI.with_borrow_mut(|s| s.all = Some(profiles::all()));
        // The name of the window is what a screen reader says.
        let win = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS.0,
            windows::core::w!("ViewZero - choose a profile").0,
            WS_POPUP | WS_CLIPCHILDREN | WS_MINIMIZEBOX | WS_SYSMENU,
            (area.left + area.right - w) / 2,
            (area.top + area.bottom - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if win.is_null() {
            // Better the profile of last time than no browser.
            return Some(Me::One(profiles::all().last));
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
        // The one of last time is ready for Enter.
        UI.with_borrow_mut(|s| {
            let all = s.all.as_ref().unwrap();
            s.at = all.list.iter().position(|p| p.id == all.last);
        });
        ShowWindow(win, SW_SHOW);
        SetForegroundWindow(win);
        SetFocus(win);
        let mut msg = MSG::default();
        while !UI.with_borrow(|s| s.done) && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && keys(win, msg.wParam as i32) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UI.with_borrow_mut(|s| s.done = true);
        DestroyWindow(win);
        UI.take().chosen
    }
}
// Cards first, then the guest and the new profile.
fn targets(s: &Picker) -> Vec<Do> {
    let list = s.all.as_ref().map_or(&[][..], |a| &a.list);
    list.iter().map(|p| Do::Open(p.id)).chain([Do::Guest, Do::New]).collect()
}
unsafe fn keys(win: HWND, key: i32) -> bool {
    let form = UI.with_borrow(|s| s.form.is_some());
    match (key, form) {
        (27, true) => act(win, Do::Back),
        (27, false) => act(win, Do::Close),
        (13, true) => act(win, Do::Create),
        (13 | 32, false) => {
            if let Some(d) = UI.with_borrow(|s| s.at.and_then(|i| targets(s).get(i).copied())) {
                act(win, d);
            }
        }
        (9 | 37..=40, false) => {
            let back = GetKeyState(16) < 0;
            UI.with_borrow_mut(|s| {
                let n = targets(s).len() as i32;
                let row = columns(s) as i32;
                let step = match key {
                    9 if back => -1,
                    9 | 39 => 1,
                    37 => -1,
                    40 => row,
                    _ => -row,
                };
                let at = s.at.map_or(0, |i| (i as i32 + step).clamp(0, n - 1));
                s.at = Some(at as usize);
                // Keep the card in view.
                if at < n - 2 {
                    let y = at / row * (CARD.1 + GAP);
                    let room = H - TOP - FOOT;
                    s.scroll = s.scroll.clamp((y + CARD.1 + 6 - room).max(0), y.max(0));
                }
            });
            InvalidateRect(win, null(), 0);
        }
        _ => return false,
    }
    true
}
fn columns(s: &Picker) -> usize {
    s.all.as_ref().map_or(1, |a| a.list.len()).clamp(1, 4)
}
unsafe fn act(win: HWND, what: Do) {
    let finish = |me: Option<Me>| UI.with_borrow_mut(|s| (s.chosen, s.done) = (me, true));
    match what {
        Do::Open(id) => finish(Some(Me::One(id))),
        Do::Guest => finish(Some(Me::Guest)),
        Do::Close => finish(None),
        Do::New => {
            let (color, name, full) = UI.with_borrow(|s| {
                let all = s.all.as_ref().unwrap();
                (profiles::free_color(all), profiles::suggested(all), all.list.len() >= profiles::MOST)
            });
            if full {
                return;
            }
            let edit = CreateWindowExW(
                0,
                windows::core::w!("EDIT").0,
                wide(&name).as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                px(W / 2 - 165),
                px(250),
                px(330),
                px(23),
                win,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            thread_local! {static FONT: Cell<HFONT> = const { Cell::new(null_mut()) };}
            if FONT.get().is_null() {
                FONT.set(font(16, 400));
            }
            SendMessageW(edit, WM_SETFONT, FONT.get() as usize, 1);
            SendMessageW(edit, 0xc5, profiles::LONGEST, 0);
            SendMessageW(edit, 0xb1, 0, -1);
            SetFocus(edit);
            UI.with_borrow_mut(|s| (s.form, s.edit) = (Some(color), edit));
        }
        Do::Color(c) => UI.with_borrow_mut(|s| s.form = Some(c)),
        Do::Back => {
            let edit = UI.with_borrow_mut(|s| {
                s.form = None;
                std::mem::replace(&mut s.edit, null_mut())
            });
            DestroyWindow(edit);
            SetFocus(win);
        }
        Do::Create => {
            let (edit, color) = UI.with_borrow(|s| (s.edit, s.form.unwrap_or(0)));
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), 128);
            if let Some(id) = profiles::create(&String::from_utf16_lossy(&buf[..n.max(0) as usize]), color) {
                finish(Some(Me::One(id)));
            }
        }
    }
    InvalidateRect(win, null(), 0);
}
impl Picker {
    fn hit(&mut self, r: RECT, d: Do) -> bool {
        let hot = self.at.and_then(|i| targets(self).get(i).copied()) == Some(d) && self.form.is_none();
        self.hits.push((r, d));
        hot
    }
}
// A round picture with the first letter of the name.
pub unsafe fn face(g: &Canvas, dc: HDC, x: i32, y: i32, size: i32, p: &profiles::Profile) {
    let r = rect(x, y, size, size);
    g.gradient(r, size / 2, THEMES[p.color].1, THEMES[p.color].2);
    text(dc, r, &profiles::initial(&p.name), size * 9 / 20, 650, WHITE, true);
}
unsafe fn paint(s: &mut Picker, dc: HDC, w: i32, h: i32) {
    s.hits.clear();
    let g = Canvas::new(dc);
    let all = s.all.clone().unwrap();
    g.panel(rect(0, 0, w + 1, h + 1), 0, BASE);
    if let Some(color) = s.form {
        let mid = w / 2;
        text(dc, rect(0, 40, w, 36), "New profile", 24, 650, WHITE, true);
        let name = {
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(s.edit, buf.as_mut_ptr(), 128);
            profiles::tidy(&String::from_utf16_lossy(&buf[..n.max(0) as usize]))
        };
        face(&g, dc, mid - 42, 96, 84, &profiles::Profile { id: 0, name, color });
        text(dc, rect(mid - 176, 204, 300, 24), "Name", 13, 600, MUTED, false);
        g.panel(rect(mid - 178, 238, 356, 46), 10, THEMES[color].1);
        g.panel(rect(mid - 177, 239, 354, 44), 9, 0x1d1a26);
        for i in 0..THEMES.len() {
            let r = rect(mid - 176 + i as i32 * 30, 304, 24, 24);
            s.hit(r, Do::Color(i));
            g.panel(r, 12, THEMES[i].1);
            if i == color {
                g.glyph(r, 0xe73e, 12, 0x15131c);
            }
        }
        text(dc, rect(0, 346, w, 24), "It starts empty, with its own history, bookmarks and Vault.", 13, 400, MUTED, true);
        for (x, label, d, strong) in [(mid - 178, "Back", Do::Back, false), (mid + 5, "Create", Do::Create, true)] {
            let r = rect(x, 390, 173, 42);
            s.hit(r, d);
            g.panel(r, 11, if strong { 0x8052ef } else { 0x353043 });
            text(dc, r, label, 14, 600, WHITE, true);
        }
    } else {
        // The cards first, so that the parts above and below cover what scrolls away.
        let row = columns(s);
        let rows = all.list.len().div_ceil(row) as i32;
        let tall = rows * (CARD.1 + GAP) - GAP;
        let room = h - TOP - FOOT;
        s.max = (tall + 8 - room).max(0);
        s.scroll = s.scroll.clamp(0, s.max);
        let top = if tall < room { TOP + (room - tall) / 2 - 8 } else { TOP - s.scroll };
        let wide = row as i32 * (CARD.0 + GAP) - GAP;
        for (i, p) in all.list.iter().enumerate() {
            let x = (w - wide) / 2 + (i % row) as i32 * (CARD.0 + GAP);
            let y = top + (i / row) as i32 * (CARD.1 + GAP);
            let mut r = rect(x, y, CARD.0, CARD.1);
            let whole = r;
            (r.top, r.bottom) = (r.top.max(px(TOP - 4)), r.bottom.min(px(h - FOOT)));
            if r.bottom <= r.top {
                continue;
            }
            if s.hit(r, Do::Open(p.id)) {
                g.panel(whole, 16, THEMES[p.color].1);
                g.panel(rect(x + 2, y + 2, CARD.0 - 4, CARD.1 - 4), 14, 0x2f2a3d);
            } else {
                g.panel(whole, 16, 0x24212f);
            }
            face(&g, dc, x + (CARD.0 - 76) / 2, y + 22, 76, p);
            text(dc, rect(x + 10, y + 108, CARD.0 - 20, 30), &p.name, 15, 600, WHITE, true);
        }
        g.panel(rect(0, 0, w + 1, TOP - 8), 0, BASE);
        g.panel(rect(0, h - FOOT + 4, w + 1, FOOT), 0, BASE);
        g.mark(w / 2 - 78, 30, 34);
        text(dc, rect(w / 2 - 34, 24, 140, 44), "ViewZero", 24, 650, WHITE, false);
        text(dc, rect(0, 78, w, 28), "Who is browsing?", 16, 450, MUTED, true);
        if s.max > 0 {
            let len = room * room / (room + s.max);
            g.panel(rect(w - 9, TOP + s.scroll * (room - len) / s.max, 4, len), 2, 0x786e89);
        }
        let full = all.list.len() >= profiles::MOST;
        for (x, icon, label, d, strong) in [
            (22, 0xe77b, "Guest mode", Do::Guest, false),
            (w - 22 - 158, 0xe710, "Create new", Do::New, true),
        ] {
            let r = rect(x, h - 62, 158, 42);
            let hot = s.hit(r, d);
            let color = match (strong && !full, hot) {
                (true, false) => 0x8052ef,
                (true, true) => 0x9a72ff,
                (false, false) => 0x353043,
                (false, true) => 0x514561,
            };
            g.panel(r, 11, color);
            g.glyph(rect(x + 12, h - 62, 28, 42), icon, 15, WHITE);
            text(dc, rect(x + 48, h - 62, 104, 42), label, 14, 600, WHITE, false);
        }
    }
    let r = rect(w - 46, 10, 36, 32);
    s.hit(r, Do::Close);
    g.glyph(r, 0xe711, 13, MUTED);
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    let mut r = RECT::default();
    GetClientRect(win, &mut r);
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    let find = |x: i32, y: i32| {
        UI.with_borrow(|s| {
            // The buttons at the end lie above the cards.
            s.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|h| h.1)
        })
    };
    match m {
        WM_ERASEBKGND => return 1,
        WM_NCHITTEST => {
            let mut at = POINT { x, y };
            ScreenToClient(win, &mut at);
            // The free part at the top moves the window.
            return if at.y < px(TOP - 12) && find(at.x, at.y).is_none() { HTCAPTION } else { HTCLIENT } as isize;
        }
        WM_MOUSEMOVE => {
            if let Some(d) = find(x, y) {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                let changed = UI.with_borrow_mut(|s| {
                    let at = targets(s).iter().position(|t| *t == d);
                    at.is_some() && std::mem::replace(&mut s.at, at) != at
                });
                if changed {
                    InvalidateRect(win, null(), 0);
                }
            }
        }
        WM_LBUTTONUP => {
            if let Some(d) = find(x, y) {
                act(win, d);
            }
        }
        WM_MOUSEWHEEL => {
            UI.with_borrow_mut(|s| s.scroll = (s.scroll - (w >> 16) as i16 as i32 * 3 / 4).clamp(0, s.max));
            InvalidateRect(win, null(), 0);
        }
        // Typing changes the letter in the picture.
        WM_COMMAND if w >> 16 == EN_CHANGE as usize => {
            InvalidateRect(win, null(), 0);
        }
        WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(WHITE));
            SetBkColor(dc, rgb(0x1d1a26));
            SetDCBrushColor(dc, rgb(0x1d1a26));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_CLOSE => act(win, Do::Close),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(win, &mut ps);
            let mem = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, r.right, r.bottom);
            let old = SelectObject(mem, bitmap);
            SetBkMode(mem, TRANSPARENT as i32);
            UI.with_borrow_mut(|s| {
                if s.all.is_some() {
                    paint(s, mem, r.right * 96 / SCALE.get(), r.bottom * 96 / SCALE.get());
                }
            });
            BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bitmap);
            DeleteDC(mem);
            EndPaint(win, &ps);
        }
        _ => return DefWindowProcW(win, m, w, l),
    }
    0
}
