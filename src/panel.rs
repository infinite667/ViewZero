use super::actions as api;
use super::*;
use std::time::Instant;
use Page::*;
const WHITE: u32 = 0xf7f5ff;
const MUTED: u32 = 0xbab5c9;
const CARD: u32 = 0x24212f;
const BASE: u32 = 0x14121b;
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Menu,
    Shield,
    Appearance,
    Performance,
    Protection,
    Privacy,
    History,
    Bookmarks,
    Downloads,
    Keys,
    About,
    Tabs,
}
const NAV: [(Page, u16, &str, &str); 10] = [
    (
        Appearance,
        0xe771,
        "Appearance",
        "Theme, wallpaper and new tab",
    ),
    (
        Performance,
        0xe9d9,
        "Performance",
        "Memory use and sleeping tabs",
    ),
    (
        Protection,
        0xea18,
        "Shields",
        "Local ad and tracker blocking",
    ),
    (Privacy, 0xe72e, "Privacy", "Site data, history and search"),
    (
        Downloads,
        0xe896,
        "Downloads",
        "Transfer progress and saved files",
    ),
    (History, 0xe81c, "History", "Recently visited pages"),
    (Bookmarks, 0xe734, "Bookmarks", "Saved sites"),
    (Tabs, 0xe8a9, "Open tabs", "Switch between pages"),
    (Keys, 0xe765, "Shortcuts", "Keyboard controls"),
    (About, 0xe946, "About", "ViewZero for Windows"),
];
#[derive(Clone)]
enum Click {
    Hide,
    Page(Page),
    Cmd(Command),
    Tool(u32),
    Quit,
    Zoom(i32),
    Theme(usize),
    Toggle(&'static str),
    Update,
    Visit(String),
    Delete(i64),
    Clear(&'static str),
    ClearWeb,
    Pause(String),
    Transfer(usize, bool),
    Folder,
}
#[derive(Default)]
struct Panel {
    page: Page,
    win: HWND,
    hover: Option<usize>,
    scroll: i32,
    max: i32,
    buttons: Vec<(RECT, Click)>,
    items: Vec<Vec<String>>,
    filter: String,
    stamp: Option<Instant>,
}
thread_local! {static UI:RefCell<Panel>=RefCell::default();}
fn current() -> HWND {
    UI.with_borrow(|s| s.win)
}
fn refresh() {
    let w = current();
    if !w.is_null() {
        unsafe {
            InvalidateRect(w, null(), 0);
        }
    }
}
fn hide() {
    let w = current();
    if !w.is_null() {
        unsafe {
            DestroyWindow(w);
        }
    }
}
pub fn init() {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: windows::core::w!("ViewZeroPanel").0,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
}
fn items(p: Page) -> Vec<Vec<String>> {
    match p {
        Downloads => store::rows("downloads"),
        Bookmarks => store::rows("bookmarks"),
        History => store::rows("history"),
        _ => vec![],
    }
}
pub fn open(p: Page) {
    unsafe {
        hide();
        let (w, h) = dimensions();
        let (pw, ph) = match p {
            Menu => (322, (h - BAR - 12).min(599)),
            Shield => (394, (h - BAR - 12).min(490)),
            _ => (w - 24, h - BAR - 18),
        };
        let mut pos = POINT {
            x: px(w - pw - 10),
            y: px(BAR + 3),
        };
        if p == Shield {
            let (x, width) = address_box(w);
            pos.x = px(x + width - pw);
        }
        ClientToScreen(hwnd(), &mut pos);
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            windows::core::w!("ViewZeroPanel").0,
            windows::core::w!("ViewZero • Darkus").0,
            WS_POPUP,
            pos.x,
            pos.y,
            px(pw),
            px(ph),
            hwnd(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if win.is_null() {
            return;
        }
        UI.replace(Panel {
            page: p,
            win,
            items: items(p),
            stamp: Some(Instant::now()),
            ..Default::default()
        });
        for (attr, val) in [(20, 1u32), (33, 2), (34, rgb(0x484057))] {
            DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4);
        }
        let region = CreateRoundRectRgn(0, 0, px(pw) + 1, px(ph) + 1, px(23), px(23));
        if SetWindowRgn(win, region, 0) == 0 {
            DeleteObject(region);
        }
        ShowWindow(win, SW_SHOW);
        SetFocus(win);
        SetTimer(win, 7, 850, None);
    }
}
pub fn tool(key: u32) {
    match key {
        27 => {
            if let Some(web) = api::page() {
                unsafe {
                    let _ = web.Stop();
                }
            }
        }
        15 => {
            if std::env::current_exe()
                .and_then(|p| {
                    std::process::Command::new(p)
                        .args(["--private", "--15min"])
                        .spawn()
                })
                .is_err()
            {
                api::alert("Unable to open a private window.");
            }
        }
        83 => api::screenshot(),
        69 => record::toggle(),
        74 => open(Downloads),
        72 => open(History),
        66 => open(Bookmarks),
        188 => open(Appearance),
        77 => open(Performance),
        80 => api::print(),
        46 => api::clear_web(),
        68 => {
            if private() {
                api::alert("Saved bookmarks are disabled in private windows.");
                return;
            }
            let u = api::address();
            if !allowed(&u) {
                open(Bookmarks);
                return;
            }
            store::bookmark(&u);
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &u));
            redraw();
        }
        187 | 189 | 48 => {
            api::zoom(if key == 187 {
                10
            } else if key == 189 {
                -10
            } else {
                1000
            });
        }
        122 => site::toggle_full(),
        16 => site::default_apps(),
        17 => site::accept_http(),
        18 => site::leave_error(),
        site::VIEW_SOURCE => site::view_source(),
        site::CONSOLE => site::console(),
        _ => {}
    }
}
fn click(c: Click) {
    let page = UI.with_borrow(|s| s.page);
    match c {
        Click::Hide => hide(),
        Click::Page(p) => open(p),
        Click::Tool(k) => {
            hide();
            tool(k);
        }
        Click::Cmd(cmd) => {
            hide();
            unsafe {
                act(Action::Run(cmd));
            }
        }
        Click::Quit => {
            hide();
            quit();
        }
        Click::Zoom(d) => {
            api::zoom(d);
        }
        Click::Theme(n) => {
            store::set_theme(n);
            THEME.set(n);
            redraw();
        }
        Click::Toggle(key) => {
            store::flip(key);
            if key == "restore" && !store::pref(key) {
                store::clear("session");
            }
            SCREEN.with_borrow_mut(|s| s.options());
            redraw();
            if key == "updates" && store::pref(key) {
                lists::start(false);
            }
            unsafe {
                InvalidateRect(EDIT.get(), null(), 1);
                InvalidateRect(SEARCH.get(), null(), 1);
            }
        }
        Click::Update => lists::start(true),
        Click::Visit(url) => {
            hide();
            dispatch(Event::Open(url));
        }
        Click::Delete(id) => {
            store::remove(id);
            UI.with_borrow_mut(|s| s.items = items(page));
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &s.url));
            redraw();
        }
        Click::Clear(kind) => {
            hide();
            if api::ask(&format!(
                "Clear the ViewZero {kind} list? This does not remove files from disk."
            )) {
                store::clear(kind);
            }
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &s.url));
            redraw();
            open(page);
        }
        Click::ClearWeb => {
            hide();
            api::clear_web();
        }
        Click::Pause(host) => {
            hide();
            let guard = SCREEN.with_borrow(|s| s.shield.clone());
            if let Some(shield) = guard {
                if host == *shield.host.borrow() {
                    shield.toggle();
                    command(Reload);
                }
            }
        }
        Click::Transfer(i, cancel) => api::control(i, cancel),
        Click::Folder => {
            hide();
            unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    hwnd(),
                    null(),
                    windows::core::w!("shell:Downloads").0,
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }
    refresh();
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_ACTIVATE if w & 65535 == 0 => {
            PostMessageW(win, WM_CLOSE, 0, 0);
        }
        WM_DESTROY => {
            UI.with_borrow_mut(|s| {
                if s.win == win {
                    *s = Panel::default()
                }
            });
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            let (hot, action) = UI.with_borrow(|s| {
                let i = s
                    .buttons
                    .iter()
                    .position(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
                (i, i.map(|n| s.buttons[n].1.clone()))
            });
            if m == WM_MOUSEMOVE {
                if hot.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
                if UI.with_borrow_mut(|s| {
                    let changed = s.hover != hot;
                    s.hover = hot;
                    changed
                }) {
                    refresh()
                }
            } else if let Some(c) = action {
                click(c);
            }
        }
        WM_TIMER => {
            if UI.with_borrow_mut(|s| {
                if s.page == Downloads && s.stamp.is_some_and(|t| t.elapsed().as_secs() >= 2) {
                    s.items = items(Downloads);
                    s.stamp = Some(Instant::now());
                }
                matches!(s.page, Downloads | Shield | Performance | Protection)
            }) {
                refresh();
            }
        }
        WM_MOUSEWHEEL | WM_KEYDOWN => {
            if m == WM_KEYDOWN && w == 27 {
                hide();
                return 0;
            }
            let delta = if m == WM_MOUSEWHEEL {
                -((w >> 16) as i16 as i32) * 3 / 4
            } else {
                match w {
                    38 => -40,
                    40 => 40,
                    33 => -300,
                    34 => 300,
                    36 => -1000000,
                    35 => 1000000,
                    _ => 0,
                }
            };
            UI.with_borrow_mut(|s| {
                s.scroll = (s.scroll + delta).clamp(0, s.max);
                s.hover = None;
            });
            refresh();
        }
        WM_CHAR => {
            UI.with_borrow_mut(|s| {
                if matches!(s.page, History | Bookmarks | Downloads) {
                    if w == 8 {
                        s.filter.pop();
                    } else if let Some(ch) = char::from_u32(w as u32) {
                        if !ch.is_control() && s.filter.len() < 100 {
                            s.filter.push(ch);
                        }
                    }
                    s.scroll = 0;
                }
            });
            refresh();
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(win, &mut ps);
            let mut r = RECT::default();
            GetClientRect(win, &mut r);
            let mem = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, r.right, r.bottom);
            let old = SelectObject(mem, bitmap);
            SetBkMode(mem, TRANSPARENT as i32);
            if UI.with_borrow_mut(|s| {
                s.paint(mem, r.right * 96 / SCALE.get(), r.bottom * 96 / SCALE.get())
            }) {
                InvalidateRect(win, null(), 0);
            }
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
struct Draw<'a> {
    dc: HDC,
    g: Canvas,
    s: &'a mut Panel,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Panel {
    unsafe fn paint(&mut self, dc: HDC, w: i32, h: i32) -> bool {
        self.buttons.clear();
        let scroll = self.scroll;
        let mut d = Draw {
            dc,
            g: Canvas::new(dc),
            s: self,
            x: 12,
            y: 12 - scroll,
            w: w - 24,
            h,
        };
        d.g.panel(rect(0, 0, w + 2, h + 2), 0, BASE);
        match d.s.page {
            Menu => d.menu(),
            Shield => d.shield(),
            _ => d.dashboard(w),
        }
        d.s.max = (d.y + scroll + 12 - h).max(0);
        if d.s.max > 0 {
            let len = (h * h / (h + d.s.max)).max(18);
            d.g.panel(
                rect(w - 5, scroll * (h - len) / d.s.max, 3, len),
                2,
                0x786e89,
            );
        }
        d.s.scroll = d.s.scroll.min(d.s.max);
        d.s.scroll != scroll
    }
}
impl Draw<'_> {
    fn hit(&mut self, r: RECT, c: Click) -> bool {
        let hot = self.s.hover == Some(self.s.buttons.len());
        self.s.buttons.push((r, c));
        hot
    }
    unsafe fn button(&mut self, r: RECT, label: &str, c: Click, active: bool) {
        let hot = self.hit(r, c);
        self.g.panel(
            r,
            9,
            if hot {
                0x514561
            } else if active {
                tone()
            } else {
                0x353043
            },
        );
        text(self.dc, r, label, 13, 600, WHITE, true);
    }
    unsafe fn line(&mut self, icon: u16, label: &str, key: &str, c: Click) {
        let r = rect(self.x, self.y, self.w, 32);
        if self.hit(r, c) {
            self.g.panel(r, 7, 0x30283e);
        }
        self.g
            .glyph(rect(self.x + 3, self.y, 32, 32), icon, 15, 0xd1c6ee);
        text(
            self.dc,
            rect(self.x + 41, self.y, self.w - 123, 31),
            label,
            14,
            450,
            WHITE,
            false,
        );
        text(
            self.dc,
            rect(self.x + self.w - 92, self.y, 90, 31),
            key,
            12,
            400,
            MUTED,
            true,
        );
        self.y += 33;
    }
    unsafe fn separator(&mut self) {
        self.g
            .panel(rect(self.x + 6, self.y + 5, self.w - 12, 1), 0, 0x393444);
        self.y += 11;
    }
    unsafe fn menu(&mut self) {
        use Click::{Cmd, Tool};
        self.line(0xe710, "New tab", "Ctrl+T", Cmd(New));
        self.line(0xe7a7, "Reopen closed tab", "Ctrl+Shift+T", Cmd(Reopen));
        self.line(0xe78b, "New window", "Ctrl+N", Cmd(WindowMode(false)));
        self.line(
            0xe890,
            "New private window",
            "Ctrl+Shift+N",
            Cmd(WindowMode(true)),
        );
        self.separator();
        self.line(0xe81c, "History", "Ctrl+H", Tool(72));
        self.line(0xe734, "Bookmarks", "Ctrl+Shift+B", Tool(66));
        self.line(0xe896, "Downloads", "Ctrl+J", Tool(74));
        self.line(0xe8a9, "Open tabs", "", Click::Page(Tabs));
        self.line(0xea18, "Shields", "", Click::Page(Protection));
        self.separator();
        self.g.glyph(rect(15, self.y, 32, 33), 0xe71e, 15, MUTED);
        text(
            self.dc,
            rect(53, self.y, 70, 33),
            "Zoom",
            14,
            400,
            WHITE,
            false,
        );
        for (x, w, label, n) in [
            (137, 39, "−".into(), -10),
            (181, 70, format!("{}%", api::zoom(0)), 1000),
            (256, 39, "+".into(), 10),
        ] {
            self.button(rect(x, self.y + 2, w, 29), &label, Click::Zoom(n), false);
        }
        self.y += 35;
        self.line(0xe722, "Take screenshot", "Ctrl+Shift+S", Tool(83));
        let on = record::active();
        self.line(
            if on { 0xe71a } else { 0xe714 },
            if on { "Stop recording" } else { "Record this page" },
            "Ctrl+Shift+E",
            Tool(69),
        );
        self.line(0xe749, "Print", "Ctrl+P", Tool(80));
        self.line(0xe9d9, "Performance", "", Tool(77));
        self.separator();
        self.line(0xe74d, "Delete browsing data", "Ctrl+Shift+Del", Tool(46));
        self.line(0xe713, "Settings", "Ctrl+,", Tool(188));
        self.line(0xe8bb, "Exit window", "Alt+F4", Click::Quit);
    }
    unsafe fn shield(&mut self) {
        let guard = SCREEN.with_borrow(|s| s.shield.clone());
        let host = guard
            .as_ref()
            .map(|g| g.host.borrow().clone())
            .unwrap_or_default();
        let on = guard.as_ref().is_none_or(|g| g.enabled());
        let count = guard.as_ref().map_or(0, |g| g.count.get());
        self.g.glyph(rect(15, self.y, 40, 40), 0xea18, 22, accent());
        text(
            self.dc,
            rect(60, self.y, 220, 36),
            "ViewZero Shield",
            19,
            650,
            WHITE,
            false,
        );
        self.button(rect(310, self.y + 3, 62, 30), "Done", Click::Hide, false);
        self.y += 46;
        self.g.panel(rect(12, self.y, self.w, 109), 15, CARD);
        text(
            self.dc,
            rect(30, self.y + 9, 245, 28),
            if host.is_empty() {
                "Protection ready"
            } else {
                &host
            },
            15,
            600,
            WHITE,
            false,
        );
        if !host.is_empty() {
            self.button(
                rect(290, self.y + 10, 73, 30),
                if on { "On" } else { "Off" },
                Click::Pause(host.clone()),
                on,
            );
        }
        text(
            self.dc,
            rect(29, self.y + 34, 320, 43),
            &format!("{count} blocked"),
            28,
            700,
            accent(),
            false,
        );
        text(
            self.dc,
            rect(30, self.y + 76, 335, 24),
            &format!(
                "Network requests   ·   {} hide rules",
                guard.as_ref().map_or(0, |s| s.cosmetic.get())
            ),
            13,
            400,
            MUTED,
            false,
        );
        self.y += 120;
        self.line(
            0xe713,
            "Filter lists and settings",
            "›",
            Click::Page(Protection),
        );
        self.separator();
        self.caption("Blocked domains");
        if let Some(g) = guard {
            let mut rows = g
                .details
                .borrow()
                .iter()
                .map(|((host, kind), n)| (*n, host.clone(), *kind))
                .collect::<Vec<_>>();
            rows.sort_unstable_by(|a, b| b.0.cmp(&a.0));
            for (n, domain, ty) in rows {
                text(
                    self.dc,
                    rect(21, self.y, 206, 30),
                    &domain,
                    13,
                    450,
                    WHITE,
                    false,
                );
                text(self.dc, rect(225, self.y, 95, 30), ty, 12, 400, MUTED, true);
                text(
                    self.dc,
                    rect(324, self.y, 48, 30),
                    &n.to_string(),
                    14,
                    600,
                    accent(),
                    true,
                );
                self.y += 31;
            }
        }
        if count == 0 {
            self.info("No blocked requests on this page.");
        }
        self.info("Switching protection reloads this site in this window.");
    }

    unsafe fn caption(&mut self, s: &str) {
        text(
            self.dc,
            rect(self.x + 7, self.y, self.w - 14, 35),
            s,
            16,
            600,
            WHITE,
            false,
        );
        self.y += 36;
    }
    unsafe fn info(&mut self, s: &str) {
        text(
            self.dc,
            rect(self.x + 9, self.y, self.w - 16, 29),
            s,
            13,
            400,
            MUTED,
            false,
        );
        self.y += 30;
    }
    unsafe fn option(
        &mut self,
        title: &str,
        description: &str,
        label: &str,
        action: Click,
        active: bool,
    ) {
        let (x, y, w) = (self.x, self.y, self.w);
        if y < self.h && y >= -63 {
            self.g.panel(rect(x, y, w, 57), 12, CARD);
            text(
                self.dc,
                rect(x + 15, y + 4, w - 154, 25),
                title,
                14,
                600,
                WHITE,
                false,
            );
            text(
                self.dc,
                rect(x + 15, y + 27, w - 154, 24),
                description,
                13,
                400,
                MUTED,
                false,
            );
            self.button(rect(x + w - 125, y + 12, 111, 33), label, action, active);
        }
        self.y += 64;
    }
    unsafe fn toggle(&mut self, key: &'static str, title: &str, description: &str) {
        let enabled = store::pref(key);
        self.option(
            title,
            description,
            if enabled { "On" } else { "Off" },
            Click::Toggle(key),
            enabled,
        );
    }
    unsafe fn dashboard(&mut self, width: i32) {
        let side = if width < 850 { 162 } else { 193 };
        let x = side + 30;
        self.x = x;
        self.w = width - x - 20;
        self.g.panel(rect(10, 10, side, self.h - 20), 15, 0x201d29);
        self.g.mark(24, 24, 28);
        text(
            self.dc,
            rect(61, 17, 119, 37),
            "ViewZero",
            18,
            650,
            WHITE,
            false,
        );
        let step = ((self.h - 101) / 10).clamp(25, 43);
        for (i, (p, icon, title, _)) in NAV.iter().enumerate() {
            let y = 60 + i as i32 * step;
            let hot = self.hit(rect(17, y, side - 14, step - 2), Click::Page(*p));
            if hot || self.s.page == *p {
                self.g.panel(
                    rect(17, y, side - 14, step - 2),
                    8,
                    if hot { 0x433953 } else { 0x393049 },
                );
            }
            self.g.glyph(
                rect(22, y, 34, step - 2),
                *icon,
                15,
                if self.s.page == *p { accent() } else { MUTED },
            );
            text(
                self.dc,
                rect(58, y, side - 55, step - 2),
                title,
                14,
                500,
                WHITE,
                false,
            );
        }
        self.button(
            rect(20, self.h - 47, side - 20, 29),
            "Done   ·   Esc",
            Click::Hide,
            false,
        );
        let (_, icon, title, desc) = NAV.iter().find(|row| row.0 == self.s.page).unwrap();
        let w = self.w;
        let y = self.y;
        self.g.gradient(rect(x, y, w, 87), 17, tone(), accent());
        for i in 0..7 {
            self.g.panel(
                rect(x + w - 143 + 10 * i, y + 5, 132 - i * 10, 77),
                35,
                0x0affffff,
            );
        }
        self.g.glyph(rect(x + w - 82, y, 70, 87), *icon, 32, WHITE);
        text(
            self.dc,
            rect(x + 22, y + 10, w - 108, 38),
            title,
            24,
            650,
            WHITE,
            false,
        );
        text(
            self.dc,
            rect(x + 23, y + 48, w - 110, 27),
            desc,
            14,
            500,
            WHITE,
            false,
        );
        self.y += 101;
        match self.s.page {
            Appearance => {
                self.caption("Accent color");
                let sw = w / 6;
                for (i, (name, a, b)) in THEMES.iter().enumerate() {
                    let left = x + (i as i32 % 6) * sw;
                    let top = self.y + (i as i32 / 6) * 78;
                    let r = rect(left, top, sw - 6, 72);
                    let hot = self.hit(r, Click::Theme(i));
                    self.g.panel(
                        r,
                        11,
                        if THEME.get() == i {
                            *a
                        } else if hot {
                            0x625b78
                        } else {
                            0x393445
                        },
                    );
                    self.g.panel(rect(left + 2, top + 2, sw - 10, 68), 9, CARD);
                    self.g
                        .gradient(rect(left + 10, top + 11, sw - 26, 27), 7, *b, *a);
                    self.g.panel(rect(left + 16, top + 19, sw - 38, 9), 5, *a);
                    text(
                        self.dc,
                        rect(left + 1, top + 38, sw - 8, 30),
                        name,
                        13,
                        600,
                        WHITE,
                        true,
                    );
                }
                self.y += 164;
                self.caption("New tab");
                self.toggle(
                    "wallpaper",
                    "Mountain wallpaper",
                    "Turn off for a solid dark background.",
                );
                self.toggle(
                    "clock",
                    "Clock and greeting",
                    "Show local time and date in place of the wordmark.",
                );
                self.toggle(
                    "shortcuts",
                    "Site shortcuts",
                    "Show quick links below the search field.",
                );
            }
            Performance => {
                self.option(
                    &format!("{} MB private memory", api::MEMORY.get()),
                    "ViewZero and accessible WebView2 processes, sampled every 5 s.",
                    "Unload tabs",
                    Click::Cmd(Release),
                    false,
                );
                self.toggle(
                    "sleep",
                    "Suspend inactive pages",
                    "Ask Chromium to suspend tabs when you leave them.",
                );
                self.toggle(
                    "unload",
                    "Unload tabs after 30 minutes",
                    "Keeps tabs that play audio or hold typed text. Reopening reloads the page.",
                );
                self.toggle(
                    "warm",
                    "Start the engine while typing",
                    "Start Chromium locally before you submit an address. No prefetch.",
                );
                if !private() {
                    self.toggle(
                        "restore",
                        "Restore tabs on launch",
                        "Save up to 60 addresses on close. Only the first page loads.",
                    );
                }
                self.caption("How memory is managed");
                self.info("The home screen runs without starting Chromium.");
                self.info(
                    "Unloading discards page state. Select an unloaded tab to fetch it again.",
                );
                self.info("Shared engine processes may include other ViewZero windows.");
            }
            Protection => {
                let (v, status) = lists::inspect();
                self.caption("Ad and tracker protection");
                self.option(
                    "Network filters",
                    "Use the shield in the address bar to inspect or pause blocking.",
                    "View shield",
                    Click::Page(Shield),
                    false,
                );
                self.toggle(
                    "cosmetic",
                    "Hide page elements",
                    "Apply matching cosmetic rules when a page loads.",
                );
                self.toggle(
                    "strict",
                    "Strict tracking prevention",
                    "Apply WebView2 strict mode on the next page opened in a new tab.",
                );
                self.caption("Filter lists");
                self.info(&format!(
                    "EasyList    {}          EasyPrivacy    {}",
                    v[0], v[1]
                ));
                if !private() {
                    self.toggle(
                        "updates",
                        "Automatic updates",
                        "Check easylist.to every four days while the browser is running.",
                    );
                    self.option("List status", &status, "Update now", Click::Update, true);
                } else {
                    self.info("Private windows read saved lists and skip network updates.");
                }
                self.info("Engine by Brave Software. Filter data by the EasyList authors.");
            }
            Privacy => {
                let duck = store::pref("duck");
                self.option(
                    "Search engine",
                    "Switch between Google and DuckDuckGo.",
                    if duck { "DuckDuckGo" } else { "Google" },
                    Click::Toggle("duck"),
                    true,
                );
                self.toggle(
                    "secure",
                    "Always use secure connections",
                    "Try HTTPS first and ask before opening a site without it.",
                );
                self.toggle(
                    "ask",
                    "Let sites ask for access",
                    "Camera, microphone, location and clipboard. Off blocks every request.",
                );
                if !private() {
                    self.toggle(
                        "history",
                        "Save browsing history",
                        "Store up to 3,000 recent addresses on this PC.",
                    );
                    self.toggle(
                        "confirm",
                        "Ask where to save downloads",
                        "When off, WebView2 uses its default download location.",
                    );
                }
                self.option(
                    "Timed private window",
                    "Automatically closes after 15 minutes. Unsaved forms will be lost.",
                    "Open",
                    Click::Tool(15),
                    false,
                );
                self.option(
                    "Clear browsing data",
                    "Clear site data, cache and history in the active profile.",
                    "Clear data",
                    Click::ClearWeb,
                    false,
                );
                self.caption("Privacy defaults");
                self.info("Access is granted per site and forgotten when the window closes.");
                self.info("Notifications and external application launches are blocked.");
                self.info("DNS resolution is managed by the operating system and WebView2.");
                self.info("Private windows skip saved history and download records.");
            }
            Downloads | History | Bookmarks => self.library(),
            Tabs => {
                for (i, label) in SCREEN.with_borrow(|s| s.labels.clone()).iter().enumerate() {
                    let active = SCREEN.with_borrow(|s| s.at == i);
                    self.option(
                        label,
                        &format!("Tab {}", i + 1),
                        if active { "Current" } else { "Switch" },
                        Click::Cmd(Select(i)),
                        active,
                    );
                }
            }
            Keys => {
                for key in [
                    "Ctrl+L     Address bar",
                    "Ctrl+T     New tab",
                    "Ctrl+W     Close tab",
                    "Ctrl+Shift+T     Reopen closed tab",
                    "F11     Full screen",
                    "Ctrl+Tab     Next tab",
                    "Ctrl+Shift+N     Private window",
                    "Ctrl+D     Bookmark this page",
                    "Ctrl+Shift+B     Bookmarks",
                    "Ctrl+J     Downloads",
                    "Ctrl+H     History",
                    "Ctrl+Shift+S     Save visible web page as PNG",
                    "Ctrl+P     Print",
                    "Ctrl+U     View page source",
                    "Ctrl+Shift+J     Console",
                    "F12     Developer tools",
                    "Ctrl+F     Find in the focused web page",
                    "Ctrl+,     Settings",
                    "Ctrl + / − / 0     Adjust or reset zoom",
                    "Ctrl+Shift+Delete     Clear browsing data",
                ] {
                    self.info(key);
                }
            }
            About => {
                self.caption(concat!(
                    "ViewZero ",
                    env!("CARGO_PKG_VERSION"),
                    "   ·   Darkus"
                ));
                self.info("Built with Rust, Win32, GDI+ and Microsoft Edge WebView2.");
                self.info("Network and cosmetic filters use Brave's adblock-rust engine.");
                if !private() {
                    self.option(
                        "Default browser",
                        "Choose ViewZero in Windows Settings after running setup.",
                        "Open settings",
                        Click::Tool(16),
                        false,
                    );
                }
                self.option(
                    "EasyList and EasyPrivacy",
                    "The EasyList authors • CC BY-SA 3.0",
                    "Licenses",
                    Click::Visit("https://easylist.to/pages/licence.html".into()),
                    false,
                );
                self.option(
                    "adblock-rust",
                    "Brave Software • MPL 2.0",
                    "Source",
                    Click::Visit("https://github.com/brave/adblock-rust".into()),
                    false,
                );
            }
            _ => {}
        }
    }
    unsafe fn library(&mut self) {
        let (x, w) = (self.x, self.w);
        let download = self.s.page == Downloads;
        let kind = match self.s.page {
            Downloads => "downloads",
            History => "history",
            _ => "bookmarks",
        };
        if download {
            self.button(
                rect(x, self.y, 151, 33),
                "Downloads folder",
                Click::Folder,
                false,
            );
            self.y += 43;
            for job in api::progress() {
                let y = self.y;
                self.g.panel(rect(x, y, w, 83), 12, CARD);
                text(
                    self.dc,
                    rect(x + 15, y + 6, w - 219, 28),
                    &job.file,
                    15,
                    600,
                    WHITE,
                    false,
                );
                text(
                    self.dc,
                    rect(x + 15, y + 34, w - 215, 25),
                    &job.detail,
                    13,
                    400,
                    MUTED,
                    false,
                );
                self.button(
                    rect(x + w - 195, y + 14, 89, 32),
                    if job.resume { "Resume" } else { "Pause" },
                    Click::Transfer(job.index, false),
                    true,
                );
                self.button(
                    rect(x + w - 98, y + 14, 84, 32),
                    "Cancel",
                    Click::Transfer(job.index, true),
                    false,
                );
                self.g.panel(rect(x + 15, y + 65, w - 30, 6), 3, 0x484156);
                if job.percent > 0 {
                    self.g.panel(
                        rect(x + 15, y + 65, (w - 30) * job.percent / 100, 6),
                        3,
                        accent(),
                    );
                }
                self.y += 93;
            }
        }
        if private() {
            self.info("Private windows do not save this list.");
            return;
        }
        let query = self.s.filter.to_lowercase();
        self.g.panel(rect(x, self.y, w - 127, 35), 9, CARD);
        text(
            self.dc,
            rect(x + 14, self.y, w - 156, 35),
            if query.is_empty() {
                "Type to filter this list…"
            } else {
                &self.s.filter
            },
            14,
            400,
            WHITE,
            false,
        );
        self.button(
            rect(x + w - 115, self.y, 115, 35),
            "Clear list",
            Click::Clear(kind),
            false,
        );
        self.y += 47;
        let mut found = false;
        for i in 0..self.s.items.len() {
            let r = &self.s.items[i];
            if !query.is_empty() && !r[1].to_lowercase().contains(&query) {
                continue;
            }
            found = true;
            let y = self.y;
            self.y += 64;
            if y + 60 < 0 || y >= self.h {
                continue;
            }
            let (id, value, date) = (r[0].parse().unwrap_or(0), r[1].clone(), r[2].clone());
            let action = if download {
                Click::Folder
            } else {
                Click::Visit(value.clone())
            };
            let hot = self.hit(rect(x, y, w - 64, 58), action);
            self.g
                .panel(rect(x, y, w, 58), 11, if hot { 0x362e45 } else { CARD });
            text(
                self.dc,
                rect(x + 15, y + 3, w - 83, 28),
                &value,
                14,
                550,
                WHITE,
                false,
            );
            text(
                self.dc,
                rect(x + 15, y + 29, w - 83, 22),
                &date,
                12,
                400,
                MUTED,
                false,
            );
            self.button(
                rect(x + w - 52, y + 12, 38, 33),
                "×",
                Click::Delete(id),
                false,
            );
        }
        if !found {
            self.info(if query.is_empty() {
                "No entries yet."
            } else {
                "No matches."
            });
        }
    }
}
#[test]
#[ignore = "renders review images from the native UI"]
fn render_panels() {
    unsafe {
        let mut token = 0;
        gp::GdiplusStartup(
            &mut token,
            &gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        let dc = GetDC(null_mut());
        for (name, page, w, h) in [
            ("settings", Appearance, 1050, 646),
            ("menu", Menu, 322, 566),
            ("shield", Shield, 394, 490),
            ("downloads", Downloads, 1000, 600),
        ] {
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let mem = CreateCompatibleDC(dc);
            let old = SelectObject(mem, bmp);
            SetBkMode(mem, TRANSPARENT as i32);
            let mut p = Panel {
                page,
                ..Default::default()
            };
            p.paint(mem, w, h);
            SelectObject(mem, old);
            let mut img = null_mut();
            gp::GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut img);
            let enc = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            let path = std::env::current_dir()
                .unwrap()
                .join("target")
                .join(format!("{name}.png"));
            assert_eq!(
                gp::GdipSaveImageToFile(
                    img.cast(),
                    wide(&path.to_string_lossy()).as_ptr(),
                    &enc,
                    null()
                ),
                0
            );
            gp::GdipDisposeImage(img.cast());
            DeleteDC(mem);
            DeleteObject(bmp);
        }
        ReleaseDC(null_mut(), dc);
        gp::GdiplusShutdown(token);
    }
}
