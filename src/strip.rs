// The tabs, as a row at the top or as a list at the left side: drawing, dragging, site icons
// and the menus. Both use the same places. In the list they count from the top down.
use super::*;
use windows::Win32::System::Com::IStream;
use Action::*;
pub const COLORS: [u32; 8] =
    [0x9ea3b8, 0x5b9dff, 0xff6b6b, 0xffc94d, 0x5fd38d, 0xff7ac3, 0xaf86ff, 0x4fd8e8];
const WHITE: u32 = 0xf8f7ff;
const PIN: i32 = 42;
const LEAST: i32 = 76;
const MOST: i32 = 228;
const LEFT: i32 = 7;
// Buttons on the right, and a free piece to move the window with.
const RIGHT: i32 = 137 + 30 + 34 + 30;
// The list at the side: its first row, the height of a tab and of the name of a group.
const HEAD: i32 = 44;
const TALL: i32 = 38;
const NAME: i32 = 34;
// Below this width only the icons show.
const SLIM: i32 = 52;
const NARROW: i32 = 130;
const WIDEST: i32 = 420;
const EDGE: i32 = 5;
thread_local! {
    static UPRIGHT: Cell<bool> = const { Cell::new(false) };
    static SIDE: Cell<i32> = const { Cell::new(0) };
    static PULL: Cell<bool> = const { Cell::new(false) };
}
pub fn upright() -> bool {
    UPRIGHT.get()
}
// Reads the setting, because drawing asks for it many times.
pub fn settle() {
    UPRIGHT.set(store::pref("vertical"));
    if SIDE.get() == 0 {
        SIDE.set(fair(store::number("tabs_width").map_or(224, |n| n as i32)));
    }
}
fn fair(n: i32) -> i32 {
    if n < NARROW { SLIM } else { n.min(WIDEST) }
}
// How much of the window the list takes. A page in full screen has all of it.
pub fn side() -> i32 {
    if !upright() || site::full() {
        return 0;
    }
    // The page always keeps half of the window.
    SIDE.get().min(dimensions().0 / 2).max(SLIM)
}
fn slim() -> bool {
    side() < NARROW
}
// Where the tabs begin and how much room they have.
fn span() -> (i32, i32) {
    let (w, h) = dimensions();
    if upright() {
        (bar() + HEAD, (h - bar() - HEAD - 8).max(1))
    } else {
        (LEFT, w - LEFT - RIGHT)
    }
}
#[derive(Clone)]
pub struct Item {
    pub key: u64,
    pub name: String,
    host: String,
    pinned: bool,
    muted: bool,
    playing: bool,
    asleep: bool,
    pub group: u32,
}
#[derive(Clone)]
pub struct Chip {
    pub group: Group,
    wide: i32,
    count: usize,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    Tab(usize),
    Chip(usize),
}
#[derive(Clone, Copy)]
struct Drag {
    key: u64,
    from: i32,
    // From the beginning of the tab to the pointer.
    grab: i32,
    mouse: i32,
    moving: bool,
}
#[derive(Default)]
pub struct Strip {
    pub tabs: Vec<Item>,
    pub chips: Vec<Chip>,
    at: usize,
    roll: i32,
    reveal: bool,
    drag: Option<Drag>,
}
pub struct Icon(pub *mut gp::GpBitmap);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { gp::GdipDisposeImage(self.0.cast()) };
    }
}
thread_local! {
    // By host, so a tab that sleeps keeps its icon. Only in memory.
    static ICONS: RefCell<Vec<(String, Icon, Vec<u8>)>> = const { RefCell::new(vec![]) };
}
pub unsafe fn draw_icon(g: &Canvas, host: &str, x: i32, y: i32) -> bool {
    ICONS.with_borrow(|list| list.iter().find(|i| i.0 == host).map(|i| g.image(i.1 .0, x, y, 18)).is_some())
}
// Saves the icon of a page that has just become a bookmark.
pub fn keep_icon(url: &str) {
    let host = host(url);
    if let Some(data) = ICONS.with_borrow(|list| list.iter().find(|i| i.0 == host).map(|i| i.2.clone())) {
        store::keep_icon(&host, &data);
    }
}
unsafe fn bytes(data: &IStream) -> Vec<u8> {
    let mut out = vec![0u8; store::ICON];
    let mut n = 0;
    let _ = data.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut n));
    // Larger ones are not kept.
    out.truncate(if n as usize == store::ICON { 0 } else { n as usize });
    let _ = data.Seek(0, windows::Win32::System::Com::STREAM_SEEK_SET, None);
    out
}
pub unsafe fn from_bytes(data: &[u8]) -> Option<Icon> {
    let p = windows_sys::Win32::UI::Shell::SHCreateMemStream(data.as_ptr(), data.len() as u32);
    (!p.is_null()).then(|| IStream::from_raw(p)).and_then(|s| small(&s))
}
fn host(url: &str) -> String {
    crate::shield::hostname(url)
}
impl Strip {
    pub fn set(&mut self, b: &Browser) {
        let old = self.tabs.get(self.at).map(|t| t.key);
        self.tabs = b
            .tabs
            .iter()
            .map(|t| Item {
                key: t.key,
                name: t.name(),
                host: host(&t.url),
                pinned: t.pinned,
                muted: t.muted,
                playing: t.playing,
                asleep: t.generation == 0 && !t.url.is_empty(),
                group: t.group,
            })
            .collect();
        self.at = b.at;
        self.reveal |= old != Some(b.current().key);
        unsafe {
            let dc = GetDC(hwnd());
            self.chips = b
                .groups
                .iter()
                .map(|g| Chip {
                    wide: if g.name.is_empty() {
                        if g.folded { 30 } else { 18 }
                    } else {
                        (suggest::measure(dc, &g.name, 12, 650) + 18).min(150)
                    },
                    count: b.tabs.iter().filter(|t| t.group == g.id).count(),
                    group: g.clone(),
                })
                .collect();
            ReleaseDC(hwnd(), dc);
        }
    }
    // Every visible piece with its place and width, and the width of everything.
    fn places(&self) -> (Vec<(Piece, i32, i32)>, i32) {
        self.arrange(span().1, upright())
    }
    fn arrange(&self, room: i32, list: bool) -> (Vec<(Piece, i32, i32)>, i32) {
        let mut pieces = vec![];
        let mut last = 0;
        for (i, t) in self.tabs.iter().enumerate() {
            let chip = self.chips.iter().position(|c| c.group.id == t.group);
            if t.group != last {
                pieces.extend(chip.map(Piece::Chip));
            }
            last = t.group;
            if !chip.is_some_and(|c| self.chips[c].group.folded) {
                pieces.push(Piece::Tab(i));
            }
        }
        let fixed = |p: &Piece| match *p {
            Piece::Chip(_) if list => Some(NAME),
            Piece::Tab(_) if list => Some(TALL),
            Piece::Chip(c) => Some(self.chips[c].wide + 8),
            Piece::Tab(i) => self.tabs[i].pinned.then_some(PIN),
        };
        let taken: i32 = pieces.iter().filter_map(fixed).sum();
        let count = pieces.iter().filter(|p| fixed(p).is_none()).count() as i32;
        let each = ((room - taken) / count.max(1)).clamp(LEAST, MOST);
        let mut x = 0;
        let all = pieces
            .into_iter()
            .map(|p| {
                let wide = fixed(&p).unwrap_or(each);
                x += wide;
                (p, x - wide, wide)
            })
            .collect();
        (all, x)
    }
    // Keeps the tab in front in sight, and returns how far the tabs are rolled.
    fn settle(&mut self, list: &[(Piece, i32, i32)], all: i32, room: i32) -> i32 {
        if std::mem::take(&mut self.reveal) {
            if let Some((_, x, wide)) = list.iter().find(|p| p.0 == Piece::Tab(self.at)) {
                self.roll = self.roll.clamp((x + wide - room).min(*x), *x);
            }
        }
        self.roll = self.roll.clamp(0, (all - room).max(0));
        self.roll
    }
}
impl Screen {
    pub(super) unsafe fn strip(&mut self, g: &Canvas, dc: HDC, w: i32) {
        let (list, all) = self.strip.places();
        let room = span().1;
        let over = all > room;
        let roll = self.strip.settle(&list, all, room);
        let drag = self.strip.drag.filter(|d| d.moving);
        let end = LEFT + room.min(all);
        let mut held = None;
        for (p, x, wide) in list {
            let x = LEFT + x - roll;
            if x + wide <= LEFT || x >= LEFT + room {
                continue;
            }
            match p {
                Piece::Chip(c) => self.chip(g, dc, c, x, wide, end),
                Piece::Tab(i) => match drag {
                    Some(d) if d.key == self.strip.tabs[i].key => {
                        held = Some((i, (d.mouse - d.grab).clamp(LEFT, (LEFT + room - wide).max(LEFT)), wide));
                    }
                    _ => self.tab(g, dc, i, x, wide, end),
                },
            }
        }
        if let Some((i, x, wide)) = held {
            g.panel(rect(x, 4, wide - 3, 34), 9, 0x3d3654);
            self.tab(g, dc, i, x, wide, w);
        }
        if over {
            // Covers the tabs that reach past the ends.
            g.panel(rect(0, 0, LEFT, 40), 0, darkus::BG);
            g.panel(rect(LEFT + room, 0, w, 40), 0, darkus::BG);
        }
        self.button(g, rect(end + 3, 6, 30, 30), Run(New), 0xe710, 14);
        if over || self.strip.chips.iter().any(|c| c.group.folded) {
            self.button(g, rect(w - 137 - 34, 6, 30, 30), Run(Utility(panel::TABS)), 0xe70d, 11);
        }
    }
    // The tabs as a list at the left side.
    pub(super) unsafe fn list(&mut self, g: &Canvas, dc: HDC, h: i32) {
        let w = side();
        if w == 0 {
            return;
        }
        g.panel(rect(0, bar(), w, h - bar()), 0, BG);
        let (list, all) = self.strip.places();
        let (start, room) = span();
        let roll = self.strip.settle(&list, all, room);
        let drag = self.strip.drag.filter(|d| d.moving);
        let mut held = None;
        for (p, y, tall) in list {
            let y = start + y - roll;
            if y + tall <= start || y >= start + room {
                continue;
            }
            match p {
                Piece::Chip(c) => self.name(g, dc, c, y, w),
                Piece::Tab(i) => match drag {
                    Some(d) if d.key == self.strip.tabs[i].key => {
                        held = Some((i, (d.mouse - d.grab).clamp(start, (start + room - tall).max(start))));
                    }
                    _ => self.line(g, dc, i, y, w),
                },
            }
        }
        if let Some((i, y)) = held {
            g.panel(rect(6, y, w - 12, TALL - 2), 9, 0x3d3654);
            self.line(g, dc, i, y, w);
        }
        // Covers the tabs that reach past the ends.
        g.panel(rect(0, bar(), w, HEAD), 0, BG);
        g.panel(rect(0, start + room, w, (h - start - room).max(0)), 0, BG);
        g.panel(rect(w - 1, bar(), 1, h - bar()), 0, 0x2a2734);
        if all > room {
            let tall = (room * room / all).max(24);
            let y = start + (room - tall) * roll / (all - room).max(1);
            g.panel(rect(w - 4, y, 3, tall), 1, 0x5b5470);
        }
        let new = rect(6, bar() + 6, if slim() { w - 12 } else { w - 48 }, 32);
        if slim() {
            self.button(g, new, Run(New), 0xe710, 14);
            return;
        }
        if self.add(new, Run(New)) {
            g.panel(new, 9, darkus::PANEL);
        }
        g.glyph(rect(14, bar() + 6, 20, 32), 0xe710, 13, 0xd6d2e1);
        text(dc, rect(42, bar() + 6, w - 94, 31), "New tab", 13, 600, 0xd6d2e1, false);
        self.button(g, rect(w - 39, bar() + 7, 30, 30), Run(Utility(panel::TABS)), 0xe721, 12);
    }
    unsafe fn name(&mut self, g: &Canvas, dc: HDC, c: usize, y: i32, w: i32) {
        let chip = self.strip.chips[c].clone();
        let color = COLORS[chip.group.color as usize % 8];
        let hot = self.add(inside(6, y, w - 12, NAME), Folder(chip.group.id));
        if hot {
            g.panel(rect(6, y + 1, w - 12, NAME - 3), 9, darkus::PANEL);
        }
        if slim() {
            g.panel(rect(w / 2 - 12, y + 7, 24, 19), 7, color);
            let n = chip.count.to_string();
            text(dc, rect(w / 2 - 12, y + 7, 24, 18), &n, 12, 650, 0x15131c, true);
            return;
        }
        let unnamed = chip.group.name.is_empty();
        let name = if unnamed { format!("{} {}", chip.count, if chip.count == 1 { "tab" } else { "tabs" }) } else { chip.group.name };
        let wide = (suggest::measure(dc, &name, 12, 650) + 18).min(w - 60);
        g.panel(rect(12, y + 6, wide, 21), 7, color);
        text(dc, rect(12 + 8, y + 6, wide - 12, 20), &name, 12, 650, 0x15131c, false);
        // Points down while the tabs of the group show.
        g.glyph(rect(w - 37, y + 2, 26, 29), if chip.group.folded { 0xe76c } else { 0xe70d }, 9, 0xbab4cb);
    }
    unsafe fn line(&mut self, g: &Canvas, dc: HDC, i: usize, y: i32, w: i32) {
        let t = self.strip.tabs[i].clone();
        let front = i == self.at;
        let slim = slim();
        let hovered = self.hover.is_some_and(|h| {
            matches!(self.last.get(h), Some(Run(Select(n) | CloseAt(n)) | Sound(n)) if *n == i)
        });
        let cross = !slim && !t.pinned && (front || hovered);
        let noisy = !slim && (t.playing || t.muted);
        let used = if cross { 30 } else { 0 } + if noisy { 25 } else { 0 };
        let hot = self.add(inside(6, y, w - 12 - used, TALL), Run(Select(i)));
        let color = self.strip.chips.iter().find(|c| c.group.id == t.group).map(|c| COLORS[c.group.color as usize % 8]);
        if front || hot || hovered {
            g.panel(rect(6, y + 1, w - 12, TALL - 3), 9, if front { 0x302c3e } else { darkus::PANEL });
        }
        if let Some(c) = color {
            g.panel(rect(2, y, 2, TALL), 0, c);
        }
        if front {
            g.panel(rect(6, y + 11, 3, TALL - 23), 1, color.unwrap_or(accent()));
        }
        let left = if slim { w / 2 - 9 } else { 17 };
        t.icon(g, left, y + 9);
        if slim {
            if t.playing || t.muted {
                g.panel(rect(left + 9, y + 17, 14, 14), 7, 0x302c3e);
                g.glyph(rect(left + 9, y + 17, 14, 14), if t.muted { 0xe74f } else { 0xe767 }, 9, WHITE);
            }
            return;
        }
        let pin = if t.pinned { 22 } else { 0 };
        let color = match (front, t.asleep) {
            (true, _) => WHITE,
            (_, true) => 0x8f899e,
            _ => 0xc7c1d8,
        };
        text(dc, rect(44, y, (w - 58 - used - pin).max(1), TALL - 1), &t.name, 13, 500, color, false);
        if t.pinned {
            g.glyph(rect(w - 34 - used, y + 5, 22, 26), 0xe718, 11, 0x8f899e);
        }
        if noisy {
            let x = w - if cross { 61 } else { 36 };
            self.button(g, inside(x, y + 6, 24, 24), Sound(i), if t.muted { 0xe74f } else { 0xe767 }, 12);
        }
        if cross {
            self.button(g, inside(w - 35, y + 6, 24, 24), Run(CloseAt(i)), 0xe711, 10);
        }
    }
    unsafe fn chip(&mut self, g: &Canvas, dc: HDC, c: usize, x: i32, wide: i32, end: i32) {
        let chip = self.strip.chips[c].clone();
        let color = COLORS[chip.group.color as usize % 8];
        let hot = self.add(cut(x, 5, wide, 32, end), Folder(chip.group.id));
        let r = rect(x + 2, 11, wide - 6, 20);
        if chip.group.name.is_empty() && !chip.group.folded {
            g.panel(rect(x + wide / 2 - 7, 14, 14, 14), 7, color);
        } else {
            g.panel(r, 7, color);
            let name = if chip.group.name.is_empty() { chip.count.to_string() } else { chip.group.name };
            text(dc, r, &name, 12, 650, 0x15131c, true);
        }
        if hot {
            g.panel(rect(x + 4, 34, wide - 10, 2), 1, color);
        }
        if chip.group.folded && !hot {
            g.panel(rect(x + wide / 2 - 6, 34, 8, 2), 1, color);
        }
    }
    unsafe fn tab(&mut self, g: &Canvas, dc: HDC, i: usize, x: i32, wide: i32, end: i32) {
        let t = self.strip.tabs[i].clone();
        let front = i == self.at;
        // Small tabs show the cross only where it is needed.
        let hovered = self.hover.is_some_and(|h| {
            matches!(self.last.get(h), Some(Run(Select(n) | CloseAt(n)) | Sound(n)) if *n == i)
        });
        let cross = !t.pinned && (wide >= 118 || front || hovered);
        let noisy = !t.pinned && (t.playing || t.muted) && wide >= 100;
        let used = if cross { 31 } else { 6 } + if noisy { 24 } else { 0 };
        let hot = self.add(cut(x, 5, wide - used, 32, end), Run(Select(i)));
        let color = self.strip.chips.iter().find(|c| c.group.id == t.group).map(|c| COLORS[c.group.color as usize % 8]);
        if front || hot || hovered {
            g.panel(rect(x, 5, wide - 3, 32), 9, if front { 0x302c3e } else { darkus::PANEL });
        }
        if let Some(c) = color {
            g.panel(rect(x, 36, wide, 2), 0, c);
        }
        if front {
            g.panel(rect(x + wide / 2 - 16, 35, 32, 3), 2, color.unwrap_or(accent()));
        }
        let left = if t.pinned { x + (PIN - 21) / 2 } else { x + 11 };
        t.icon(g, left, 12);
        if t.pinned {
            if t.playing || t.muted {
                g.panel(rect(left + 9, 20, 14, 14), 7, 0x302c3e);
                g.glyph(rect(left + 9, 20, 14, 14), if t.muted { 0xe74f } else { 0xe767 }, 9, WHITE);
            }
            return;
        }
        text(
            dc,
            rect(x + 37, 4, wide - 37 - used.max(12), 33),
            &t.name,
            13,
            500,
            match (front, t.asleep) {
                (true, _) => WHITE,
                (_, true) => 0x8f899e,
                _ => 0xc7c1d8,
            },
            false,
        );
        if noisy {
            let at = x + wide - if cross { 54 } else { 28 };
            self.button(g, cut(at, 9, 22, 24, end), Sound(i), if t.muted { 0xe74f } else { 0xe767 }, 12);
        }
        if cross {
            self.button(g, cut(x + wide - 32, 9, 24, 24, end), Run(CloseAt(i)), 0xe711, 10);
        }
    }
}
// The part of a piece that shows between the ends of the row.
fn cut(x: i32, y: i32, w: i32, h: i32, end: i32) -> RECT {
    let (l, r) = (x.max(LEFT), (x + w).min(end));
    rect(l, y, (r - l).max(0), h)
}
// The part of a piece that shows between the ends of the list.
fn inside(x: i32, y: i32, w: i32, h: i32) -> RECT {
    let (start, room) = span();
    let (t, b) = (y.max(start), (y + h).min(start + room));
    rect(x, t, w, (b - t).max(0))
}
impl Item {
    // The icon of the site, or the sign of ViewZero when there is none.
    pub unsafe fn icon(&self, g: &Canvas, x: i32, y: i32) {
        ICONS.with_borrow(|list| match list.iter().find(|i| i.0 == self.host && !self.host.is_empty()) {
            Some((_, icon, _)) => g.image(icon.0, x, y, 18),
            None => g.mark(x, y, 18),
        });
    }
}
pub unsafe fn install(web: &ICoreWebView2, id: u64) -> WinResult<()> {
    let mut token = 0;
    web.cast::<ICoreWebView2_8>()?.add_IsDocumentPlayingAudioChanged(
        &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
            if let Some(w) = w {
                post(Event::Playing(id, audible(&w)));
            }
            Ok(())
        })),
        &mut token,
    )?;
    // An older engine only lacks the icons.
    let Ok(web) = web.cast::<ICoreWebView2_15>() else { return Ok(()) };
    web.add_FaviconChanged(
        &FaviconChangedEventHandler::create(Box::new(|w, _| {
            let Some(w) = w else { return Ok(()) };
            let (mut icon, mut page) = (PWSTR::null(), PWSTR::null());
            let w = w.cast::<ICoreWebView2_15>()?;
            w.FaviconUri(&mut icon)?;
            w.Source(&mut page)?;
            let page = host(&take_pwstr(page));
            if take_pwstr(icon).is_empty() || page.is_empty() {
                return Ok(());
            }
            w.GetFavicon(
                COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                &GetFaviconCompletedHandler::create(Box::new(move |_, data| {
                    if let Some((raw, icon)) = data.and_then(|d| Some((bytes(&d), small(&d)?))) {
                        marks::icon(&page, &raw);
                        ICONS.with_borrow_mut(|list| {
                            list.retain(|i| i.0 != page);
                            if list.len() >= 200 {
                                list.remove(0);
                            }
                            list.push((page, icon, raw));
                        });
                        redraw();
                    }
                    Ok(())
                })),
            )
        })),
        &mut token,
    )
}
// Keeps a copy in the size that is drawn, not the whole picture of the site.
unsafe fn small(data: &IStream) -> Option<Icon> {
    let mut full = null_mut();
    if gp::GdipCreateBitmapFromStream(data.as_raw(), &mut full) != 0 {
        return None;
    }
    let full = Icon(full);
    let n = px(18);
    let mut out = null_mut();
    // 0x26200a: 32 bits for each point, with transparency.
    if gp::GdipCreateBitmapFromScan0(n, n, 0, 0x26200a, null(), &mut out) != 0 {
        return None;
    }
    let out = Icon(out);
    let mut g = null_mut();
    if gp::GdipGetImageGraphicsContext(out.0.cast(), &mut g) != 0 {
        return None;
    }
    // 7: the best quality. 4: without half a point of shift at the edges.
    gp::GdipSetInterpolationMode(g, 7);
    gp::GdipSetPixelOffsetMode(g, 4);
    let ok = gp::GdipDrawImageRectI(g, full.0.cast(), 0, 0, n, n) == 0;
    gp::GdipDeleteGraphics(g);
    ok.then_some(out)
}
pub fn forget() {
    ICONS.take();
}

