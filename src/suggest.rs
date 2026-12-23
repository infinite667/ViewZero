// Suggestions below the address bar. History and bookmarks come from this PC. Searches come from
// the search engine that is in use, and only for text that would be a search anyway.
use super::*;
use darkus::{accent, font, rect, rgb, text, Canvas};
use std::sync::Mutex;
use windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W;
pub const CHANGED: u32 = WM_APP + 17;
pub const ASK_TIMER: usize = 12;
const ROW: i32 = 38;
const WHITE: u32 = 0xf8f7ff;
const MUTED: u32 = 0xa39eaf;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visits: i32,
    pub bookmark: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Page,
    Bookmark,
    Address,
    Search,
}
#[derive(Clone, Debug)]
struct Row {
    kind: Kind,
    label: String,
    detail: String,
    // Where it goes, and what the address bar shows for it.
    url: String,
    typed: String,
    // The saved entry that the × deletes. Zero when there is none.
    id: i64,
}
#[derive(Default)]
struct List {
    win: HWND,
    edit: HWND,
    rows: Vec<Row>,
    at: Option<usize>,
    hover: Option<(usize, bool)>,
    typed: String,
    // The first row is already completed in the address bar.
    completed: bool,
    online: (String, Vec<String>),
}
thread_local! {
    static LIST: RefCell<List> = RefCell::default();
    static BUSY: Cell<bool> = const { Cell::new(false) };
}
static NEWS: Mutex<Option<(String, Vec<String>)>> = Mutex::new(None);

