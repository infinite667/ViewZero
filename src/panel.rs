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
    // The right-click menu.
    Context,
    // The question about a torrent.
    Torrent,
    Extensions,
    // What to delete, now or on exit.
    ClearData,
    Import,
    // The question before an extension is added.
    NewExtension,
    // What changed since the last version.
    Notes,
    // The menu at the left of the address, and everything about one site.
    Site,
    SiteSettings,
    // The name and colour of a tab group.
    TabGroup,
    // The menu below the translation button, and its settings.
    Translate,
    Languages,
    // The list behind the key, and the question after a sign-in.
    Logins,
    SaveLogin,
    // The offer to fill in a saved login.
    SignIn,
    Passwords,
    Profiles,
    Shield,
    Appearance,
    Performance,
    Protection,
    Privacy,
    History,
    Bookmarks,
    Downloads,
    // The small list below the button.
    Recent,
    Torrents,
    Keys,
    About,
    Tabs,
}
const NAV: [(Page, u16, &str, &str); 14] = [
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
    (
        Torrents,
        0xe968,
        "Torrents",
        "Torrent progress and finished torrents",
    ),
    (History, 0xe81c, "History", "Recently visited pages"),
    (Bookmarks, 0xe734, "Bookmarks", "Saved sites"),
    (Passwords, 0xe8d7, "Vault", "Your passwords, encrypted on this PC"),
    (Languages, 0xe8c1, "Translation", "Translated on this PC. No page text is sent anywhere"),
    (Profiles, 0xe77b, "Profiles", "Separate browsing, stored only on this PC"),
    (Tabs, 0xe8a9, "Open tabs", "Switch between pages"),
    (Keys, 0xe765, "Shortcuts", "Keyboard controls"),
    (About, 0xe946, "About", "ViewZero for Windows"),
];
#[path = "passwords.rs"]
pub mod passwords;
#[path = "people.rs"]
mod people;
pub const KEY: u32 = 203;
pub const VAULT: u32 = 206;
pub const PROFILES: u32 = 207;
// Opens in a new tab, so ViewZero sees nothing of the payment.
const DONATE: &str = "https://www.paypal.com/paypalme/muratox667";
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
    Engine,
    Update,
    CheckApp,
    Install,
    Visit(String),
    Delete(i64),
    Clear(&'static str),
    ClearOpen,
    ClearTab(bool),
    ClearRange(usize),
    ClearTick(u8),
    ClearStart,
    ClearSave,
    Pause(String),
    Transfer(usize, bool),
    Folder,
    TorrentFolder,
    Reveal(String),
    Pick(usize),
    ExtAdd(String),
    ExtOpen(String),
    ExtOptions(String),
    ExtToggle(String),
    ExtRemove(String),
    ExtUpdate,
    News,
    Language(&'static str),
    Translate(bool),
    LanguageOff(String),
    SiteTab(u8),
    SiteOpen(Option<String>),
    SiteSet(&'static str, permit::Choice),
    SiteReset,
    Vault(passwords::Act),
    Person(people::Act),
    StartOver,
    Tabs(Do),
    ImportOpen(u8),
    ImportPick(usize),
    ImportTick(u8),
    ImportStart,
    SiteDelete,
    ExtYes,
    ExtSkip,
    ExtAll,
    TorrentHere,
    TorrentNo,
    TorrentOther,
    TorrentPress(u64),
    TorrentCancel(u64),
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
    entries: Vec<site::Entry>,
    stamp: Option<Instant>,
    // The version that the notes start after.
    since: i64,
    // The part of the site menu that shows.
    tab: u8,
    group: u32,
    // The form on the Profiles page.
    person: Option<people::Form>,
}
thread_local! {static UI:RefCell<Panel>=RefCell::default();}
// The button on the page of the Chrome Web Store.
pub const ADD: u32 = 200;
pub const SITE: u32 = 201;
pub const TABS: u32 = 202;
// Moves the tabs from the top to the side, or back.
pub const TURN: u32 = 208;
pub const MARKS: u32 = 214;
fn current() -> HWND {
    UI.with_borrow(|s| s.win)
}
// The window that a question belongs to.
pub fn front() -> Option<HWND> {
    let (w, p) = UI.with_borrow(|s| (s.win, s.page));
    (!w.is_null() && !matches!(p, Context | SaveLogin | SignIn)).then_some(w)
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
pub fn shut() {
    hide();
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
        Recent => api::recent(),
        Torrents => store::rows("finished"),
        Bookmarks => store::rows("bookmarks"),
        History => store::rows("history"),
        _ => vec![],
    }
}
// The bottom of the usable screen area around a point, and its right edge.
unsafe fn screen(at: POINT) -> RECT {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
    info.rcWork
}
const MENU_HEIGHT: i32 = 686;
const CLEAR_HEIGHT: i32 = 494;
pub fn context(entries: Vec<site::Entry>, mut at: POINT) {
    unsafe {
        let tall: i32 = entries
            .iter()
            .map(|e| if matches!(e, site::Entry::Line) { 11 } else { 33 })
            .sum::<i32>()
            + 24;
        let area = screen(at);
        let (w, h) = (px(322), px(tall).min(area.bottom - area.top));
        at.x = at.x.min(area.right - w).max(area.left);
        at.y = at.y.min(area.bottom - h).max(area.top);
        show(Context, at, w, h, entries);
    }
}
pub fn ask_extension() {
    let Some(e) = extension::asked() else { return };
    unsafe {
        hide();
        let (w, _) = dimensions();
        let mut at = POINT {
            x: px((w - 460) / 2),
            y: px(bar() + 24),
        };
        ClientToScreen(hwnd(), &mut at);
        let rows = e.access.len().min(8) as i32 + (!e.added.is_empty()) as i32;
        show(NewExtension, at, px(460), px(200 + rows * 24), vec![]);
        if current().is_null() {
            extension::forget();
        }
    }
}
// Another update waits for its own answer.
fn next_extension() {
    // The others stay while this window makes room for the next one.
    UI.with_borrow_mut(|s| s.page = Menu);
    if extension::asked().is_some() {
        ask_extension();
    } else {
        open(Extensions);
    }
}
pub fn refresh_extensions() {
    if UI.with_borrow(|s| s.page == Extensions) {
        fit();
        refresh();
    }
}
// ---- Text fields. Windows draws them, so typing, selecting and pasting work as everywhere.
thread_local! {static FIELDS: RefCell<Vec<(HWND, HFONT)>> = const { RefCell::new(vec![]) };}
unsafe fn add_field(value: &str, secret: bool, most: usize) {
    let win = CreateWindowExW(
        0,
        wide("EDIT").as_ptr(),
        wide(value).as_ptr(),
        WS_CHILD | (ES_AUTOHSCROLL | if secret { ES_PASSWORD } else { 0 }) as u32,
        0,
        0,
        10,
        10,
        current(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    let f = font(15, 400);
    SendMessageW(win, WM_SETFONT, f as usize, 1);
    SendMessageW(win, 0xc5, most, 0);
    if secret {
        SendMessageW(win, 0xcc, 0x2022, 0);
    }
    SetWindowSubclass(win, Some(field_proc), 2, 0);
    FIELDS.with_borrow_mut(|l| l.push((win, f)));
}
fn field(i: usize) -> HWND {
    FIELDS.with_borrow(|l| l.get(i).map_or(null_mut(), |f| f.0))
}
fn field_text(i: usize) -> String {
    unsafe {
        let win = field(i);
        if win.is_null() {
            return String::new();
        }
        let mut buf = vec![0u16; GetWindowTextLengthW(win) as usize + 1];
        let n = GetWindowTextW(win, buf.as_mut_ptr(), buf.len() as i32);
        let text = String::from_utf16_lossy(&buf[..n as usize]);
        buf.fill(0);
        text
    }
}
fn drop_fields() {
    for (win, f) in FIELDS.take() {
        unsafe {
            DestroyWindow(win);
            DeleteObject(f);
        }
    }
}
unsafe extern "system" fn field_proc(win: HWND, m: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    // These belong to the whole panel, and the field would only beep.
    if m == WM_CHAR && matches!(w, 9 | 13 | 27) {
        return 0;
    }
    if m == WM_KEYDOWN && matches!(w, 9 | 13 | 27) {
        PostMessageW(GetParent(win), FIELD_KEY, w, 0);
        return 0;
    }
    if m == WM_KEYDOWN && w == 65 && GetKeyState(VK_CONTROL as i32) < 0 {
        SendMessageW(win, 0xb1, 0, -1);
        return 0;
    }
    DefSubclassProc(win, m, w, l)
}
const FIELD_KEY: u32 = WM_APP + 1;
unsafe fn next_field(back: bool) {
    let list: Vec<HWND> = FIELDS.with_borrow(|l| l.iter().map(|f| f.0).collect());
    let list: Vec<HWND> = list.into_iter().filter(|f| IsWindowVisible(*f) != 0).collect();
    if let Some(i) = list.iter().position(|f| *f == GetFocus()) {
        let n = list.len();
        let next = list[if back { i + n - 1 } else { i + 1 } % n];
        SetFocus(next);
        SendMessageW(next, 0xb1, 0, -1);
    }
}
pub fn group(id: u32) {
    let Some(chip) = strip::group(id) else { return };
    unsafe {
        hide();
        let (w, _) = dimensions();
        let (x, y) = strip::chip_place(id);
        let mut at = POINT { x: px(x.clamp(4, (w - 312).max(4))), y: px(y) };
        ClientToScreen(hwnd(), &mut at);
        show(TabGroup, at, px(304), px(274), vec![]);
        UI.with_borrow_mut(|s| s.group = id);
        add_field(&chip.group.name, false, 40);
        SetFocus(field(0));
        SendMessageW(field(0), 0xb1, 0, -1);
        refresh();
    }
}
pub fn open_import(what: u8) {
    import::prepare(what);
    unsafe {
        hide();
        let (w, h) = dimensions();
        let mut at = POINT { x: px((w - 460) / 2), y: px(bar() + 14) };
        ClientToScreen(hwnd(), &mut at);
        let rows = import::menu().sources.len().clamp(1, 5) as i32;
        show(Import, at, px(460), px((IMPORT.0 + rows * 42 + 12 + IMPORT.1).min(h - bar() - 28)), vec![]);
    }
}
const IMPORT: (i32, i32) = (60, 206);
pub fn refresh_import() {
    if UI.with_borrow(|s| s.page == Import) {
        refresh();
    }
}
pub fn refresh_translate() {
    if UI.with_borrow(|s| matches!(s.page, Translate | Languages)) {
        refresh();
    }
}
pub fn refresh_site() {
    if UI.with_borrow(|s| matches!(s.page, Site | SiteSettings)) {
        refresh();
    }
}
fn cookies(n: u32) -> String {
    format!("{n} {}", if n == 1 { "cookie" } else { "cookies" })
}
fn blocked_rows() -> usize {
    SCREEN.with_borrow(|s| s.shield.as_ref().map_or(0, |g| g.details.borrow().len()))
}
fn tall(p: Page, tab: u8) -> Option<i32> {
    Some(match p {
        Menu => MENU_HEIGHT + if update::waiting().is_some() { 44 } else { 0 },
        Extensions => extensions_height(),
        Recent => recent_height(),
        Shield => {
            let (head, foot) = SHIELD;
            head + blocked_rows().clamp(1, 6) as i32 * 31 + foot
        }
        Logins | SaveLogin | SignIn => passwords::height(p),
        Site => [205, 218, 196, 346][tab as usize % 4],
        Translate => if tab > 0 { 420 } else { 244 },
        _ => return None,
    })
}
const SHIELD: (i32, i32) = (206, 60);
const RECENT: (i32, i32) = (54, 54);
fn recent_rows() -> i32 {
    let (jobs, files) = (api::count() as i32, UI.with_borrow(|s| s.items.len()) as i32);
    if jobs + files == 0 { 34 } else { jobs * 70 + files * 50 }
}
fn recent_height() -> i32 {
    RECENT.0 + recent_rows().min(320) + RECENT.1
}
// The settings leave most of the page in sight, so that a click beside them closes them.
fn size() -> (i32, i32) {
    let (w, h) = dimensions();
    ((w - 24).min(920), (h - bar() - 18).min(600))
}
// The parts above and below the list, which stay in place, and the list itself.
fn extensions_parts() -> (i32, i32, i32) {
    if private() {
        return (58, 34, 12);
    }
    let n = extension::list().len() as i32;
    let offer = extension::offered(&api::address()).is_some_and(|id| !extension::known(&id));
    let head = 58 + 46 * offer as i32 + 30 * !extension::note().is_empty() as i32;
    (head, if n == 0 { 60 } else { n * 80 }, if n == 0 { 55 } else { 87 })
}
// Grows with every extension up to five. More of them scroll.
fn extensions_height() -> i32 {
    let (head, list, foot) = extensions_parts();
    head + list.min(5 * 80) + foot
}
fn fit() {
    let (_, h) = dimensions();
    let (page, tab) = UI.with_borrow(|s| (s.page, s.tab));
    let Some(tall) = tall(page, tab) else { return };
    let height = (h - bar() - 12).min(tall);
    unsafe {
        let mut r = RECT::default();
        GetClientRect(current(), &mut r);
        if r.bottom != px(height) {
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(current(), null_mut(), 0, 0, r.right, px(height), flags);
        }
    }
}
fn clear_data() {
    clear::prepare();
    unsafe {
        hide();
        let (w, _) = dimensions();
        let mut at = POINT {
            x: px((w - 512) / 2),
            y: px(bar() + 14),
        };
        ClientToScreen(hwnd(), &mut at);
        // In a small window the middle of the menu scrolls.
        let height = px(CLEAR_HEIGHT.min(dimensions().1 - bar() - 28));
        show(ClearData, at, px(512), height, vec![]);
    }
}
// Returns true when the menu is open and shows the result itself.
pub fn refresh_clear() -> bool {
    let open = UI.with_borrow(|s| s.page == ClearData && !s.win.is_null());
    if open {
        refresh();
    } else if UI.with_borrow(|s| s.page == History) {
        UI.with_borrow_mut(|s| s.items = items(History));
        refresh();
    }
    open
}
pub fn ask_torrent() {
    unsafe {
        hide();
        let (w, _) = dimensions();
        let mut at = POINT {
            x: px((w - 460) / 2),
            y: px(bar() + 24),
        };
        ClientToScreen(hwnd(), &mut at);
        show(Torrent, at, px(460), px(216), vec![]);
        if current().is_null() {
            torrent::forget();
        }
    }
}
pub fn updated() {
    if UI.with_borrow(|s| s.page == About) {
        refresh();
    }
}
thread_local! {
    // The menu that just closed because the person clicked beside it.
    static LEFT: Cell<Option<(Page, Instant)>> = const { Cell::new(None) };
    static AGAIN: Cell<Option<Page>> = const { Cell::new(None) };
}
// A click on the button of an open menu closes that menu first. Without this, the same click would
// open it again.
pub fn pressed() {
    let left = LEFT.take().filter(|l| l.1.elapsed().as_millis() < 300);
    AGAIN.set(left.map(|l| l.0));
}
pub fn released() {
    AGAIN.set(None);
}
pub fn open(p: Page) {
    if AGAIN.take() == Some(p) {
        return;
    }
    if p == Recent {
        api::FRESH.set(false);
        redraw();
    }
    if p == About {
        update::check(false);
    }
    unsafe {
        let stay = settings(p) && UI.with_borrow(|s| !s.win.is_null() && settings(s.page));
        if !stay {
            hide();
        }
        let h = dimensions().1;
        let (pw, mut ph) = match p {
            Menu => (322, 0),
            Shield | Extensions => (394, 0),
            Recent => (372, 0),
            Site => (330, 0),
            Translate => (330, 0),
            Logins | SaveLogin | SignIn => (354, 0),
            _ => size(),
        };
        // These are as tall as what they show. In a small window they scroll.
        let files = if p == Recent { items(p) } else { vec![] };
        UI.with_borrow_mut(|s| if p == Recent { s.items = files });
        if let Some(tall) = tall(p, 0) {
            ph = tall.min(h - bar() - 12);
        }
        if stay {
            turn(p);
        } else {
            show(p, corner(p, pw), px(pw), px(ph), vec![]);
        }
        passwords::reload();
        if stay {
            UpdateWindow(current());
        }
    }
}
// The pages with the list at the left. They share one window.
fn settings(p: Page) -> bool {
    p == SiteSettings || NAV.iter().any(|n| n.0 == p)
}
// Shows another page in the open window. A new window would flash.
unsafe fn turn(p: Page) {
    let win = current();
    drop_fields();
    UI.replace(Panel { page: p, win, items: items(p), stamp: Some(Instant::now()), ..Default::default() });
    SetFocus(win);
    place();
    refresh();
}
// Below the button that the menu belongs to.
unsafe fn corner(p: Page, pw: i32) -> POINT {
    let (w, _) = dimensions();
    let (x, width) = address_box(w);
    let left = match p {
        Shield => x + width - pw,
        Extensions => (row(w) - 173 - pw).max(8),
        Recent => (row(w) - 74 - pw).max(8),
        Logins | SaveLogin => (x + width - pw).max(8),
        Site => x,
        Translate => (x + width - pw).max(8),
        // The last button of the row.
        Menu => (row(w) - pw - 10).max(8),
        _ => w - pw - 10,
    };
    let mut at = POINT { x: px(left), y: px(line() + 49) };
    ClientToScreen(hwnd(), &mut at);
    at
}
const NOTES: (i32, i32) = (66, 62);
// Opens what changed after the version `old`. Zero lists every version.
pub fn notes(old: i64) {
    unsafe {
        hide();
        let (at, w, h) = notes_place(old);
        show(Notes, at, w, h, vec![]);
        UI.with_borrow_mut(|s| s.since = old);
        refresh();
    }
}
// In the middle of the browser window, as tall as its text while that fits.
unsafe fn notes_place(old: i64) -> (POINT, i32, i32) {
    let (w, h) = dimensions();
    let dc = GetDC(hwnd());
    let tall = NOTES.0 + notes_text(dc, old, 26, 0, 520 - 52, false) + NOTES.1;
    ReleaseDC(hwnd(), dc);
    let tall = tall.min(h - bar() - 28).min(560);
    let mut at = POINT { x: px((w - 520) / 2), y: px(bar() + (h - bar() - tall) / 3) };
    ClientToScreen(hwnd(), &mut at);
    (at, px(520), px(tall))
}
// Some panels stay open while the person uses the browser, so they follow its window.
pub fn follow() {
    let (win, page, old) = UI.with_borrow(|s| (s.win, s.page, s.since));
    if win.is_null() {
        return;
    }
    if matches!(page, SaveLogin | SignIn) {
        unsafe {
            let at = corner(page, 354);
            SetWindowPos(win, null_mut(), at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    if page == Notes {
        unsafe {
            let (at, w, h) = notes_place(old);
            SetWindowPos(win, null_mut(), at.x, at.y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(win, null(), 0);
        }
    }
}
// Returns the height of the text, and draws it when asked to.
unsafe fn wrapped(dc: HDC, x: i32, y: i32, w: i32, s: &str, look: (i32, i32, u32), draw: bool) -> i32 {
    let f = darkus::font(look.0, look.1);
    let old = SelectObject(dc, f);
    let mut words = wide(s);
    let mut r = rect(x, y, w, 0);
    let flags = DT_WORDBREAK | DT_NOPREFIX;
    DrawTextW(dc, words.as_mut_ptr(), -1, &mut r, flags | DT_CALCRECT);
    if draw {
        r.right = px(x + w);
        SetTextColor(dc, rgb(look.2));
        DrawTextW(dc, words.as_mut_ptr(), -1, &mut r, flags);
    }
    SelectObject(dc, old);
    DeleteObject(f);
    (r.bottom - r.top) * 96 / SCALE.get() + 1
}
unsafe fn notes_text(dc: HDC, old: i64, x: i32, top: i32, w: i32, draw: bool) -> i32 {
    let mut y = top;
    for v in notes::since(old) {
        y += wrapped(dc, x, y, w, &format!("Version {}", v.number), (15, 650, accent()), draw) + 6;
        for (title, about) in v.changes {
            y += wrapped(dc, x, y, w, title, (14, 600, WHITE), draw) + 1;
            y += wrapped(dc, x, y, w, about, (13, 400, MUTED), draw) + 9;
        }
        y += 8;
    }
    y - top
}
unsafe fn round(win: HWND, w: i32, h: i32) {
    let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, px(23), px(23));
    if SetWindowRgn(win, region, 1) == 0 {
        DeleteObject(region);
    }
}
// Fits the settings below the toolbar, which vertical tabs make lower.
unsafe fn place() {
    let (w, h) = size();
    let at = corner(Appearance, w);
    let (w, h) = (px(w), px(h));
    let win = current();
    let mut r = RECT::default();
    GetWindowRect(win, &mut r);
    if (r.left, r.top, r.right - r.left, r.bottom - r.top) == (at.x, at.y, w, h) {
        return;
    }
    SetWindowPos(win, null_mut(), at.x, at.y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    // Only Windows 10 has a region here.
    let old = CreateRectRgn(0, 0, 0, 0);
    if GetWindowRgn(win, old) != 0 {
        round(win, w, h);
    }
    DeleteObject(old);
}
unsafe fn show(p: Page, pos: POINT, w: i32, h: i32, entries: Vec<site::Entry>) {
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            windows::core::w!("ViewZeroPanel").0,
            windows::core::w!("ViewZero").0,
            WS_POPUP | WS_CLIPCHILDREN,
            pos.x,
            pos.y,
            w,
            h,
            hwnd(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if win.is_null() {
            site::close_menu(None);
            return;
        }
        UI.replace(Panel {
            page: p,
            win,
            entries,
            items: items(p),
            stamp: Some(Instant::now()),
            ..Default::default()
        });
        let mut smooth = false;
        for (attr, val) in [(20, 1u32), (34, rgb(0x484057)), (33, 2)] {
            smooth = DwmSetWindowAttribute(win, attr, (&val as *const u32).cast(), 4) == 0;
        }
        // Windows 11 draws smooth corners. A region would cut them into steps, so only
        // Windows 10 gets one.
        if !smooth {
            round(win, w, h);
        }
        if matches!(p, SaveLogin | SignIn) {
            // The person may be typing in the page already.
            ShowWindow(win, SW_SHOWNOACTIVATE);
        } else {
            ShowWindow(win, SW_SHOW);
            SetFocus(win);
        }
        SetTimer(win, 7, 850, None);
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
            if !profiles::open(profiles::me(), &["--private", "--15min"]) {
                api::alert("Unable to open a private window.");
            }
        }
        83 => api::screenshot(),
        89 => open(Extensions),
        TABS => open(Tabs),
        TURN => click(Click::Toggle("vertical")),
        MARKS => click(Click::Toggle("marks_bar")),
        KEY => open(Logins),
        VAULT => passwords::act(passwords::Act::Manage),
        PROFILES => open(Profiles),
        SITE => {
            if let Some(site) = permit::site(&api::address()) {
                permit::open(Some(site));
                open(Site);
            }
        }
        ADD => {
            if let Some(id) = extension::offered(&api::address()) {
                extension::fetch(vec![id], false);
                open(Extensions);
            }
        }
        find::OPEN | find::NEXT | find::PREVIOUS => find::tool(key),
        reader::READ => reader::toggle(),
        reader::TRANSLATE => open(Translate),
        site::TRANSLATE_NOW => {
            // Without a known language, or before the first download, the person decides.
            let (from, to) = translate::pair();
            if translate::state() != translate::State::Idle {
                translate::stop();
            } else if !from.is_empty() && from != to && translate::have(&from, &to) {
                translate::start();
            } else {
                open(Translate);
            }
        }
        69 => record::toggle(),
        74 => open(Recent),
        72 => open(History),
        66 => open(Bookmarks),
        188 => open(Appearance),
        77 => open(Performance),
        80 => api::print(),
        46 => clear_data(),
        68 => {
            if private() {
                api::alert("Saved bookmarks are disabled in private windows.");
                return;
            }
            let u = api::address();
            if !opens(&u) {
                open(Bookmarks);
                return;
            }
            store::bookmark(&u);
            let title = SCREEN.with_borrow_mut(|s| {
                s.saved = store::contains("bookmarks", &u);
                s.strip.tabs.get(s.at).map(|t| t.name.clone()).unwrap_or_default()
            });
            store::title(&u, &title);
            strip::keep_icon(&u);
            super::marks::changed();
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
        123 => dock::toggle(),
        dock::LOOSE => dock::loose(),
        dock::SHUT => {
            dock::shut();
        }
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
        Click::Engine => {
            next_engine();
            SCREEN.with_borrow_mut(|s| s.options());
            redraw();
            unsafe {
                InvalidateRect(EDIT.get(), null(), 1);
                InvalidateRect(SEARCH.get(), null(), 1);
            }
        }
        Click::Toggle(key) => {
            store::flip(key);
            if key == "restore" && !store::pref(key) {
                store::forget_session();
            }
            SCREEN.with_borrow_mut(|s| s.options());
            layout();
            if key == "vertical" && UI.with_borrow(|s| !s.win.is_null() && settings(s.page)) {
                unsafe { place() };
                refresh();
            }
            if key == "fingers" {
                unsafe { super::protection::renew() };
            }
            if key == "updates" && store::pref(key) {
                lists::start(false);
            }
            unsafe {
                InvalidateRect(EDIT.get(), null(), 1);
                InvalidateRect(SEARCH.get(), null(), 1);
            }
        }
        Click::Translate(on) => {
            if on {
                translate::start();
            } else {
                translate::stop();
            }
            refresh();
        }
        Click::Language(code) => {
            let tab = UI.with_borrow_mut(|s| {
                s.scroll = 0;
                std::mem::take(&mut s.tab)
            });
            if tab == 1 {
                translate::pick(code);
            } else {
                translate::choose(code);
            }
            fit();
            layout();
        }
        Click::LanguageOff(pair) => translate::remove(&pair),
        Click::SiteTab(n) => {
            UI.with_borrow_mut(|s| {
                s.tab = n;
                s.scroll = 0;
                s.hover = None;
            });
            if n == 3 {
                permit::read_certificate();
            }
        }
        Click::SiteOpen(site) => {
            permit::open(site);
            open(SiteSettings);
        }
        Click::SiteSet(key, choice) => {
            if let Some(site) = permit::current() {
                permit::choose(&site, key, choice);
            }
        }
        Click::ImportOpen(what) => open_import(what),
        Click::ImportPick(i) => import::pick(i),
        Click::ImportTick(what) => import::tick(what),
        Click::ImportStart => import::start(),
        Click::Vault(a) => passwords::act(a),
        Click::Person(a) => people::act(a),
        Click::StartOver => {
            if api::ask(
                "Start with empty lists?\n\nThe old history, bookmarks and site settings cannot be opened in this Windows account. They are deleted, so that ViewZero can save new ones.",
                "Start over",
                "Cancel",
                api::Kind::Danger,
            ) {
                store::start_over();
                UI.with_borrow_mut(|s| s.items = items(page));
            }
        }
        Click::Tabs(what) => {
            if !matches!(what, Do::Color(..)) {
                hide();
            }
            dispatch(Event::Tabs(what));
        }
        Click::SiteReset => {
            store::reset_site(permit::current().as_deref());
            crate::browser::sound();
        }
        Click::SiteDelete => {
            let Some(site) = permit::current() else { return };
            if api::ask(&format!(
                "Delete the cookies and data of {}?\n\nThis signs you out of the site.",
                permit::name(&site)
            ), "Delete", "Cancel", api::Kind::Danger) {
                permit::delete();
            }
        }
        Click::News => {
            notes(0);
            return;
        }
        Click::Update => lists::start(true),
        Click::CheckApp => update::again(),
        Click::Install => {
            // The progress shows on this page.
            update::install();
        }
        Click::Visit(url) => {
            hide();
            dispatch(Event::Open(url));
        }
        Click::Delete(id) => {
            store::remove(id);
            UI.with_borrow_mut(|s| s.items = items(page));
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &s.url));
            if page == Bookmarks {
                super::marks::changed();
            }
            redraw();
        }
        Click::Clear(kind) => {
            if api::ask(&format!(
                "Clear the ViewZero {} list?\n\nThis does not remove files from disk.",
                if kind == "finished" { "torrents" } else { kind }
            ), "Clear", "Cancel", api::Kind::Danger) {
                store::clear(kind);
            }
            UI.with_borrow_mut(|s| s.items = items(page));
            SCREEN.with_borrow_mut(|s| s.saved = store::contains("bookmarks", &s.url));
            if kind == "bookmarks" {
                super::marks::changed();
            }
            redraw();
        }
        Click::ClearOpen => clear_data(),
        Click::ClearTab(exit) => {
            clear::tab(exit);
            UI.with_borrow_mut(|s| s.hover = None);
        }
        Click::ClearRange(i) => clear::range(i),
        Click::ClearTick(kind) => clear::tick(kind),
        Click::ClearStart => clear::start(),
        Click::ClearSave => {
            clear::save();
            hide();
            site::tell(if clear::saved() == 0 {
                "ViewZero keeps your data on exit"
            } else {
                "ViewZero deletes your choices on exit"
            });
        }
        Click::Pause(host) => {
            hide();
            let guard = SCREEN.with_borrow(|s| s.shield.clone());
            if let Some(shield) = guard {
                if host == *shield.host.borrow() {
                    shield.toggle();
                    unsafe { super::protection::renew() };
                    command(Reload);
                }
            }
        }
        Click::Pick(i) => {
            let entry = UI.with_borrow(|s| s.entries.get(i).cloned());
            let Some(site::Entry::Item { pick, .. }) = entry else { return };
            match pick {
                site::Pick::Engine(id) => {
                    site::close_menu(Some(id));
                    hide();
                }
                site::Pick::Tabs(what) => {
                    hide();
                    let new = match what {
                        Do::Join(key, 0) => Some(key),
                        _ => None,
                    };
                    dispatch(Event::Tabs(what));
                    // A new group asks for its name.
                    if let Some(key) = new {
                        let id = SCREEN.with_borrow(|s| {
                            s.strip.tabs.iter().find(|t| t.key == key).map_or(0, |t| t.group)
                        });
                        group(id);
                    }
                }
                site::Pick::Text(field, m, w, l) => unsafe {
                    hide();
                    SetFocus(field as HWND);
                    SendMessageW(field as HWND, m, w, l);
                },
                site::Pick::Mark(what, url) => {
                    hide();
                    super::marks::run(what, &url);
                }
                site::Pick::Reopen => {
                    hide();
                    command(Reopen);
                }
                site::Pick::Tool(key) => {
                    hide();
                    tool(key);
                }
                site::Pick::More(entries) => unsafe {
                    let mut r = RECT::default();
                    GetWindowRect(current(), &mut r);
                    // The request stays open while its second list replaces the first.
                    UI.with_borrow_mut(|s| s.page = Menu);
                    hide();
                    context(entries, POINT { x: r.left, y: r.top });
                },
            }
        }
        Click::Transfer(i, cancel) => api::control(i, cancel),
        Click::ExtAdd(id) => extension::fetch(vec![id], false),
        Click::ExtUpdate => {
            extension::fetch(extension::list().into_iter().map(|e| e.id).collect(), true)
        }
        Click::ExtYes => {
            extension::accept();
            next_extension();
        }
        Click::ExtSkip => {
            extension::skip();
            next_extension();
        }
        Click::ExtAll => {
            extension::accept_all();
            next_extension();
        }
        Click::ExtOpen(id) => ext_page(&id, |e| e.popup.clone(), false),
        Click::ExtOptions(id) => ext_page(&id, |e| e.options.clone(), true),
        Click::ExtToggle(id) => extension::toggle(&id),
        Click::ExtRemove(id) => {
            let name = extension::list().into_iter().find(|e| e.id == id).map(|e| e.name);
            if let Some(name) = name {
                if api::ask(&format!("Remove {name}?\n\nIts saved settings are deleted too."), "Remove", "Cancel", api::Kind::Danger) {
                    extension::remove(&id);
                }
            }
            UI.with_borrow_mut(|s| s.items = items(Extensions));
        }
        Click::TorrentHere => {
            torrent::accept();
            open(Torrents);
        }
        Click::TorrentNo => {
            torrent::refuse();
            UI.with_borrow_mut(|s| s.hover = None);
        }
        Click::TorrentOther => {
            torrent::hand_on();
            hide();
        }
        Click::TorrentPress(key) => torrent::press(key),
        Click::TorrentCancel(key) => torrent::cancel(key),
        Click::Folder => {
            hide();
            explorer("shell:Downloads");
        }
        Click::TorrentFolder => {
            hide();
            if let Some(folder) = torrent::folder() {
                explorer(&format!("\"{}\"", folder.display()));
            }
        }
        Click::Reveal(file) if gone(&file) => FLASH.set(Some((file, Instant::now()))),
        Click::Reveal(file) => {
            hide();
            reveal(&file);
        }
    }
    fit();
    refresh();
}
fn explorer(what: &str) {
    let program = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            hwnd(),
            null(),
            wide(&format!(r"{program}\explorer.exe")).as_ptr(),
            wide(what).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
// Whether a downloaded file is no longer where it was saved. A place on the network can be slow to
// answer, and a drive can be locked, so those count as still there.
fn gone(file: &str) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const REMOTE: u32 = 4;
    let path = std::path::Path::new(file);
    if file.starts_with(r"\\") {
        return false;
    }
    let root: String = file.chars().take(3).collect();
    let far = unsafe { GetDriveTypeW(wide(&root).as_ptr()) } == REMOTE;
    !far && matches!(path.try_exists(), Ok(false))
}
const GONE: &str = "Deleted or moved";
const WARN: u32 = 0xffb453;
// A click on a file that is gone lights up its line for a moment.
thread_local! {static FLASH: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };}
fn flashing(file: &str) -> bool {
    FLASH.with_borrow(|f| f.as_ref().is_some_and(|(name, at)| name == file && at.elapsed().as_secs() < 4))
}
// Opens the folder of a finished download with the file selected.
fn reveal(file: &str) {
    let path = std::path::Path::new(file);
    if path.is_dir() {
        explorer(&format!("\"{file}\""));
    } else if path.is_file() {
        explorer(&format!("/select,\"{file}\""));
    } else if let Some(folder) = path.parent().filter(|p| p.is_dir()) {
        explorer(&format!("\"{}\"", folder.display()));
    } else {
        site::tell("This folder is no longer there. It was moved or deleted.");
    }
}
fn ext_page(id: &str, page: fn(&extension::Extension) -> Option<String>, large: bool) {
    let found = extension::list().into_iter().find(|e| e.id == id && e.on);
    if let Some(page) = found.as_ref().and_then(page) {
        hide();
        extension::show(id, &page, large);
    }
}
const INPUT: u32 = 0x1d1a26;
// Enter in a text field.
fn entered() {
    match UI.with_borrow(|s| s.page) {
        TabGroup => hide(),
        Profiles => people::act(people::Act::Save),
        p => passwords::enter(p),
    }
}
unsafe extern "system" fn proc(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_ACTIVATE if w & 65535 == 0 && {
            let page = UI.with_borrow(|s| (s.win == win).then_some(s.page));
            LEFT.set(page.map(|p| (p, Instant::now())));
            true
        }
            // A question about this page is in front of it.
            && !question::open()
            // The person may want to read these beside the page.
            && UI.with_borrow(|s| s.win != win || s.page != Notes)
            && !(cfg!(debug_assertions) && std::env::var_os("VZ_KEEP_OPEN").is_some()) => {
            PostMessageW(win, WM_CLOSE, 0, 0);
        }
        WM_COMMAND if w >> 16 == EN_CHANGE as usize => {
            if UI.with_borrow(|s| s.page == TabGroup) {
                let id = UI.with_borrow(|s| s.group);
                dispatch(Event::Tabs(Do::Name(id, field_text(0))));
            }
            // Another name can turn "Update" into "Save".
            if UI.with_borrow(|s| s.page == SaveLogin) {
                refresh();
            }
        }
        WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(0xf8f6ff));
            SetBkColor(dc, rgb(INPUT));
            SetDCBrushColor(dc, rgb(INPUT));
            return GetStockObject(DC_BRUSH) as isize;
        }
        FIELD_KEY => match w {
            9 => next_field(GetKeyState(VK_SHIFT as i32) < 0),
            27 => hide(),
            _ => entered(),
        },
        WM_DESTROY => {
            if UI.with_borrow(|s| s.win == win) {
                for (_, f) in FIELDS.take() {
                    DeleteObject(f);
                }
            }
            if UI.with_borrow(|s| s.win == win && s.page == Torrent) {
                torrent::forget();
            }
            if UI.with_borrow(|s| s.win == win && s.page == NewExtension) {
                extension::forget();
            }
            let context = UI.with_borrow_mut(|s| {
                let context = s.win == win && s.page == Context;
                if s.win == win {
                    *s = Panel::default()
                }
                context
            });
            if context {
                site::close_menu(None);
            }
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
                if matches!(s.page, Downloads | Recent | Torrents) && s.stamp.is_some_and(|t| t.elapsed().as_secs() >= 2) {
                    s.items = items(s.page);
                    s.stamp = Some(Instant::now());
                }
                matches!(s.page, Downloads | Recent | Torrents | Shield | Performance | Protection)
            }) {
                fit();
                refresh();
            }
        }
        WM_KEYDOWN
            if matches!(w, 13 | 38 | 40)
                && UI.with_borrow(|s| matches!(s.page, Menu | Context)) =>
        {
            let action = UI.with_borrow_mut(|s| {
                let n = s.buttons.len().max(1);
                if w == 13 {
                    return s.hover.and_then(|i| s.buttons.get(i)).map(|b| b.1.clone());
                }
                let next = match (s.hover, w) {
                    (None, 38) => n - 1,
                    (None, _) => 0,
                    (Some(i), 38) => (i + n - 1) % n,
                    (Some(i), _) => (i + 1) % n,
                };
                s.hover = Some(next);
                // Keep the chosen line in view when the menu is taller than the screen.
                if let Some((r, _)) = s.buttons.get(next) {
                    let (top, bottom) = (r.top * 96 / SCALE.get(), r.bottom * 96 / SCALE.get());
                    let h = {
                        let mut c = RECT::default();
                        GetClientRect(win, &mut c);
                        c.bottom * 96 / SCALE.get()
                    };
                    if top < 0 {
                        s.scroll = (s.scroll + top - 12).max(0);
                    } else if bottom > h {
                        s.scroll = (s.scroll + bottom - h + 12).min(s.max);
                    }
                }
                None
            });
            match action {
                Some(c) => click(c),
                None => refresh(),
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
                if matches!(s.page, History | Bookmarks | Downloads | Torrents | Passwords) {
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
    // While set, only this part of the window takes clicks.
    clip: Option<(i32, i32)>,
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
            clip: None,
            x: 12,
            y: 12 - scroll,
            w: w - 24,
            h,
        };
        d.g.panel(rect(0, 0, w + 2, h + 2), 0, BASE);
        match d.s.page {
            Menu => d.menu(),
            Context => d.context(),
            Torrent => d.torrent(),
            ClearData => d.clear_data(),
            Extensions => d.extensions(),
            Recent => d.recent(),
            NewExtension => d.new_extension(),
            Notes => d.notes(),
            Site => d.site(),
            Translate => d.translate(),
            Import => d.import(),
            TabGroup => d.tab_group(),
            Logins => d.logins(),
            SaveLogin => d.save_login(),
            SignIn => d.sign_in(),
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
    // Paints over what scrolled out of the middle, so that the top and bottom stay in place.
    unsafe fn frame(&mut self, head: i32, foot: i32) {
        self.clip = None;
        self.g.panel(rect(-9, -9, 818, head + 9), 0, BASE);
        self.g.panel(rect(-9, self.h - foot, 818, foot + 9), 0, BASE);
    }
    // Sets how far the middle can scroll.
    fn scrolls(&mut self, middle: i32, head: i32, foot: i32) {
        let more = (middle - (self.h - head - foot)).max(0);
        self.y = more + self.h - 12 - self.s.scroll;
    }
    fn hit(&mut self, mut r: RECT, c: Click) -> bool {
        if let Some((top, bottom)) = self.clip {
            (r.top, r.bottom) = (r.top.max(top), r.bottom.min(bottom));
        }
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
    unsafe fn context(&mut self) {
        for (i, e) in self.s.entries.clone().into_iter().enumerate() {
            match e {
                site::Entry::Line => self.separator(),
                site::Entry::Item {
                    label,
                    key,
                    icon,
                    enabled,
                    ..
                } => {
                    let click = enabled.then_some(Click::Pick(i));
                    self.row(icon, &label, &key, click);
                }
            }
        }
    }
    unsafe fn line(&mut self, icon: u16, label: &str, key: &str, c: Click) {
        self.row(icon, label, key, Some(c));
    }
    unsafe fn row(&mut self, icon: u16, label: &str, key: &str, c: Option<Click>) {
        let r = rect(self.x, self.y, self.w, 32);
        let on = c.is_some();
        if c.is_some_and(|c| self.hit(r, c)) {
            self.g.panel(r, 7, 0x30283e);
        }
        if icon != 0 {
            let color = if on { 0xd1c6ee } else { 0x6d6879 };
            self.g
                .glyph(rect(self.x + 3, self.y, 32, 32), icon, 15, color);
        }
        text(
            self.dc,
            rect(self.x + 41, self.y, self.w - if key.is_empty() { 45 } else { 138 }, 31),
            label,
            14,
            450,
            if on { WHITE } else { 0x7d778b },
            false,
        );
        text(
            self.dc,
            rect(self.x + self.w - 95, self.y, 93, 31),
            key,
            12,
            400,
            if on { MUTED } else { 0x6d6879 },
            true,
        );
        self.y += 33;
    }
    unsafe fn extensions(&mut self) {
        let (x, w) = (self.x, self.w);
        let list = extension::list();
        let (head, middle, foot) = extensions_parts();
        self.clip = Some((px(head), px(self.h - foot)));
        self.y = head - self.s.scroll;
        if !private() {
            self.extension_rows(&list);
        }
        self.frame(head, foot);
        self.y = 12;
        self.g.glyph(rect(x + 3, self.y, 40, 40), 0xea86, 22, accent());
        text(self.dc, rect(60, self.y, 220, 36), "Extensions", 19, 650, WHITE, false);
        self.button(rect(310, self.y + 3, 62, 30), "Done", Click::Hide, false);
        self.y += 46;
        if private() {
            self.info("Extensions do not run in private windows.");
            self.y = self.h - 12;
            return;
        }
        let offer = extension::offered(&api::address());
        let here = offer.as_ref().is_some_and(|id| extension::known(id));
        match offer {
            Some(id) if !here => {
                self.button(
                    rect(x, self.y, w, 38),
                    "Add this extension to ViewZero",
                    Click::ExtAdd(id),
                    true,
                );
                self.y += 46;
            }
            _ => {}
        }
        let note = extension::note();
        if !note.is_empty() {
            self.info(&note);
        }
        self.y = self.h - foot;
        self.separator();
        self.line(0xe719, "Open Extension Store", "›", Click::Visit(extension::STORE.into()));
        if !list.is_empty() {
            let label = match extension::waiting().len() {
                0 => "Look for updates".to_owned(),
                1 => "Update 1 extension".to_owned(),
                n => format!("Update {n} extensions"),
            };
            self.line(0xe895, &label, "", Click::ExtUpdate);
        }
        self.scrolls(middle, head, foot);
    }
    unsafe fn extension_rows(&mut self, list: &[extension::Extension]) {
        let (x, w) = (self.x, self.w);
        for e in list {
            let (y, id) = (self.y, || e.id.clone());
            let open = e.on && e.popup.is_some();
            let hot = open && self.hit(rect(x, y, w - 78, 34), Click::ExtOpen(id()));
            self.g.panel(rect(x, y, w, 72), 12, if hot { 0x362e45 } else { CARD });
            let color = if e.on { WHITE } else { MUTED };
            text(self.dc, rect(x + 14, y + 5, w - 100, 28), &e.name, 14, 600, color, false);
            self.button(
                rect(x + w - 68, y + 7, 58, 27),
                if e.on { "On" } else { "Off" },
                Click::ExtToggle(id()),
                e.on,
            );
            let mut at = x + 10;
            for (label, wide, click) in [
                ("Open", 58, open.then(|| Click::ExtOpen(id()))),
                ("Settings", 78, (e.on && e.options.is_some()).then(|| Click::ExtOptions(id()))),
                ("Remove", 74, Some(Click::ExtRemove(id()))),
            ] {
                if let Some(click) = click {
                    self.button(rect(at, y + 38, wide, 26), label, click, false);
                    at += wide + 7;
                }
            }
            let version = format!("Version {}", e.version);
            text(self.dc, rect(at + 4, y + 38, x + w - at - 12, 26), &version, 12, 400, MUTED, false);
            self.y += 80;
        }
        if list.is_empty() {
            self.info("No extensions yet. Open one in the store,");
            self.info("then press \"Add to ViewZero\" there.");
        }
    }
    // Puts a text field in its place. The box around it is drawn here.
    unsafe fn place(&mut self, i: usize, r: RECT) {
        let win = field(i);
        let on = GetFocus() == win;
        self.g.panel(r, 9, if on { accent() } else { 0x46405a });
        let inner = RECT { left: r.left + px(1), top: r.top + px(1), right: r.right - px(1), bottom: r.bottom - px(1) };
        self.g.panel(inner, 8, INPUT);
        let high = px(21);
        let y = (r.top + r.bottom - high) / 2;
        MoveWindow(win, r.left + px(11), y, r.right - r.left - px(22), high, 0);
        ShowWindow(win, SW_SHOWNA);
    }
    unsafe fn tab_group(&mut self) {
        let id = self.s.group;
        let Some(chip) = strip::group(id) else { return };
        let (x, w) = (self.x, self.w);
        text(self.dc, rect(x + 4, 8, w, 26), "Group name", 13, 600, MUTED, false);
        self.place(0, rect(x, 36, w, 36));
        for (i, c) in strip::COLORS.into_iter().enumerate() {
            let step = w / 8;
            let r = rect(x + i as i32 * step + (step - 24) / 2, 84, 24, 24);
            self.hit(r, Click::Tabs(Do::Color(id, i as u8)));
            self.g.panel(r, 12, c);
            if chip.group.color as usize == i {
                self.g.glyph(r, 0xe73e, 12, 0x15131c);
            }
        }
        self.y = 118;
        self.separator();
        self.entry(0xe710, "New tab in this group", 0, Click::Tabs(Do::Add(id)));
        self.entry(0xe738, "Ungroup", 0, Click::Tabs(Do::Ungroup(id)));
        self.entry(0xe711, "Close group", 0, Click::Tabs(Do::CloseGroup(id)));
    }
    unsafe fn tick(&mut self, y: i32, on: bool) {
        let x = self.x;
        let tick = rect(x + 14, y + 11, 19, 19);
        self.g.panel(tick, 5, if on { tone() } else { 0x6d6879 });
        if on {
            self.g.glyph(tick, 0xe73e, 12, WHITE);
        } else {
            self.g.panel(rect(x + 16, y + 13, 15, 15), 4, CARD);
        }
    }
    unsafe fn import(&mut self) {
        use import::Step;
        let m = import::menu();
        let (head, foot) = IMPORT;
        let (x, w) = (self.x, self.w);
        self.clip = Some((px(head), px(self.h - foot)));
        let mut y = head - self.s.scroll;
        for (i, s) in m.sources.iter().enumerate() {
            let on = m.at == i;
            let r = rect(x, y, w, 38);
            let hot = self.hit(r, Click::ImportPick(i));
            self.g.panel(r, 9, if on { tone() } else if hot { 0x30283e } else { CARD });
            self.g.glyph(rect(x + 8, y, 30, 38), 0xe774, 15, if on { WHITE } else { MUTED });
            text(self.dc, rect(x + 46, y, w - 90, 37), &s.name, 14, 600, WHITE, false);
            if on {
                self.g.glyph(rect(x + w - 38, y, 30, 38), 0xe73e, 13, WHITE);
            }
            y += 42;
        }
        let tall = m.sources.len() as i32 * 42;
        if m.sources.is_empty() {
            text(self.dc, rect(x + 4, y, w, 32), "No other browser was found on this PC.", 14, 400, MUTED, false);
        }
        self.frame(head, foot);
        text(self.dc, rect(x + 6, 12, w - 50, 38), "Import from another browser", 18, 650, WHITE, false);
        self.button_icon(rect(x + w - 32, 14, 32, 32), 0xe711, Click::Hide);
        y = self.h - foot + 6;
        self.g.panel(rect(x, y, w, 88), 10, CARD);
        for (what, name) in [(import::BOOKMARKS, "Bookmarks"), (import::HISTORY, "Browsing history")] {
            let r = rect(x + 4, y + 3, w - 8, 41);
            if self.hit(r, Click::ImportTick(what)) {
                self.g.panel(r, 8, 0x2a2438);
            }
            self.tick(y + 2, m.what & what != 0);
            text(self.dc, rect(x + 46, y + 3, w - 60, 40), name, 14, 550, WHITE, false);
            y += 41;
        }
        y += 12;
        let (note, done) = match &m.step {
            Step::Choose => ("A copy is read. Nothing changes in the other browser.", false),
            Step::Working => ("Importing…", false),
            Step::Finished(s) => (s.as_str(), true),
        };
        text(self.dc, rect(x + 6, y, w - 8, 26), note, 13, 450, if done { accent() } else { MUTED }, false);
        y = self.h - 50;
        let half = (w - 10) / 2;
        self.button(rect(x, y, half, 36), if done { "Done" } else { "Cancel" }, Click::Hide, done);
        let r = rect(x + half + 10, y, half, 36);
        if !m.sources.is_empty() && m.what != 0 && m.step == Step::Choose {
            self.button(r, "Import", Click::ImportStart, true);
        } else {
            self.g.panel(r, 9, 0x2a2733);
            text(self.dc, r, "Import", 14, 600, 0x7d778b, true);
        }
        self.scrolls(tall, head, foot);
    }
    unsafe fn clear_data(&mut self) {
        use clear::Step;
        let m = clear::menu();
        let (x, w) = (20, 512 - 40);
        let (head, foot) = (102, 62);
        self.clip = Some((px(head), px(self.h - foot)));
        let bottom = self.clear_rows(&m, x, w, 108 - self.s.scroll) + self.s.scroll;
        self.frame(head, foot);
        for (i, name) in ["Delete browsing data", "Delete data on exit"].into_iter().enumerate() {
            let (exit, half) = (i == 1, 256);
            let r = rect(i as i32 * half, 0, half, 48);
            let hot = self.hit(r, Click::ClearTab(exit));
            let on = m.exit == exit;
            let color = if on || hot { WHITE } else { MUTED };
            text(self.dc, r, name, 15, 600, color, true);
            let line = rect(i as i32 * half + 12, 46, half - 24, if on { 3 } else { 1 });
            self.g.panel(line, 1, if on { accent() } else { 0x393444 });
        }
        let y = 64;
        if m.exit {
            let words = "Delete these every time you close ViewZero:";
            text(self.dc, rect(x + 2, y, w, 32), words, 14, 500, WHITE, false);
        } else {
            for (i, (name, _)) in clear::RANGES.iter().enumerate() {
                let r = rect(x + i as i32 * 95, y, 90, 32);
                self.button(r, name, Click::ClearRange(i), m.range == i);
            }
        }
        let y = self.h - 52;
        let done = !m.exit && m.step == Step::Finished;
        let first = if done { "Done" } else { "Cancel" };
        self.button(rect(x + w - 246, y, 96, 36), first, Click::Hide, done);
        let (label, click, ready) = if m.exit {
            ("Save", Click::ClearSave, !private() && m.later != clear::saved())
        } else {
            ("Delete data", Click::ClearStart, m.now != 0 && !done && m.step != Step::Working)
        };
        let r = rect(x + w - 140, y, 140, 36);
        if ready {
            self.button(r, label, click, true);
        } else {
            self.g.panel(r, 9, 0x2a2733);
            text(self.dc, r, label, 14, 600, 0x7d778b, true);
        }
        self.scrolls(bottom - head, head, foot);
    }
    unsafe fn clear_rows(&mut self, m: &clear::Menu, x: i32, w: i32, mut y: i32) -> i32 {
        use clear::Step;
        let rows: Vec<_> =
            clear::KINDS.iter().enumerate().filter(|(_, k)| !m.exit || !k.2.is_empty()).collect();
        self.g.panel(rect(x, y, w, 12 + rows.len() as i32 * 48), 12, CARD);
        y += 6;
        let ticks = if m.exit { m.later } else { m.now };
        for (i, &(kind, name, _)) in rows {
            let on = ticks & kind != 0;
            let hot = self.hit(rect(x + 5, y, w - 10, 47), Click::ClearTick(kind));
            if hot {
                self.g.panel(rect(x + 5, y, w - 10, 47), 9, 0x2a2438);
            }
            let tick = rect(x + 17, y + 14, 19, 19);
            self.g.panel(tick, 5, if on { tone() } else { 0x6d6879 });
            if on {
                self.g.glyph(tick, 0xe73e, 12, WHITE);
            } else {
                self.g.panel(rect(x + 19, y + 16, 15, 15), 4, CARD);
            }
            text(self.dc, rect(x + 50, y + 3, w - 64, 24), name, 14, 550, WHITE, false);
            let about = match (m.exit, kind) {
                (true, 1) => "Also the tabs that would open again",
                (true, 4) => "Pages load a little slower the next time",
                (true, 8) => "The list only. The files themselves stay",
                _ => m.about.get(i).map_or("", |s| s.as_str()),
            };
            text(self.dc, rect(x + 50, y + 24, w - 64, 19), about, 12, 400, MUTED, false);
            y += 48;
        }
        y += 14;
        let notes = match (m.exit, m.step) {
            (true, _) if private() => ["Private windows always delete everything.", ""],
            (true, _) => [
                "This happens when the last ViewZero window closes.",
                "Permissions stay. Shields changes are always forgotten on exit.",
            ],
            (_, Step::Working) => ["Deleting…", ""],
            (_, Step::Finished) => ["Deleted from this PC.", ""],
            (_, Step::Failed) => ["Not everything could be deleted. Please try again.", ""],
            _ => [
                "Deletes from this PC. Bookmarks and downloaded files stay.",
                "Saved passwords stay too. ViewZero never saves other form entries.",
            ],
        };
        for (i, note) in notes.iter().enumerate() {
            let r = rect(x + 2, y + i as i32 * 21, w, 21);
            let done = !m.exit && m.step == Step::Finished;
            text(self.dc, r, note, 13, 400, if done { accent() } else { MUTED }, false);
        }
        y + 42
    }
    unsafe fn notes(&mut self) {
        let (head, foot) = NOTES;
        let w = self.w - 28;
        let tall = notes_text(self.dc, self.s.since, 26, head - self.s.scroll, w, true);
        self.frame(head, foot);
        self.g.mark(24, 18, 30);
        text(self.dc, rect(66, 14, w - 40, 38), "What's new in ViewZero", 20, 650, WHITE, false);
        if self.s.since > 0 {
            let line = format!("Updated from {} to {}", notes::name(self.s.since), update::CURRENT);
            text(self.dc, rect(26, self.h - 50, w - 140, 36), &line, 13, 400, MUTED, false);
        }
        self.button(rect(self.w + 24 - 146, self.h - 50, 120, 36), "Got it", Click::Hide, true);
        self.scrolls(tall, head, foot);
    }
    unsafe fn new_extension(&mut self) {
        let Some(e) = extension::asked() else { return };
        let (x, w) = (self.x + 10, self.w - 20);
        let new = !extension::known(&e.id);
        self.g.glyph(rect(x - 4, 14, 36, 36), 0xea86, 20, accent());
        let left = extension::left();
        let head = match (new, left) {
            (true, _) => "Add this extension?".to_owned(),
            (_, 1) => "Update this extension?".to_owned(),
            (_, n) => format!("Update this extension? {n} are waiting"),
        };
        text(self.dc, rect(x + 38, 14, w - 38, 36), &head, 18, 650, WHITE, false);
        self.g.panel(rect(x, 60, w, 40), 10, CARD);
        let name = format!("{}   ·   {}", e.name, e.version);
        text(self.dc, rect(x + 13, 60, w - 26, 40), &name, 14, 550, WHITE, false);
        text(self.dc, rect(x + 2, 106, w, 24), "It will be able to:", 13, 600, WHITE, false);
        let mut y = 130;
        let more = e.access.len() > 8;
        for (i, a) in e.access.iter().take(8).enumerate() {
            let line = if more && i == 7 {
                format!("•  And {} more things", e.access.len() - 7)
            } else {
                format!("•  {a}")
            };
            text(self.dc, rect(x + 8, y, w - 8, 24), &line, 13, 400, MUTED, false);
            y += 24;
        }
        if !e.added.is_empty() {
            let line = format!("New in this version: {}", e.added.join(", "));
            text(self.dc, rect(x + 2, y, w - 2, 24), &line, 13, 600, 0xffb453, false);
            y += 24;
        }
        let list = if new {
            vec![("Add extension", Click::ExtYes), ("Cancel", Click::Hide)]
        } else if left > 1 && extension::easy() > 0 {
            vec![("Update", Click::ExtYes), ("Update all", Click::ExtAll), ("Skip", Click::ExtSkip)]
        } else if left > 1 {
            vec![("Update", Click::ExtYes), ("Skip", Click::ExtSkip)]
        } else {
            vec![("Update", Click::ExtYes), ("Cancel", Click::ExtSkip)]
        };
        let n = list.len() as i32;
        let part = (w - 10 * (n - 1)) / n;
        for (i, (label, click)) in list.into_iter().enumerate() {
            self.button(rect(x + i as i32 * (part + 10), y + 10, part, 36), label, click, i == 0);
        }
        self.y = y + 46;
    }
    unsafe fn torrent(&mut self) {
        use torrent::Step;
        let Some(q) = torrent::question() else { return };
        let (x, w) = (self.x + 10, self.w - 20);
        let (head, notes, yes, no) = match &q.step {
            Step::Ask => (
                "Download this torrent with ViewZero?",
                [
                    "It goes to Downloads, in ViewZero torrents.",
                    "Others who share it can see your IP address.",
                ],
                ("Yes, download here".to_string(), Click::TorrentHere),
                ("No", Click::TorrentNo),
            ),
            Step::Other(Some(app)) => (
                "Open it with another app?",
                ["ViewZero hands the torrent over to this app.", ""],
                (format!("Open {app}"), Click::TorrentOther),
                ("Cancel", Click::Hide),
            ),
            Step::Other(None) => (
                "No other torrent app found",
                [
                    "Windows has no other app that opens torrents.",
                    "You can still download it here.",
                ],
                ("Download here".into(), Click::TorrentHere),
                ("Cancel", Click::Hide),
            ),
        };
        self.g.glyph(rect(x - 4, 14, 36, 36), 0xe896, 20, accent());
        text(self.dc, rect(x + 38, 14, w - 38, 36), head, 18, 650, WHITE, false);
        self.g.panel(rect(x, 60, w, 40), 10, CARD);
        text(self.dc, rect(x + 13, 60, w - 26, 40), &q.name, 14, 550, WHITE, false);
        for (i, note) in notes.iter().enumerate() {
            let r = rect(x + 2, 106 + 21 * i as i32, w, 22);
            text(self.dc, r, note, 13, 400, MUTED, false);
        }
        let half = (w - 10) / 2;
        self.button(rect(x, 162, half, 36), &yes.0, yes.1, true);
        self.button(rect(x + half + 10, 162, half, 36), no.0, no.1, false);
        self.y = 192;
    }
    // One download with its progress bar and two buttons.
    unsafe fn transfer(
        &mut self,
        (file, detail, percent): (&str, &str, i32),
        first: (&str, Click),
        second: (&str, Click),
    ) {
        let (x, y, w) = (self.x, self.y, self.w);
        self.g.panel(rect(x, y, w, 83), 12, CARD);
        text(self.dc, rect(x + 15, y + 6, w - 219, 28), file, 15, 600, WHITE, false);
        text(self.dc, rect(x + 15, y + 34, w - 215, 25), detail, 13, 400, MUTED, false);
        self.button(rect(x + w - 195, y + 14, 89, 32), first.0, first.1, true);
        self.button(rect(x + w - 98, y + 14, 84, 32), second.0, second.1, false);
        self.g.panel(rect(x + 15, y + 65, w - 30, 6), 3, 0x484156);
        if percent > 0 {
            let done = rect(x + 15, y + 65, (w - 30) * percent / 100, 6);
            self.g.panel(done, 3, accent());
        }
        self.y += 93;
    }
    // What downloads now, and the files that came before.
    unsafe fn recent(&mut self) {
        let (x, w) = (self.x, self.w);
        let (head, foot) = RECENT;
        self.clip = Some((px(head), px(self.h - foot)));
        let mut y = head - self.s.scroll;
        let jobs = api::progress();
        for job in &jobs {
            self.g.panel(rect(x, y, w, 64), 10, CARD);
            text(self.dc, rect(x + 12, y + 5, w - 88, 24), &job.file, 14, 600, WHITE, false);
            text(self.dc, rect(x + 12, y + 28, w - 88, 20), &job.detail, 12, 400, MUTED, false);
            let icon = match job.button { "Pause" => 0xe769, "Resume" => 0xe768, _ => 0xe72c };
            self.button_icon(rect(x + w - 72, y + 12, 31, 31), icon, Click::Transfer(job.index, false));
            self.button_icon(rect(x + w - 38, y + 12, 31, 31), 0xe711, Click::Transfer(job.index, true));
            self.g.panel(rect(x + 12, y + 53, w - 24, 4), 2, 0x484156);
            if job.percent > 0 {
                self.g.panel(rect(x + 12, y + 53, (w - 24) * job.percent / 100, 4), 2, accent());
            }
            y += 70;
        }
        let files = std::mem::take(&mut self.s.items);
        for f in &files {
            if y + 50 > 0 && y < self.h {
                let place = std::path::Path::new(&f[1]);
                let name = place.file_name().map_or(f[1].clone(), |n| n.to_string_lossy().into_owned());
                let folder = place.parent().map_or(String::new(), |p| p.display().to_string());
                let lost = gone(&f[1]);
                let hot = self.hit(rect(x, y, w, 46), Click::Reveal(f[1].clone()));
                if lost && flashing(&f[1]) {
                    self.g.panel(rect(x, y, w, 46), 9, 0x54391f);
                } else if hot {
                    self.g.panel(rect(x, y, w, 46), 9, 0x2a2438);
                }
                self.g.glyph(rect(x + 5, y, 32, 46), 0xe8a5, 16, if lost { MUTED } else { 0xd1c6ee });
                text(self.dc, rect(x + 43, y + 3, w - 84, 23), &name, 13, 550, if lost { MUTED } else { WHITE }, false);
                let (below, color) = if lost { (GONE, WARN) } else { (folder.as_str(), MUTED) };
                text(self.dc, rect(x + 43, y + 24, w - 84, 18), below, 12, 400, color, false);
                if !lost {
                    self.g.glyph(rect(x + w - 38, y, 32, 46), 0xe838, 14, MUTED);
                }
            }
            y += 50;
        }
        let empty = jobs.is_empty() && files.is_empty();
        self.s.items = files;
        let middle = y + self.s.scroll - head;
        self.frame(head, foot);
        text(self.dc, rect(x + 6, 11, 200, 34), "Downloads", 18, 650, WHITE, false);
        self.button_icon(rect(x + w - 34, 12, 32, 32), 0xe838, Click::Folder);
        if empty {
            text(self.dc, rect(x + 6, head, w - 12, 30), "Nothing downloaded yet.", 14, 400, MUTED, false);
        }
        self.button(rect(x, self.h - 45, w, 33), "All downloads", Click::Page(Downloads), false);
        self.scrolls(middle, head, foot);
    }
    unsafe fn separator(&mut self) {
        self.g
            .panel(rect(self.x + 6, self.y + 5, self.w - 12, 1), 0, 0x393444);
        self.y += 11;
    }
    unsafe fn menu(&mut self) {
        use Click::{Cmd, Tool};
        if let Some(v) = update::waiting() {
            let label = format!("Update to ViewZero {v}");
            self.line(0xe896, &label, "", Click::Page(About));
            self.separator();
        }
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
        self.line(0xe968, "Torrents", "", Click::Page(Torrents));
        self.line(0xe8a9, "Open tabs", "", Click::Page(Tabs));
        self.line(0xe77b, "Profiles", "", Click::Page(Profiles));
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
        let (head, foot) = SHIELD;
        self.clip = Some((px(head), px(self.h - foot)));
        self.y = head - self.s.scroll;
        let start = self.y;
        self.blocked(guard.as_ref());
        let middle = self.y - start;
        self.frame(head, foot);
        self.y = 12;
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
                Click::Pause(host),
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
        self.y += 113;
        self.caption("Blocked domains");
        self.y = self.h - foot + 3;
        self.separator();
        self.line(
            0xe713,
            "Filter lists and settings",
            "›",
            Click::Page(Protection),
        );
        self.scrolls(middle, head, foot);
    }
    unsafe fn blocked(&mut self, guard: Option<&Rc<super::protection::Shield>>) {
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
        if guard.is_none_or(|g| g.details.borrow().is_empty()) {
            self.info("No blocked requests on this page.");
        }
    }
    // A row of the site menu.
    unsafe fn entry(&mut self, icon: u16, label: &str, arrow: u16, c: Click) {
        let r = rect(self.x - 4, self.y, self.w + 8, 40);
        if self.hit(r, c) {
            self.g.panel(r, 8, 0x30283e);
        }
        self.g.glyph(rect(self.x, self.y, 32, 40), icon, 16, 0xd1c6ee);
        text(self.dc, rect(self.x + 40, self.y, self.w - 80, 39), label, 14, 600, WHITE, false);
        self.g.glyph(rect(self.x + self.w - 32, self.y, 28, 40), arrow, 11, MUTED);
        self.y += 41;
    }
    unsafe fn site(&mut self) {
        let Some(site) = permit::current() else { return };
        let (name, secure) = (permit::name(&site).to_owned(), site.starts_with("https:"));
        let (x, w, tab) = (self.x, self.w, self.s.tab);
        let title = ["", "Security", "Cookies and site data", "Certificate"][tab as usize % 4];
        self.button_icon(rect(x + w - 32, self.y, 32, 32), 0xe711, Click::Hide);
        if tab == 0 {
            text(self.dc, rect(x + 6, self.y, w - 46, 34), &name, 17, 650, WHITE, false);
        } else {
            self.button_icon(rect(x, self.y, 32, 32), 0xe72b, Click::SiteTab(if tab == 3 { 1 } else { 0 }));
            text(self.dc, rect(x + 40, self.y - 4, w - 80, 24), title, 16, 650, WHITE, false);
            text(self.dc, rect(x + 40, self.y + 17, w - 80, 20), &name, 12, 400, MUTED, false);
        }
        self.y += 40;
        self.separator();
        let lock = if secure { 0xe72e } else { 0xe785 };
        let state = if secure { "Connection is secure" } else { "Connection is not secure" };
        match tab {
            1 => {
                self.g.glyph(rect(x, self.y + 4, 32, 32), lock, 16, if secure { 0xd1c6ee } else { 0xffb453 });
                text(self.dc, rect(x + 40, self.y + 4, w - 44, 28), state, 14, 600, WHITE, false);
                let about = if secure {
                    "What you send to this site, such as passwords or card numbers, is private on the way."
                } else {
                    "Others on the network can read or change what you send here. Do not enter passwords."
                };
                wrapped(self.dc, x + 40, self.y + 34, w - 48, about, (13, 400, MUTED), true);
                self.y += 98;
                if secure {
                    self.entry(0xeb95, "Certificate details", 0xe76c, Click::SiteTab(3));
                }
            }
            3 => {
                match permit::certificate() {
                    None => self.info("Reading…"),
                    Some(l) if l.is_empty() => self.info("Reload the page to see its certificate."),
                    Some(l) => {
                        for (name, value) in l {
                            text(self.dc, rect(x + 6, self.y, 96, 28), name, 13, 400, MUTED, false);
                            if value.len() == 64 {
                                for (i, part) in [&value[..32], &value[32..]].iter().enumerate() {
                                    let r = rect(x + 104, self.y + i as i32 * 19, w - 106, 28);
                                    text(self.dc, r, part, 11, 500, WHITE, false);
                                }
                            } else {
                                text(self.dc, rect(x + 104, self.y, w - 106, 28), &value, 13, 550, WHITE, false);
                            }
                            self.y += 32;
                        }
                    }
                }
            }
            2 => {
                let u = permit::usage();
                let used = match (u.cookies, u.bytes) {
                    (Some(n), Some(b)) => format!("{}   ·   {} of data", cookies(n), permit::size(b)),
                    (Some(n), None) => cookies(n),
                    _ => "Counting…".into(),
                };
                text(self.dc, rect(x + 40, self.y, w - 44, 30), &used, 14, 500, WHITE, false);
                self.g.glyph(rect(x, self.y, 32, 30), 0xe8f1, 16, 0xd1c6ee);
                self.y += 36;
                self.entry(0xe74d, "Delete the data of this site", 0, Click::SiteDelete);
                self.entry(0xe713, "Manage", 0xe8a7, Click::SiteOpen(Some(site)));
            }
            _ => {
                self.entry(lock, state, 0xe76c, Click::SiteTab(1));
                self.entry(0xe8f1, "Cookies and site data", 0xe76c, Click::SiteTab(2));
                self.entry(0xe713, "Site settings", 0xe8a7, Click::SiteOpen(Some(site)));
            }
        }
    }
    unsafe fn languages(&mut self, chosen: &str) {
        for (code, name) in translate::LANGUAGES {
            self.entry(if code == chosen { 0xe73e } else { 0 }, name, 0, Click::Language(code));
        }
    }
    unsafe fn translate(&mut self) {
        use translate::State::*;
        let (x, w, tab) = (self.x, self.w, self.s.tab);
        let (from, to) = translate::pair();
        if tab > 0 {
            let top = self.y;
            self.y += 46;
            self.clip = Some((px(54), px(self.h)));
            self.languages(if tab == 1 { &from } else { &to });
            let end = self.y;
            self.frame(54, 0);
            let _ = top;
            self.button_icon(rect(x, 12, 32, 32), 0xe72b, Click::SiteTab(0));
            let title = if tab == 1 { "The page is in" } else { "Translate to" };
            text(self.dc, rect(x + 40, 12, w - 80, 31), title, 16, 650, WHITE, false);
            self.y = end;
            return;
        }
        let state = translate::state();
        text(self.dc, rect(x + 6, self.y, w - 46, 34), "Translate this page", 17, 650, WHITE, false);
        self.button_icon(rect(x + w - 32, self.y, 32, 32), 0xe711, Click::Hide);
        self.y += 40;
        self.separator();
        let name = |code: &str| if code.is_empty() { "Choose a language" } else { translate::name(code) };
        self.entry(0xe8a5, &format!("From   {}", name(&from)), 0xe76c, Click::SiteTab(1));
        self.entry(0xe8c1, &format!("To   {}", name(&to)), 0xe76c, Click::SiteTab(2));
        self.y += 6;
        let ready = !from.is_empty() && from != to;
        let note = match &state {
            Idle if !ready => "Choose two different languages.".into(),
            Idle if translate::have(&from, &to) => "Works without the internet. The text stays on this PC.".into(),
            Idle => "Each language is downloaded once from Mozilla, about 15 to 60 MB. The text stays on this PC.".into(),
            Getting(n) => format!("Downloading the language, {n}%. This is needed only once."),
            Loading => "Starting the translation…".into(),
            Working => "Translating. What you see comes first.".into(),
            Done => "This page is translated. A computer did it, so check what matters.".into(),
            Failed(why) => (*why).to_string(),
        };
        wrapped(self.dc, x + 6, self.y, w - 12, &note, (13, 400, MUTED), true);
        self.y += 42;
        let half = (w - 8) / 2;
        let on = !matches!(state, Idle | Failed(_));
        if on {
            self.button(rect(x, self.y, w, 34), "Show original", Click::Translate(false), true);
        } else {
            self.button(rect(x, self.y, half, 34), "Settings", Click::Page(Languages), false);
            let action = if ready { Click::Translate(true) } else { Click::SiteTab(1) };
            self.button(rect(x + half + 8, self.y, half, 34), if ready { "Translate" } else { "Choose" }, action, true);
        }
        self.y += 34;
    }
    unsafe fn button_icon(&mut self, r: RECT, icon: u16, c: Click) {
        if self.hit(r, c) {
            self.g.panel(r, 8, 0x383246);
        }
        self.g.glyph(r, icon, 13, WHITE);
    }
    unsafe fn site_settings(&mut self) {
        let Some(site) = permit::current() else {
            let list = store::permitted();
            self.info(if list.is_empty() {
                "No site has settings of its own yet. Open one with the button left of the address."
            } else {
                "Sites with settings of their own."
            });
            for (site, n) in list {
                let about = format!("{n} {}", if n == 1 { "choice" } else { "choices" });
                self.option(permit::name(&site), &about, "Open", Click::SiteOpen(Some(site.clone())), false);
            }
            return;
        };
        let u = permit::usage();
        let used = match (u.cookies, u.bytes) {
            (Some(n), Some(b)) => format!("{}   ·   {} of other data", cookies(n), permit::size(b)),
            (Some(n), None) => cookies(n),
            _ if api::page().is_none() => "Open a page to see its size.".into(),
            _ => "Counting…".into(),
        };
        self.option("Cookies and site data", &used, "Delete data", Click::SiteDelete, false);
        self.option(
            "Permissions",
            "Changes to JavaScript and images apply after you reload the page.",
            "Reset all",
            Click::SiteReset,
            false,
        );
        let (x, w) = (self.x, self.w);
        for k in &permit::KINDS {
            let y = self.y;
            if y > -44 && y < self.h {
                self.g.panel(rect(x, y, w, 40), 10, CARD);
                self.g.glyph(rect(x + 8, y, 32, 40), k.icon, 16, MUTED);
                text(self.dc, rect(x + 48, y, w - 330, 40), k.label, 14, 550, WHITE, false);
                let now = permit::choice(&site, k.key);
                // A usual value that is also a choice does not need a button of its own.
                let usual = match k.usual {
                    "Allow" => permit::Choice::Allow,
                    "Block" => permit::Choice::Block,
                    _ => permit::Choice::Default,
                };
                let mut right = x + w - 8;
                for (c, name) in [
                    (permit::Choice::Block, "Block"),
                    (permit::Choice::Allow, "Allow"),
                    (permit::Choice::Default, k.usual),
                ] {
                    if c == permit::Choice::Default && usual != c {
                        continue;
                    }
                    let on = now == c || now == permit::Choice::Default && c == usual;
                    let wide = if name.len() > 6 { 92 } else { 72 };
                    right -= wide;
                    let set = if c == usual { permit::Choice::Default } else { c };
                    self.button(rect(right, y + 6, wide - 6, 28), name, Click::SiteSet(k.key, set), on);
                }
            }
            self.y += 46;
        }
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
    // An open tab: its icon, its name and the group it is in.
    unsafe fn tab(&mut self, tab: &strip::Item, group: &str, active: bool, action: Click) {
        let (x, y, w) = (self.x, self.y, self.w);
        if y < self.h && y >= -63 {
            self.g.panel(rect(x, y, w, 57), 12, CARD);
            self.g.panel(rect(x + 12, y + 11, 35, 35), 10, 0x353043);
            tab.icon(&self.g, x + 20, y + 19);
            let used = if group.is_empty() { 0 } else { 130 };
            text(self.dc, rect(x + 60, y, w - 199 - used, 56), &tab.name, 14, 600, WHITE, false);
            if used > 0 {
                text(self.dc, rect(x + w - 257, y, 118, 56), group, 13, 400, MUTED, false);
            }
            self.button(
                rect(x + w - 125, y + 12, 111, 33),
                if active { "Current" } else { "Switch" },
                action,
                active,
            );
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
        let step = ((self.h - 107) / NAV.len() as i32).clamp(20, 43);
        for (i, (p, icon, title, _)) in NAV.iter().enumerate() {
            let y = 60 + i as i32 * step;
            let hot = self.hit(rect(17, y, side - 14, step - 2), Click::Page(*p));
            let here = self.s.page == *p || self.s.page == SiteSettings && *p == Privacy;
            if hot || here {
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
        let site = permit::current().map(|s| permit::name(&s).to_owned());
        let (icon, title, desc) = if self.s.page == SiteSettings {
            (&0xe713, site.as_deref().unwrap_or("Site permissions"), &"What this site may do and store")
        } else {
            let n = NAV.iter().find(|row| row.0 == self.s.page).unwrap();
            (&n.1, n.2, &n.3)
        };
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
        if self.s.page == About {
            let (label, wide) = if w < 560 { ("Donate", 84) } else { ("Donate to the developers", 194) };
            let r = rect(x + w - 24 - wide, y + 26, wide, 34);
            let hot = self.hit(r, Click::Visit(DONATE.into()));
            self.g.panel(r, 17, if hot { 0xe6dcff } else { WHITE });
            text(self.dc, r, label, 13, 650, 0x201d29, true);
        } else {
            self.g.glyph(rect(x + w - 82, y, 70, 87), *icon, 32, WHITE);
        }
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
                self.caption("Window");
                self.toggle(
                    "vertical",
                    "Vertical tabs",
                    "Show the tabs as a list at the left side.",
                );
                if !private() {
                    self.toggle(
                        "marks_bar",
                        "Bookmarks bar",
                        "Show your bookmarks below the address. Without any, the bar stays away.",
                    );
                    self.toggle(
                        "restore",
                        "Reopen tabs on launch",
                        "Bring back the tabs of this profile from last time. Only the one in front loads.",
                    );
                }
                self.caption("New tab");
                self.toggle(
                    "wallpaper",
                    "Mountain wallpaper",
                    "Turn off for a solid dark background.",
                );
                self.toggle(
                    "tools_side",
                    "Developer tools at the side",
                    "Off opens them in a window of their own.",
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
            Languages if self.s.tab == 2 => self.languages(&translate::mine()),
            Languages => {
                self.option(
                    "Your language",
                    "Pages in other languages can be translated to this one.",
                    translate::name(&translate::mine()),
                    Click::SiteTab(2),
                    false,
                );
                self.toggle(
                    "translate",
                    "Offer to translate",
                    "Show a button in the address bar on pages in another language.",
                );
                self.caption("Languages on this PC");
                let list = translate::installed();
                if list.is_empty() {
                    self.info("None yet. A language is downloaded when you translate from it for the first time.");
                }
                for (pair, name, size) in list {
                    let about = format!("{} MB, from Mozilla", (size >> 20).max(1));
                    self.option(&name, &about, "Remove", Click::LanguageOff(pair), false);
                }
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
                    "Remove the boxes that adverts leave behind, as soon as they appear.",
                );
                self.toggle(
                    "fingers",
                    "Make this PC hard to recognise",
                    "Sites get slightly different pictures and sounds, so they cannot follow you without cookies.",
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
            SiteSettings => self.site_settings(),
            Passwords => self.passwords(),
            Profiles => self.people(),
            Privacy => {
                self.option(
                    "Search engine",
                    "Google, DuckDuckGo or Brave Search. A click changes it.",
                    engine().name,
                    Click::Engine,
                    true,
                );
                self.toggle(
                    "suggest",
                    "Search suggestions",
                    "Sends searches to your search engine as you type. Never in private windows.",
                );
                self.toggle(
                    "secure",
                    "Always use secure connections",
                    "Try HTTPS first and ask before opening a site without it.",
                );
                self.toggle(
                    "ask",
                    "Let sites ask for access",
                    "Camera, microphone, location and more. Off blocks every question.",
                );
                self.option(
                    "Site permissions",
                    "Sites with choices of their own.",
                    "Manage",
                    Click::SiteOpen(None),
                    false,
                );
                if !private() {
                    self.toggle(
                        "history",
                        "Save browsing history",
                        "Up to 3,000 recent addresses, encrypted on this PC.",
                    );
                    self.toggle(
                        "confirm",
                        "Ask where to save downloads",
                        "When off, WebView2 uses its default download location.",
                    );
                }
                self.toggle(
                    "youtube",
                    "YouTube download button",
                    "Below each video, to save it as MP4 or MP3. Gets the free yt-dlp from GitHub, about 26 MB.",
                );
                if !private() {
                    self.option(
                        "Import from another browser",
                        "Bring your bookmarks and history from Brave, Chrome, Edge, Firefox and others.",
                        "Import",
                        Click::ImportOpen(import::BOOKMARKS | import::HISTORY),
                        false,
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
                    "Choose what to delete now, or every time you close ViewZero.",
                    "Choose",
                    Click::ClearOpen,
                    false,
                );
                self.caption("Privacy defaults");
                self.info("Access is granted per site. You can change it at the left of the address.");
                self.info("Notifications are blocked unless you allow them for a site.");
                self.info("DNS resolution is managed by the operating system and WebView2.");
                self.info("Private windows skip saved history and download records.");
            }
            Downloads | Torrents | History | Bookmarks => self.library(),
            Tabs => {
                let (tabs, chips) = SCREEN.with_borrow(|s| (s.strip.tabs.clone(), s.strip.chips.clone()));
                for (i, tab) in tabs.iter().enumerate() {
                    let active = SCREEN.with_borrow(|s| s.at == i);
                    let group = chips.iter().find(|c| c.group.id == tab.group && !c.group.name.is_empty());
                    self.tab(tab, group.map_or("", |c| &c.group.name), active, Click::Cmd(Select(i)));
                }
            }
            Keys => {
                for key in [
                    "Ctrl+L     Address bar",
                    "Ctrl+T     New tab",
                    "Ctrl+W     Close tab",
                    "Ctrl+Shift+T     Reopen closed tab",
                    "F11     Full screen",
                    "F9     Reading mode",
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
                    "Ctrl+F     Find in the page",
                    "Ctrl+,     Settings",
                    "Ctrl + / − / 0     Adjust or reset zoom",
                    "Ctrl+Shift+Delete     Clear browsing data",
                ] {
                    self.info(key);
                }
            }
            About => {
                self.caption(concat!("ViewZero ", env!("CARGO_PKG_VERSION")));
                self.version();
                self.option(
                    "What's new",
                    "The changes in every version of ViewZero.",
                    "Show",
                    Click::News,
                    false,
                );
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
    unsafe fn version(&mut self) {
        use update::State::*;
        if private() {
            self.info("Private windows do not look for updates.");
            return;
        }
        let mb = |r: &update::Release| format!("{:.1} MB from GitHub", r.size as f64 / 1048576.);
        let (title, about, label, click) = match update::state() {
            Unknown | Checking => (
                "Looking for updates…".into(),
                format!("You have version {}.", update::CURRENT),
                "Checking…",
                Click::CheckApp,
            ),
            Latest => (
                "ViewZero is up to date".into(),
                format!("Version {} is the latest version.", update::CURRENT),
                "Check again",
                Click::CheckApp,
            ),
            Found(r) => (
                format!("ViewZero {} is available", r.version),
                format!("You have version {}  •  {}", update::CURRENT, mb(&r)),
                "Install",
                Click::Install,
            ),
            Getting(r, 100) => (
                format!("Installing ViewZero {}", r.version),
                "ViewZero closes and opens again.".into(),
                "Installing…",
                Click::CheckApp,
            ),
            Getting(r, n) => (
                format!("Downloading ViewZero {}", r.version),
                format!("{n}% of {}", mb(&r)),
                "Downloading…",
                Click::CheckApp,
            ),
            Failed(Some(r), why) => (
                format!("ViewZero {} was not installed", r.version),
                format!("{why} You still have version {}.", update::CURRENT),
                "Try again",
                Click::Install,
            ),
            Failed(None, why) => (
                "Could not look for updates".into(),
                format!("{why} You have version {}.", update::CURRENT),
                "Try again",
                Click::CheckApp,
            ),
        };
        let strong = matches!(click, Click::Install);
        self.option(&title, &about, label, click, strong);
        self.toggle(
            "app_updates",
            "Look for updates at launch",
            "Asks GitHub for the latest version. Nothing installs without your OK.",
        );
        self.toggle(
            "ext_updates",
            "Look for extension updates at launch",
            "Asks the Chrome Web Store. A dot on the Extensions button shows what it found.",
        );
    }
    unsafe fn library(&mut self) {
        let (x, w) = (self.x, self.w);
        let download = matches!(self.s.page, Downloads | Torrents);
        let kind = match self.s.page {
            Downloads => "downloads",
            Torrents => "finished",
            History => "history",
            _ => "bookmarks",
        };
        let torrents = self.s.page == Torrents;
        if download {
            self.button(
                rect(x, self.y, 151, 33),
                if torrents { "Torrents folder" } else { "Downloads folder" },
                if torrents { Click::TorrentFolder } else { Click::Folder },
                false,
            );
            self.y += 43;
            for job in if torrents { vec![] } else { api::progress() } {
                self.transfer(
                    (&job.file, &job.detail, job.percent),
                    (
                        job.button,
                        Click::Transfer(job.index, false),
                    ),
                    ("Cancel", Click::Transfer(job.index, true)),
                );
            }
            for t in if torrents { torrent::rows() } else { vec![] } {
                self.transfer(
                    (&t.name, &t.detail(), t.percent()),
                    (t.button(), Click::TorrentPress(t.key)),
                    ("Cancel", Click::TorrentCancel(t.key)),
                );
            }
        }
        if private() {
            self.info("Private windows do not save this list.");
            return;
        }
        if store::lost() {
            self.info("This list is encrypted for another Windows account, so it cannot be opened here.");
            self.info("Nothing new can be saved until you start with empty lists.");
            self.button(rect(x, self.y + 4, 150, 36), "Start over", Click::StartOver, false);
            return;
        }
        let query = self.s.filter.to_lowercase();
        let history = self.s.page == History;
        let wide = if history { 172 } else { 115 };
        let extra = if download { 0 } else { 92 };
        if !download {
            let what = if history { import::HISTORY } else { import::BOOKMARKS };
            self.button(rect(x + w - wide - 90, self.y, 82, 35), "Import", Click::ImportOpen(what), false);
        }
        self.g.panel(rect(x, self.y, w - wide - extra - 12, 35), 9, CARD);
        text(
            self.dc,
            rect(x + 14, self.y, w - wide - extra - 41, 35),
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
            rect(x + w - wide, self.y, wide, 35),
            if history { "Clear browsing data" } else { "Clear list" },
            if history { Click::ClearOpen } else { Click::Clear(kind) },
            false,
        );
        self.y += 47;
        let mut found = false;
        for i in 0..self.s.items.len() {
            let r = &self.s.items[i];
            if !query.is_empty()
                && !r[1].to_lowercase().contains(&query)
                && !r[3].to_lowercase().contains(&query)
            {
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
                Click::Reveal(value.clone())
            } else {
                Click::Visit(value.clone())
            };
            // For a file the name matters most, so the folder goes below it.
            let place = std::path::Path::new(&value);
            let (title, detail) = match (place.file_name(), place.parent()) {
                (Some(name), Some(folder)) if download => (
                    name.to_string_lossy().into_owned(),
                    format!("{date}   ·   {}", folder.display()),
                ),
                _ if r[3].is_empty() => (value.clone(), date),
                _ => (r[3].clone(), format!("{date}   ·   {value}")),
            };
            let lost = download && gone(&value);
            let detail = if lost { format!("{GONE}   ·   {detail}") } else { detail };
            let end = if download && !lost { 193 } else { 64 };
            let hot = self.hit(rect(x, y, w - end, 58), action);
            let back = if lost && flashing(&value) {
                0x54391f
            } else if hot {
                0x2a2438
            } else {
                CARD
            };
            self.g.panel(rect(x, y, w, 58), 11, back);
            text(
                self.dc,
                rect(x + 15, y + 3, w - end - 19, 28),
                &title,
                14,
                550,
                if lost { MUTED } else { WHITE },
                false,
            );
            text(
                self.dc,
                rect(x + 15, y + 29, w - end - 19, 22),
                &detail,
                12,
                400,
                if lost { WARN } else { MUTED },
                false,
            );
            if download && !lost {
                let place = rect(x + w - 181, y + 12, 122, 33);
                self.button(place, "Open in folder", Click::Reveal(value), false);
            }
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
            ("about", About, 1050, 646),
            ("menu", Menu, 322, 566),
            ("shield", Shield, 394, 490),
            ("downloads", Downloads, 1000, 600),
            ("torrents", Torrents, 1000, 600),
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