// ---- Moving tabs with the mouse
fn to(x: i32) -> i32 {
    x * 96 / SCALE.get()
}
// The direction in which the tabs follow each other.
fn along(x: i32, y: i32) -> i32 {
    if upright() { y } else { x }
}
// The wheel moves the tabs while the pointer is over them.
pub fn over(at: POINT) -> bool {
    if upright() { at.x < px(side()) && at.y >= px(bar()) } else { at.y < px(40) }
}
pub fn press(at: POINT, action: Option<Action>) {
    let Some(Run(Select(i))) = action else { return };
    let x = along(at.x, at.y);
    let start = span().0;
    SCREEN.with_borrow_mut(|s| {
        let (list, _) = s.strip.places();
        let Some((_, left, _)) = list.into_iter().find(|p| p.0 == Piece::Tab(i)) else { return };
        s.strip.drag = Some(Drag {
            key: s.strip.tabs[i].key,
            from: to(x),
            grab: to(x) - (start + left - s.strip.roll),
            mouse: to(x),
            moving: false,
        });
    });
    unsafe { SetCapture(hwnd()) };
}
pub fn moved(x: i32, y: i32) -> bool {
    let Some(mut d) = SCREEN.with_borrow(|s| s.strip.drag) else { return false };
    let x = along(x, y);
    let start = span().0;
    let begin = !d.moving && (to(x) - d.from).abs() > 6;
    d.mouse = to(x);
    d.moving |= begin;
    SCREEN.with_borrow_mut(|s| s.strip.drag = Some(d));
    if begin {
        if let Some(i) = SCREEN.with_borrow(|s| s.strip.tabs.iter().position(|t| t.key == d.key)) {
            command(Select(i));
        }
    }
    if !d.moving {
        return true;
    }
    // Follow the pointer one place at a time.
    for _ in 0..60 {
        let (step, before) = SCREEN.with_borrow(|s| {
            let (list, _) = s.strip.places();
            let at = list.iter().position(|p| matches!(p.0, Piece::Tab(i) if s.strip.tabs[i].key == d.key));
            let Some(at) = at else { return (None, (0, 0)) };
            let Piece::Tab(i) = list[at].0 else { return (None, (0, 0)) };
            let want = d.mouse - d.grab - start + s.strip.roll - list[at].1;
            let own = s.strip.tabs[i].group;
            // How far to go before the tab changes place with this neighbour.
            let far = |next: Option<usize>| match next.and_then(|n| list.get(n)) {
                Some((Piece::Tab(n), _, wide)) if s.strip.tabs[*n].group == own => wide / 2,
                Some((Piece::Tab(_), ..)) => 14,
                Some((Piece::Chip(_), _, wide)) => wide / 2 + 4,
                None if own != 0 => 14,
                None => i32::MAX,
            };
            let step = if want > 0 && want > far(Some(at + 1)) {
                Some(true)
            } else if want < 0 && -want > far(at.checked_sub(1)) {
                Some(false)
            } else {
                None
            };
            (step, (i, own))
        });
        let Some(right) = step else { break };
        dispatch(Event::Tabs(Do::Step(d.key, right)));
        let after = SCREEN.with_borrow(|s| {
            s.strip.tabs.iter().position(|t| t.key == d.key).map(|i| (i, s.strip.tabs[i].group))
        });
        if after == Some(before) {
            break;
        }
    }
    redraw();
    true
}
// Returns true when the button was used to move a tab, so it is not a click.
pub fn release() -> bool {
    let drag = SCREEN.with_borrow_mut(|s| s.strip.drag.take());
    if drag.is_some() {
        unsafe { ReleaseCapture() };
        redraw();
    }
    drag.is_some_and(|d| d.moving)
}
// ---- The edge between the list and the page
pub fn on_edge(x: i32, y: i32) -> bool {
    let wide = px(side());
    wide > 0 && y >= px(bar()) && x >= wide - px(EDGE) && x < wide
}
pub fn press_edge(x: i32, y: i32) -> bool {
    let on = on_edge(x, y);
    if on {
        PULL.set(true);
        unsafe { SetCapture(hwnd()) };
    }
    on
}
pub fn moved_edge(x: i32) -> bool {
    if PULL.get() {
        let wide = fair(to(x));
        if SIDE.replace(wide) != wide {
            layout();
        }
    }
    PULL.get()
}
pub fn release_edge() -> bool {
    let was = PULL.replace(false);
    if was {
        unsafe { ReleaseCapture() };
        store::put("tabs_width", SIDE.get() as i64);
    }
    was
}
pub fn wheel(delta: i32) {
    SCREEN.with_borrow_mut(|s| s.strip.roll -= delta * 2 / 3);
    redraw();
}

