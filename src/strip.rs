// The row of tabs at the top of the window: drawing, dragging, site icons and the menus.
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
    // From the left edge of the tab to the pointer.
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
struct Icon(*mut gp::GpBitmap);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { gp::GdipDisposeImage(self.0.cast()) };
    }
}
thread_local! {
    // By host, so a tab that sleeps keeps its icon. Only in memory.
    static ICONS: RefCell<Vec<(String, Icon)>> = const { RefCell::new(vec![]) };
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
    fn places(&self, w: i32) -> (Vec<(Piece, i32, i32)>, i32) {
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
            Piece::Chip(c) => Some(self.chips[c].wide + 8),
            Piece::Tab(i) => self.tabs[i].pinned.then_some(PIN),
        };
        let taken: i32 = pieces.iter().filter_map(fixed).sum();
        let count = pieces.iter().filter(|p| fixed(p).is_none()).count() as i32;
        let each = ((w - LEFT - RIGHT - taken) / count.max(1)).clamp(LEAST, MOST);
        let mut x = 0;
        let list = pieces
            .into_iter()
            .map(|p| {
                let wide = fixed(&p).unwrap_or(each);
                x += wide;
                (p, x - wide, wide)
            })
            .collect();
        (list, x)
    }
}
impl Screen {
    pub(super) unsafe fn strip(&mut self, g: &Canvas, dc: HDC, w: i32) {
        let (list, all) = self.strip.places(w);
        let room = w - LEFT - RIGHT;
        let over = all > room;
        let s = &mut self.strip;
        if std::mem::take(&mut s.reveal) {
            if let Some((_, x, wide)) = list.iter().find(|p| p.0 == Piece::Tab(s.at)) {
                s.roll = s.roll.clamp((x + wide - room).min(*x), *x);
            }
        }
        s.roll = s.roll.clamp(0, (all - room).max(0));
        let (roll, drag) = (s.roll, s.drag.filter(|d| d.moving));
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
        if !draw_icon(g, &t.host, left, 12) {
            g.mark(left, 12, 18);
        }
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
unsafe fn draw_icon(g: &Canvas, host: &str, x: i32, y: i32) -> bool {
    ICONS.with_borrow(|list| {
        let Some((_, icon)) = list.iter().find(|i| i.0 == host && !host.is_empty()) else {
            return false;
        };
        g.image(icon.0, x, y, 18);
        true
    })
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
                    if let Some(icon) = data.and_then(|d| small(&d)) {
                        ICONS.with_borrow_mut(|list| {
                            list.retain(|i| i.0 != page);
                            if list.len() >= 200 {
                                list.remove(0);
                            }
                            list.push((page, icon));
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
pub fn press(x: i32, action: Option<Action>) {
    let Some(Run(Select(i))) = action else { return };
    let (w, _) = dimensions();
    SCREEN.with_borrow_mut(|s| {
        let (list, _) = s.strip.places(w);
        let Some((_, left, _)) = list.into_iter().find(|p| p.0 == Piece::Tab(i)) else { return };
        s.strip.drag = Some(Drag {
            key: s.strip.tabs[i].key,
            from: to(x),
            grab: to(x) - (LEFT + left - s.strip.roll),
            mouse: to(x),
            moving: false,
        });
    });
    unsafe { SetCapture(hwnd()) };
}
pub fn moved(x: i32) -> bool {
    let Some(mut d) = SCREEN.with_borrow(|s| s.strip.drag) else { return false };
    let (w, _) = dimensions();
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
            let (list, _) = s.strip.places(w);
            let at = list.iter().position(|p| matches!(p.0, Piece::Tab(i) if s.strip.tabs[i].key == d.key));
            let Some(at) = at else { return (None, (0, 0)) };
            let Piece::Tab(i) = list[at].0 else { return (None, (0, 0)) };
            let want = d.mouse - d.grab - LEFT + s.strip.roll - list[at].1;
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
        act("Close tabs to the right", 0, !last, Do::Right(k)),
        item("Reopen closed tab", 0xe7a7, "Ctrl+Shift+T", true, Pick::Reopen),
    ]);
    out
}
pub fn group(id: u32) -> Option<Chip> {
    SCREEN.with_borrow(|s| s.strip.chips.iter().find(|c| c.group.id == id).cloned())
}
// Where the name of a group is, to open its menu below it.
pub fn chip_place(id: u32) -> i32 {
    let (w, _) = dimensions();
    SCREEN.with_borrow(|s| {
        let (list, _) = s.strip.places(w);
        let x = list.iter().find(|p| matches!(p.0, Piece::Chip(c) if s.strip.chips[c].group.id == id));
        LEFT + x.map_or(0, |p| p.1 - s.strip.roll)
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
    #[test]
    fn tabs_share_the_row() {
        let (list, all) = strip(3, 0, 0..0, false).places(1140);
        assert_eq!((list.len(), all, list[0].2), (3, 3 * MOST, MOST));
        let (list, all) = strip(12, 2, 4..6, false).places(1140);
        assert_eq!((list.len(), list[4].0, list[0].2), (13, Piece::Chip(0), PIN));
        assert!(all <= 1140 - LEFT - RIGHT);
        // Too many to show them all.
        let (list, all) = strip(40, 0, 0..0, false).places(1140);
        assert_eq!((list[39].2, all), (LEAST, 40 * LEAST));
        let (list, _) = strip(6, 0, 1..5, true).places(1140);
        assert_eq!(list.iter().map(|p| p.0).collect::<Vec<_>>(), [Piece::Tab(0), Piece::Chip(0), Piece::Tab(5)]);
    }
}
