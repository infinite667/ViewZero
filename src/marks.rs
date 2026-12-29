// The bookmarks bar below the address: site icons and names, the ones that do not fit behind
// the arrows at the right end, and the menu of each.
use super::*;
use std::collections::HashMap;
use Action::*;
pub const HIGH: i32 = 34;
// More never fit into a row or its list.
const SOME: usize = 80;
const WIDEST: i32 = 176;
const LISTED: usize = 20;
#[derive(Clone)]
struct Item {
    url: String,
    name: String,
    host: String,
}
#[derive(Clone, Copy)]
pub enum Do {
    Open,
    Tab,
    First,
    Remove,
}
thread_local! {
    static LIST: RefCell<Vec<Item>> = const { RefCell::new(vec![]) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    // How many fit at the last drawing.
    static FIT: Cell<usize> = const { Cell::new(0) };
    // Saved icons by site. None when there is none.
    static ICONS: RefCell<HashMap<String, Option<strip::Icon>>> = RefCell::default();
}
// How much of the window the bar takes.
pub fn high() -> i32 {
    if SHOWN.get() { HIGH } else { 0 }
}
// Reads the bookmarks and the switch, because drawing asks for them many times.
pub fn settle() {
    let list: Vec<Item> = if store::pref("marks_bar") {
        store::first_marks(SOME)
            .into_iter()
            .map(|(url, title)| {
                let host = crate::shield::hostname(&url);
                let name = if !title.is_empty() {
                    title
                } else if crate::browser::local::local(&url) {
                    crate::browser::local::name(&url)
                } else {
                    host.trim_start_matches("www.").into()
                };
                Item { url, name, host }
            })
            .collect()
    } else {
        vec![]
    };
    SHOWN.set(!list.is_empty());
    LIST.set(list);
}
pub fn changed() {
    store::tidy_icons();
    settle();
    layout();
}
pub fn forget() {
    ICONS.take();
}
// A site told its icon. It is kept only for a bookmark.
pub fn icon(host: &str, png: &[u8]) {
    if !host.is_empty() && LIST.with_borrow(|l| l.iter().any(|m| m.host == host)) && store::keep_icon(host, png) {
        ICONS.with_borrow_mut(|i| i.remove(host));
    }
}
unsafe fn sign(g: &Canvas, host: &str, x: i32, y: i32) {
    if strip::draw_icon(g, host, x, y) {
        return;
    }
    let drawn = ICONS.with_borrow_mut(|all| {
        let icon = all.entry(host.into()).or_insert_with(|| store::icon(host).and_then(|d| strip::from_bytes(&d)));
        icon.as_ref().map(|i| g.image(i.0, x, y, 18)).is_some()
    });
    if !drawn {
        g.glyph(rect(x, y, 18, 18), 0xe774, 13, 0xbab4cb);
    }
}
// Where each piece ends, and how many fit. The arrows need room only when something is left over.
fn fitting(wide: &[i32], room: i32) -> usize {
    if wide.iter().sum::<i32>() <= room {
        return wide.len();
    }
    let mut x = 0;
    wide.iter().take_while(|w| {
        x += **w;
        x <= room - 34
    }).count()
}
impl Screen {
    pub(super) unsafe fn marks(&mut self, g: &Canvas, dc: HDC, w: i32) {
        if !SHOWN.get() {
            return;
        }
        let top = line() + 46;
        g.panel(rect(0, top, w, HIGH), 0, PANEL);
        let list = LIST.with_borrow(Clone::clone);
        let wide: Vec<i32> = list.iter().map(|m| (suggest::measure(dc, &m.name, 13, 500) + 44).min(WIDEST)).collect();
        let n = fitting(&wide, w - 14);
        FIT.set(n);
        let mut x = 7;
        for (i, (m, wide)) in list.iter().zip(wide).take(n).enumerate() {
            let r = rect(x, top + 1, wide - 2, 28);
            let hot = self.add(r, Mark(i));
            if hot {
                g.panel(r, 8, 0x383246);
            }
            sign(g, &m.host, x + 8, top + 6);
            text(dc, rect(x + 32, top + 1, wide - 40, 27), &m.name, 13, 500, if hot { 0xf7f5ff } else { 0xd6d2e1 }, false);
            x += wide;
        }
        if n < list.len() {
            self.button(g, rect(w - 37, top + 1, 30, 28), Mark(MORE), 0xe712, 14);
        }
    }
}
const MORE: usize = usize::MAX;
pub fn click(i: usize) {
    if i == MORE {
        more();
        return;
    }
    let tab = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    middle(i, tab);
}
pub fn middle(i: usize, tab: bool) {
    if let Some(url) = LIST.with_borrow(|l| l.get(i).map(|m| m.url.clone())) {
        run(if tab { Do::Tab } else { Do::Open }, &url);
    }
}
pub fn run(what: Do, url: &str) {
    match what {
        Do::Open => dispatch(Event::Input(url.into())),
        Do::Tab => dispatch(Event::Open(url.into())),
        Do::First => {
            store::first(url);
            changed();
        }
        Do::Remove => {
            store::forget("bookmarks", url);
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &s.url));
            changed();
        }
    }
}
fn item(label: &str, icon: u16, key: &str, pick: site::Pick) -> site::Entry {
    site::Entry::Item { label: label.into(), key: key.into(), icon, enabled: true, pick }
}
fn all() -> site::Entry {
    item("All bookmarks", 0xe734, "Ctrl+Shift+B", site::Pick::Tool(66))
}
// The bookmarks that did not fit.
fn more() {
    let mut out: Vec<_> = LIST.with_borrow(|l| {
        l.iter()
            .skip(FIT.get())
            .take(LISTED)
            .map(|m| item(&m.name.chars().take(34).collect::<String>(), 0xe774, "", site::Pick::Mark(Do::Open, m.url.clone())))
            .collect()
    });
    out.extend([site::Entry::Line, all()]);
    let mut at = POINT { x: px(dimensions().0 - 322 - 7), y: px(bar()) };
    unsafe { ClientToScreen(hwnd(), &mut at) };
    panel::context(out, at);
}
// The right button on a bookmark, or on the free part of the bar.
pub fn menu(action: Option<Action>, y: i32, at: POINT) -> bool {
    if !SHOWN.get() || y < px(line() + 46) || y >= px(bar()) {
        return false;
    }
    let mut out = vec![];
    if let Some(m) = action.and_then(|a| match a {
        Mark(i) => LIST.with_borrow(|l| l.get(i).cloned()),
        _ => None,
    }) {
        let pick = |what| site::Pick::Mark(what, m.url.clone());
        out.extend([
            item("Open", 0xe774, "", pick(Do::Open)),
            item("Open in new tab", 0xe8a7, "", pick(Do::Tab)),
            site::Entry::Line,
            item("Move to the front", 0xe72b, "", pick(Do::First)),
            item("Remove bookmark", 0xe74d, "", pick(Do::Remove)),
            site::Entry::Line,
        ]);
    }
    out.extend([all(), item("Hide bookmarks bar", 0xe711, "", site::Pick::Tool(panel::MARKS))]);
    panel::context(out, at);
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_rest_goes_behind_the_arrows() {
        assert_eq!(fitting(&[100, 100, 100], 300), 3);
        // The third one makes room for the button.
        assert_eq!(fitting(&[100, 100, 100], 299), 2);
        assert_eq!((fitting(&[], 50), fitting(&[176], 100)), (0, 0));
    }
}