// ---- The menu of a tab
pub fn menu(action: Option<Action>, at: POINT) -> bool {
    match action {
        Some(Run(Select(i) | CloseAt(i)) | Sound(i)) => {
            panel::context(entries(i), at);
            true
        }
        Some(Folder(id)) => {
            panel::group(id);
            true
        }
        _ => false,
    }
}
fn entries(i: usize) -> Vec<site::Entry> {
    use site::{Entry, Pick};
    let (tab, chips, last, others) = SCREEN.with_borrow(|s| {
        let t = &s.strip.tabs;
        let loose = |n: &usize| !t[*n].pinned;
        (
            t.get(i).cloned(),
            s.strip.chips.clone(),
            !(i + 1..t.len()).any(|n| loose(&n)),
            (0..t.len()).any(|n| n != i && loose(&n)),
        )
    });
    let Some(t) = tab else { return vec![] };
    let item = |label: &str, icon: u16, key: &str, enabled: bool, pick: Pick| Entry::Item {
        label: label.into(),
        key: key.into(),
        icon,
        enabled,
        pick,
    };
    let act = |label: &str, icon: u16, enabled: bool, what: Do| item(label, icon, "", enabled, Pick::Tabs(what));
    let k = t.key;
    let mut out = vec![
        act("Reload", 0xe72c, true, Do::Reload(k)),
        act("Duplicate", 0xe8c8, true, Do::Copy(k)),
        act(if t.pinned { "Unpin tab" } else { "Pin tab" }, 0xe718, true, Do::Pin(k)),
        act(if t.muted { "Unmute tab" } else { "Mute tab" }, if t.muted { 0xe767 } else { 0xe74f }, true, Do::Mute(k)),
        Entry::Line,
    ];
    let others_groups: Vec<_> = chips.iter().filter(|c| c.group.id != t.group).collect();
    if others_groups.is_empty() {
        out.push(act("Add to new group", 0xecc8, true, Do::Join(k, 0)));
    } else {
        let mut list = vec![act("New group", 0xe710, true, Do::Join(k, 0)), Entry::Line];
        for c in others_groups {
            let name = if c.group.name.is_empty() {
                format!("Group with {} {}", c.count, if c.count == 1 { "tab" } else { "tabs" })
            } else {
                c.group.name.clone()
            };
            list.push(act(&name, 0xe8ec, true, Do::Join(k, c.group.id)));
        }
        out.push(item("Add to group", 0xecc8, "›", true, Pick::More(list)));
    }
    if t.group != 0 {
        out.push(act("Remove from group", 0xe738, true, Do::Leave(k)));
    }
    out.extend([
        Entry::Line,
        act("Close tab", 0xe711, true, Do::Close(k)),
        act("Close other tabs", 0, others, Do::Others(k)),
        act(if upright() { "Close tabs below" } else { "Close tabs to the right" }, 0, !last, Do::Right(k)),
        item("Reopen closed tab", 0xe7a7, "Ctrl+Shift+T", true, Pick::Reopen),
        Entry::Line,
        item(if upright() { "Show tabs at the top" } else { "Show tabs at the side" }, 0xe8a0, "", true, Pick::Tool(panel::TURN)),
    ]);
    out
}
pub fn group(id: u32) -> Option<Chip> {
    SCREEN.with_borrow(|s| s.strip.chips.iter().find(|c| c.group.id == id).cloned())
}
// Where the name of a group is, to open its menu below it.
pub fn chip_place(id: u32) -> (i32, i32) {
    SCREEN.with_borrow(|s| {
        let (list, _) = s.strip.places();
        let x = list.iter().find(|p| matches!(p.0, Piece::Chip(c) if s.strip.chips[c].group.id == id));
        let at = span().0 + x.map_or(0, |p| p.1 - s.strip.roll);
        if upright() { (12, at + NAME) } else { (at, 42) }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn strip(n: usize, pinned: usize, group: std::ops::Range<usize>, folded: bool) -> Strip {
        Strip {
            tabs: (0..n)
                .map(|i| Item {
                    key: i as u64 + 1,
                    name: String::new(),
                    host: String::new(),
                    pinned: i < pinned,
                    muted: false,
                    playing: false,
                    asleep: false,
                    group: group.contains(&i) as u32,
                })
                .collect(),
            chips: vec![Chip {
                group: Group { id: 1, name: String::new(), color: 1, folded },
                wide: 30,
                count: group.len(),
            }],
            ..Strip::default()
        }
    }
    const ROOM: i32 = 1140 - LEFT - RIGHT;
    #[test]
    fn tabs_stand_in_a_list() {
        let (list, all) = strip(12, 2, 4..6, false).arrange(600, true);
        assert_eq!((list.len(), all, list[4].2), (13, 12 * TALL + NAME, NAME));
        assert!(list.windows(2).all(|p| p[0].1 + p[0].2 == p[1].1));
        let mut s = strip(40, 0, 0..0, false);
        let (list, all) = s.arrange(600, true);
        (s.at, s.reveal) = (39, true);
        assert_eq!(s.settle(&list, all, 600), all - 600);
        assert_eq!((fair(60), fair(200), fair(999)), (SLIM, 200, WIDEST));
    }
    #[test]
    fn tabs_share_the_row() {
        let (list, all) = strip(3, 0, 0..0, false).arrange(ROOM, false);
        assert_eq!((list.len(), all, list[0].2), (3, 3 * MOST, MOST));
        let (list, all) = strip(12, 2, 4..6, false).arrange(ROOM, false);
        assert_eq!((list.len(), list[4].0, list[0].2), (13, Piece::Chip(0), PIN));
        assert!(all <= ROOM);
        // Too many to show them all.
        let (list, all) = strip(40, 0, 0..0, false).arrange(ROOM, false);
        assert_eq!((list[39].2, all), (LEAST, 40 * LEAST));
        let (list, _) = strip(6, 0, 1..5, true).arrange(ROOM, false);
        assert_eq!(list.iter().map(|p| p.0).collect::<Vec<_>>(), [Piece::Tab(0), Piece::Chip(0), Piece::Tab(5)]);
    }
}