pub fn plain(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |p| p.1);
    let s = s.strip_prefix("www.").unwrap_or(s);
    match s.strip_suffix('/') {
        Some(host) if !host.contains('/') => host,
        _ => s,
    }
}
fn score(typed: &str, f: &Found) -> Option<i32> {
    let (addr, title) = (plain(&f.url).to_lowercase(), f.title.to_lowercase());
    if !typed.split_whitespace().all(|w| addr.contains(w) || title.contains(w)) {
        return None;
    }
    let host = addr.split('/').next().unwrap_or_default();
    let near = if addr.starts_with(typed) {
        100
    } else if host.split('.').any(|part| part.starts_with(typed)) {
        60
    } else if title.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(typed))
        || title.starts_with(typed)
    {
        40
    } else {
        0
    };
    let main = if addr.contains('/') { 0 } else { 15 };
    Some(near + main + 2 * f.visits.min(20) + 10 * f.bookmark as i32 - (addr.len() as i32 / 20).min(8))
}
// The best matches first. Of equal ones the latest wins.
pub fn best(typed: &str, all: Vec<Found>) -> Vec<Found> {
    let typed = plain(typed.trim()).to_lowercase();
    if typed.is_empty() {
        return vec![];
    }
    let mut rated: Vec<_> = all.into_iter().filter_map(|f| Some((score(&typed, &f)?, f))).collect();
    rated.sort_by_key(|r| -r.0);
    let mut out: Vec<Found> = vec![];
    for (_, f) in rated {
        if !out.iter().any(|o| plain(&o.url) == plain(&f.url)) {
            out.push(f);
        }
    }
    out
}
// The rest of the address that the person is most likely typing, and where it leads.
pub fn complete(typed: &str, best: &[Found]) -> Option<(String, String)> {
    let start = typed.to_lowercase();
    if start.is_empty() || start.contains(char::is_whitespace) || start.contains("://") {
        return None;
    }
    best.iter().find_map(|f| {
        let addr = plain(&f.url);
        // With "www." typed the address has to have it too.
        let full = if start.starts_with("www.") { f.url.split_once("://")?.1 } else { addr };
        if !full.to_lowercase().starts_with(&start) || !full.is_char_boundary(start.len()) {
            return None;
        }
        if start.contains('/') {
            return Some((full.trim_end_matches('/').get(start.len()..)?.into(), f.url.clone()));
        }
        let host = full.split(['/', '?', '#']).next()?;
        let parsed = url::Url::parse(&f.url).ok()?;
        let origin = format!("{}://{}/", parsed.scheme(), f.url.split_once("://")?.1.split(['/', '?', '#']).next()?);
        Some((host.get(start.len()..)?.into(), origin))
    })
}
fn search(q: &str) -> String {
    let mut u = url::Url::parse(provider()).unwrap();
    u.query_pairs_mut().append_pair("q", q);
    u.into()
}
fn engine() -> &'static str {
    if store::pref("duck") {
        "DuckDuckGo"
    } else {
        "Google"
    }
}
fn build(typed: &str, online: &[String], grew: bool) -> (Vec<Row>, Option<String>) {
    let mut all = store::matching(plain(typed));
    for (title, url) in crate::browser::LINKS {
        all.push(Found { id: 0, url: url.into(), title: title.into(), visits: 0, bookmark: false });
    }
    let found = best(typed, all);
    let mut rows = vec![];
    let done = if grew { complete(typed, &found) } else { None };
    if let Some((rest, url)) = &done {
        let same = found.iter().find(|f| plain(&f.url) == plain(url));
        let addr = plain(url).trim_end_matches('/').to_string();
        rows.push(Row {
            kind: if same.is_some_and(|f| f.bookmark) { Kind::Bookmark } else { Kind::Page },
            label: same.map(|f| f.title.clone()).filter(|t| !t.is_empty()).unwrap_or(addr.clone()),
            detail: addr,
            url: url.clone(),
            typed: format!("{typed}{rest}"),
            id: same.map_or(0, |f| f.id),
        });
    }
    match crate::browser::resolve(typed) {
        Some(url) if !url.starts_with(provider()) || typed.contains("://") => rows.push(Row {
            kind: Kind::Address,
            label: typed.into(),
            detail: "Open this address".into(),
            url,
            typed: typed.into(),
            id: 0,
        }),
        _ => rows.push(Row {
            kind: Kind::Search,
            label: typed.into(),
            detail: format!("{} Search", engine()),
            url: search(typed),
            typed: typed.into(),
            id: 0,
        }),
    }
    for s in online.iter().take(if found.is_empty() { 7 } else { 4 }) {
        rows.push(Row {
            kind: Kind::Search,
            label: s.clone(),
            detail: String::new(),
            url: search(s),
            typed: s.clone(),
            id: 0,
        });
    }
    let first = done.as_ref().map(|d| plain(&d.1).to_string());
    for f in found.iter().filter(|f| Some(plain(&f.url)) != first.as_deref()).take(9usize.saturating_sub(rows.len())) {
        let addr = plain(&f.url).to_string();
        rows.push(Row {
            kind: if f.bookmark { Kind::Bookmark } else { Kind::Page },
            label: if f.title.is_empty() { addr.clone() } else { f.title.clone() },
            typed: addr.clone(),
            detail: addr,
            url: f.url.clone(),
            id: f.id,
        });
    }
    (rows, done.map(|d| d.0))
}
unsafe fn content(edit: HWND) -> String {
    let mut buf = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
// Called after the person changed the text, never for text that ViewZero puts there.
pub unsafe fn changed(edit: HWND, grew: bool) {
    let typed = content(edit);
    if typed.trim().is_empty() || typed.len() > 300 {
        return hide();
    }
    let (mut from, mut to) = (0u32, 0u32);
    SendMessageW(edit, 0xb0, &mut from as *mut u32 as usize, &mut to as *mut u32 as isize);
    let length = typed.encode_utf16().count();
    let online = LIST.with_borrow(|l| if fits(&l.online.0, &typed) { l.online.1.clone() } else { vec![] });
    let (rows, rest) = build(&typed, &online, grew && to as usize == length);
    if let Some(rest) = rest.as_ref().filter(|r| !r.is_empty()) {
        SetWindowTextW(edit, wide(&format!("{typed}{rest}")).as_ptr());
        // The caret stays where the person types, so the next letter replaces the rest.
        SendMessageW(edit, 0xb1, length + rest.encode_utf16().count(), length as isize);
    }
    LIST.with_borrow_mut(|l| {
        (l.rows, l.typed, l.edit, l.at, l.hover) = (rows, typed.clone(), edit, None, None);
        l.completed = rest.is_some();
    });
    show();
    if wanted(&typed) {
        SetTimer(hwnd(), ASK_TIMER, 130, None);
    }
}
fn fits(asked: &str, typed: &str) -> bool {
    !asked.is_empty() && typed.starts_with(asked)
}
// Addresses stay on this PC, and private windows never ask.
fn wanted(typed: &str) -> bool {
    let q = typed.trim();
    !private()
        && store::pref("suggest")
        && (2..=100).contains(&q.chars().count())
        && !q.contains("://")
        && crate::browser::resolve(q).is_some_and(|u| u.starts_with(provider()))
}
pub fn ask() {
    unsafe { KillTimer(hwnd(), ASK_TIMER) };
    let typed = LIST.with_borrow(|l| l.typed.trim().to_string());
    if LIST.with_borrow(|l| l.win.is_null() || l.online.0 == typed) || !wanted(&typed) || BUSY.replace(true) {
        return;
    }
    let (host, path) = if store::pref("duck") {
        ("duckduckgo.com", "/ac/?type=list")
    } else {
        ("www.google.com", "/complete/search?client=firefox&ie=utf-8&oe=utf-8")
    };
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let route = format!("{path}&{}", query.append_pair("q", &typed).finish());
    let window = hwnd() as usize;
    std::thread::spawn(move || {
        let data = unsafe { lists::download(host, 443, &route, false, 65536, &|_| {}) };
        *NEWS.lock().unwrap() = Some((typed, data.map(|d| parse(&d)).unwrap_or_default()));
        unsafe { PostMessageW(window as HWND, CHANGED, 0, 0) };
    });
}
fn parse(data: &[u8]) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(data).unwrap_or_default();
    let words = v[1].as_array().into_iter().flatten().filter_map(|s| s.as_str());
    words.filter(|s| s.len() <= 120 && crate::browser::clean(s)).take(10).map(str::to_owned).collect()
}
pub fn news() {
    BUSY.set(false);
    let Some((asked, mut words)) = NEWS.lock().unwrap().take() else { return };
    words.retain(|w| !w.eq_ignore_ascii_case(&asked));
    let typed = LIST.with_borrow_mut(|l| {
        l.online = (asked.clone(), words);
        l.typed.clone()
    });
    // The rows must not move under a choice.
    let ready = LIST.with_borrow(|l| !l.win.is_null() && l.at.is_none());
    if ready && fits(&asked, typed.trim()) {
        let (online, completed) = LIST.with_borrow(|l| (l.online.1.clone(), l.completed));
        let rows = build(&typed, &online, completed).0;
        LIST.with_borrow_mut(|l| l.rows = rows);
        unsafe { show() };
    }
    if ready && asked != typed.trim() {
        // The person typed on while the answer was under way.
        ask();
    }
}
pub fn hide() {
    let win = LIST.with_borrow_mut(|l| {
        (l.at, l.hover) = (None, None);
        l.rows.clear();
        std::mem::replace(&mut l.win, null_mut())
    });
    if !win.is_null() {
        unsafe { DestroyWindow(win) };
    }
}
// Returns true when the key was for the list.
pub unsafe fn key(edit: HWND, key: u32) -> bool {
    let (open, rows) = LIST.with_borrow(|l| (!l.win.is_null() && l.edit == edit, l.rows.len()));
    if !open || rows == 0 {
        return false;
    }
    match key {
        13 => {
            let row = LIST.with_borrow(|l| l.at.map(|i| l.rows[i].clone()));
            let Some(row) = row else {
                hide();
                return false;
            };
            go(row);
        }
        27 => {
            let typed = LIST.with_borrow(|l| l.typed.clone());
            hide();
            fill(edit, &typed);
        }
        38 | 40 => {
            let shown = LIST.with_borrow_mut(|l| {
                // The completed first row counts as chosen already.
                let at = l.at.or((l.completed && key == 40).then_some(0));
                l.at = match (at, key) {
                    (None, 40) => Some(0),
                    (None, _) => Some(rows - 1),
                    (Some(i), 40) => (i + 1 < rows).then_some(i + 1),
                    (Some(i), _) => i.checked_sub(1),
                };
                l.completed = false;
                l.at.map_or(l.typed.clone(), |i| l.rows[i].typed.clone())
            });
            fill(edit, &shown);
            InvalidateRect(LIST.with_borrow(|l| l.win), null(), 0);
        }
        _ => return false,
    }
    true
}
unsafe fn fill(edit: HWND, s: &str) {
    SetWindowTextW(edit, wide(s).as_ptr());
    SendMessageW(edit, 0xb1, 32000, 32000);
}
unsafe fn go(row: Row) {
    hide();
    SetFocus(hwnd());
    dispatch(Event::Input(row.url));
}
unsafe fn show() {
    let (w, h) = dimensions();
    let (edit, rows, old) = LIST.with_borrow(|l| (l.edit, l.rows.len() as i32, l.win));
    let (x, y, width) = if edit == SEARCH.get() {
        (w / 2 - 268, center(h) + 31, 536)
    } else {
        let (x, width) = address_box(w);
        (x, 84, width)
    };
    let mut at = POINT { x: px(x), y: px(y) };
    ClientToScreen(hwnd(), &mut at);
    let mut win = old;
    if win.is_null() {
        let class = windows::core::w!("ViewZeroSuggestions").0;
        let module = GetModuleHandleW(null());
        // Registering it a second time fails, which is fine.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            hInstance: module,
            lpszClassName: class,
            ..Default::default()
        });
        win = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            hwnd(),
            null_mut(),
            module,
            null(),
        );
        if win.is_null() {
            return;
        }
        for (attr, val) in [(20, 1u32), (34, rgb(0x484057)), (33, 2)] {
            DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4);
        }
        LIST.with_borrow_mut(|l| l.win = win);
    }
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOZORDER;
    SetWindowPos(win, null_mut(), at.x, at.y, px(width), px(rows * ROW + 10), flags);
    InvalidateRect(win, null(), 0);
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        // The address bar keeps the keyboard.
        WM_MOUSEACTIVATE => return 3,
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let mut r = RECT::default();
            GetClientRect(win, &mut r);
            let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
            let row = ((y - px(5)).max(0) / px(ROW)) as usize;
            let cross = x > r.right - px(44);
            let hit = LIST.with_borrow(|s| s.rows.get(row).map(|r| (row, cross && r.id != 0)));
            if m == WM_MOUSEMOVE {
                if LIST.with_borrow_mut(|s| std::mem::replace(&mut s.hover, hit) != hit) {
                    InvalidateRect(win, null(), 0);
                }
                return 0;
            }
            let Some((i, delete)) = hit else { return 0 };
            let row = LIST.with_borrow(|s| s.rows[i].clone());
            if delete {
                store::remove(row.id);
                LIST.with_borrow_mut(|s| {
                    s.rows.remove(i);
                    (s.at, s.hover, s.completed) = (None, None, false);
                });
                // The deleted address may be the one that was completed in the address bar.
                let (edit, typed) = LIST.with_borrow(|s| (s.edit, s.typed.clone()));
                fill(edit, &typed);
                show();
            } else {
                go(row);
            }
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
            LIST.with_borrow(|s| paint(s, mem, r.right * 96 / SCALE.get(), r.bottom * 96 / SCALE.get()));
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
pub unsafe fn measure(dc: HDC, s: &str, size: i32, weight: i32) -> i32 {
    let f = font(size, weight);
    let old = SelectObject(dc, f);
    let words: Vec<u16> = s.encode_utf16().collect();
    let mut size = SIZE::default();
    GetTextExtentPoint32W(dc, words.as_ptr(), words.len() as i32, &mut size);
    SelectObject(dc, old);
    DeleteObject(f);
    size.cx * 96 / SCALE.get() + 1
}
unsafe fn paint(s: &List, dc: HDC, w: i32, h: i32) {
    let g = Canvas::new(dc);
    g.panel(rect(0, 0, w + 2, h + 2), 0, 0x16141c);
    for (i, row) in s.rows.iter().enumerate() {
        let y = 5 + i as i32 * ROW;
        let hot = s.hover.is_some_and(|h| h.0 == i);
        let chosen = s.at == Some(i) || (s.at.is_none() && s.completed && i == 0);
        if hot || chosen {
            g.panel(rect(5, y, w - 10, ROW), 8, if chosen { 0x362e45 } else { 0x2a2438 });
        }
        if chosen {
            g.panel(rect(5, y + 9, 3, ROW - 18), 1, accent());
        }
        let icon = match row.kind {
            Kind::Search => 0xe721,
            Kind::Bookmark => 0xe735,
            Kind::Address => 0xe774,
            Kind::Page if row.id == 0 => 0xe774,
            Kind::Page => 0xe81c,
        };
        g.glyph(rect(12, y, 30, ROW), icon, 14, 0xbab4cb);
        let end = w - if row.id != 0 { 48 } else { 14 };
        let mut x = 48;
        let mut part = |s: &str, weight: i32, color: u32, most: i32| {
            let wide = measure(dc, s, 14, weight).min(most.min(end - x)).max(0);
            text(dc, rect(x, y, wide + 1, ROW), s, 14, weight, color, false);
            x += wide;
        };
        // As in other browsers, the part that is new stands out.
        let new = (row.kind == Kind::Search && row.detail.is_empty())
            .then(|| row.label.strip_prefix(s.typed.as_str()))
            .flatten();
        if let Some(new) = new {
            // Windows does not count a space at the end of the first part.
            part(&row.label[..row.label.len() - new.len()], 400, WHITE, 9999);
            part(new, 650, WHITE, 9999);
        } else {
            part(&row.label, 550, WHITE, (w - 80) * 6 / 10);
        }
        if !row.detail.is_empty() && row.detail != row.label {
            part("   -   ", 400, MUTED, 9999);
            let address = matches!(row.kind, Kind::Page | Kind::Bookmark);
            part(&row.detail, 400, if address { accent() } else { MUTED }, 9999);
        }
        if row.id != 0 {
            let over = s.hover == Some((i, true));
            g.glyph(rect(w - 42, y, 30, ROW), 0xe711, 10, if over { WHITE } else { 0x8d869c });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn page(url: &str, title: &str, visits: i32) -> Found {
        Found { id: 1, url: url.into(), title: title.into(), visits, bookmark: false }
    }
    #[test]
    fn best_matches() {
        let all = vec![
            page("https://example.org/a-github-story", "News", 9),
            page("https://github.com/infinite667", "infinite667 (Murat Mehmeti)", 2),
            page("https://github.com/", "GitHub", 5),
            page("https://www.other.net/", "Other", 50),
        ];
        let found = best("gith", all.clone());
        let urls: Vec<_> = found.iter().map(|f| plain(&f.url)).collect();
        assert_eq!(urls, ["github.com", "github.com/infinite667", "example.org/a-github-story"]);
        assert_eq!(best("murat git", all.clone()).len(), 1);
        assert!(best(" ", all).is_empty());
    }
    #[test]
    fn completes_addresses() {
        let all = vec![
            page("https://github.com/infinite667", "", 1),
            page("https://www.example.com/x?y=1", "", 1),
        ];
        let done = |t: &str| complete(t, &best(t, all.clone()));
        assert_eq!(done("Gith"), Some(("ub.com".into(), "https://github.com/".into())));
        assert_eq!(done("exam"), Some(("ple.com".into(), "https://www.example.com/".into())));
        assert_eq!(done("github.com/inf").unwrap().0, "inite667");
        assert_eq!(done("infinite"), None);
        assert_eq!(done("git hub"), None);
    }
    #[test]
    fn reads_answers() {
        assert_eq!(parse(br#"["a",["ab","a c"],[],{"x":1}]"#), ["ab", "a c"]);
        assert!(parse(b"<html>").is_empty());
        assert!(fits("gi", "gith") && !fits("", "gith") && !fits("git", "gi"));
    }
}
