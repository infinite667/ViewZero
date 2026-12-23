// Deletes browsing data, now or whenever the last window closes. The web engine keeps cookies,
// site data and its cache. Everything else is in ViewZero's own database.
use super::*;
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub const DONE: u32 = WM_APP + 16;
pub const LATE: usize = 7;
const HISTORY: u8 = 1;
const COOKIES: u8 = 2;
const CACHE: u8 = 4;
const DOWNLOADS: u8 = 8;
const SITES: u8 = 16;
pub const RANGES: [(&str, u64); 5] = [
    ("Last 15 min", 15 * 60),
    ("Last hour", 3600),
    ("24 hours", 24 * 3600),
    ("7 days", 7 * 24 * 3600),
    ("All time", 0),
];
pub const KINDS: [(u8, &str, &str); 5] = [
    (HISTORY, "Browsing history", "exit_history"),
    (COOKIES, "Cookies and other site data", "exit_cookies"),
    (CACHE, "Cached images and files", "exit_cache"),
    (DOWNLOADS, "Download history", "exit_downloads"),
    (SITES, "Site and Shields settings", ""),
];
#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Choose,
    Working,
    Finished,
    Failed,
}
#[derive(Clone)]
pub struct Menu {
    pub exit: bool,
    pub range: usize,
    pub now: u8,
    pub later: u8,
    pub step: Step,
    // What each choice would delete, in words.
    pub about: Vec<String>,
}
thread_local! {
    static MENU: RefCell<Menu> = const { RefCell::new(Menu {
        exit: false, range: 2, now: 15, later: 0, step: Step::Choose, about: vec![],
    }) };
    static LEAVING: Cell<bool> = const { Cell::new(false) };
    static STARTUP: Cell<bool> = const { Cell::new(false) };
}
pub fn menu() -> Menu {
    MENU.with_borrow(|m| m.clone())
}
pub fn saved() -> u8 {
    if private() {
        return 0;
    }
    KINDS.iter().filter(|k| !k.2.is_empty() && store::pref(k.2)).map(|k| k.0).sum()
}
pub fn prepare() {
    MENU.with_borrow_mut(|m| {
        m.exit = false;
        m.later = saved();
        if m.step != Step::Working {
            m.step = Step::Choose;
        }
    });
    describe();
}
pub fn tab(exit: bool) {
    MENU.with_borrow_mut(|m| m.exit = exit);
}
pub fn range(i: usize) {
    MENU.with_borrow_mut(|m| {
        m.range = i;
        if m.step != Step::Working {
            m.step = Step::Choose;
        }
    });
    describe();
}
pub fn tick(kind: u8) {
    MENU.with_borrow_mut(|m| {
        *(if m.exit { &mut m.later } else { &mut m.now }) ^= kind;
        if m.step != Step::Working {
            m.step = Step::Choose;
        }
    });
}
pub fn save() {
    let later = menu().later;
    for (kind, _, key) in KINDS.iter().filter(|k| !k.2.is_empty()) {
        store::set(key, later & kind != 0);
    }
    // The engine already holds data from before this choice.
    store::set("exit_due", later != 0);
}
fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
// The first moment to delete from. Zero stands for everything.
fn since(range: usize) -> u64 {
    match RANGES[range].1 {
        0 => 0,
        n => seconds().saturating_sub(n),
    }
}
fn size(folder: &Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => size(&e.path()),
            Ok(m) => m.len(),
            _ => 0,
        })
        .sum()
}
fn describe() {
    let from = since(menu().range);
    let mut sites: Vec<String> = vec![];
    for url in store::since("history", from) {
        let host = crate::shield::hostname(&url);
        if !host.is_empty() && !sites.contains(&host) {
            sites.push(host);
        }
    }
    let history = match &sites[..] {
        [] => "None".into(),
        [one] => format!("From {one}"),
        [first, rest @ ..] => format!("From {first} + {} more", rest.len()),
    };
    let profile = store::folder().join(r"WebView2\EBWebView\Default");
    let bytes = size(&profile.join("Cache")) + size(&profile.join("Code Cache"));
    let cache = match (private(), bytes / 1_000_000) {
        (true, _) => "From this private window".into(),
        (_, 0) => "Less than 1 MB".into(),
        (_, mb) if from == 0 => format!("{mb} MB"),
        (_, mb) => format!("Less than {} MB", mb + 1),
    };
    let files = store::since("downloads", from).len() + store::since("finished", from).len();
    let downloads = match files {
        0 => "None. Your files are never deleted".into(),
        1 => "1 item. The file itself stays".into(),
        n => format!("{n} items. The files themselves stay"),
    };
    let about = vec![
        history,
        "Signs you out of most sites".into(),
        cache,
        downloads,
        "Permissions and Shields changes in this window".into(),
    ];
    MENU.with_borrow_mut(|m| m.about = about);
}
fn lists(what: u8, from: u64) {
    let mut kinds = vec![];
    if what & HISTORY != 0 {
        kinds.push("history");
        // The tabs to open again are addresses too.
        store::clear("session");
        crate::browser::forget_closed();
    }
    if what & DOWNLOADS != 0 {
        kinds.extend(["downloads", "finished"]);
    }
    for kind in kinds {
        store::clear_since(kind, from);
    }
}
fn engine(what: u8, from: u64) -> bool {
    use COREWEBVIEW2_BROWSING_DATA_KINDS as K;
    let kinds: i32 = [
        (HISTORY, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY),
        (COOKIES, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE),
        (CACHE, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE),
        (DOWNLOADS, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY),
    ]
    .iter()
    .filter(|k| what & k.0 != 0)
    .fold(0, |all, k| all | k.1 .0);
    if kinds != 0 {
        extension::clear(K(kinds), from);
    }
    kinds != 0
}
pub fn start() {
    let m = menu();
    if m.step == Step::Working || m.now == 0 {
        return;
    }
    let from = since(m.range);
    MENU.with_borrow_mut(|m| m.step = Step::Working);
    lists(m.now, from);
    if m.now & SITES != 0 {
        protection::forget();
        site::forget();
    }
    if !engine(m.now, from) {
        finished(true);
    }
}
// Called by the engine.
pub fn finished(ok: bool) {
    if ok && (LEAVING.get() || STARTUP.replace(false)) {
        store::set("exit_due", false);
        if !LEAVING.get() {
            // This window goes on, so there will be new data.
            used();
            return;
        }
    }
    if LEAVING.get() {
        unsafe { PostMessageW(hwnd(), DONE, 0, 0) };
        return;
    }
    let working = menu().step == Step::Working;
    MENU.with_borrow_mut(|m| m.step = if ok { Step::Finished } else { Step::Failed });
    describe();
    if working && !panel::refresh_clear() && !ok {
        actions::alert("ViewZero could not delete all of the chosen data. Please try again.");
    }
}

// ---- When the last window closes
// The engine is about to store data that has to be deleted later. If Windows shuts down or
// ViewZero is stopped before that, the next start does it.
pub fn used() {
    if saved() != 0 {
        store::set("exit_due", true);
    }
}
fn alone() -> bool {
    unsafe {
        let (class, title) = (windows::core::w!("ViewZero").0, windows::core::w!("ViewZero").0);
        let mut win = null_mut();
        loop {
            // Private windows have another title.
            win = FindWindowExW(null_mut(), win, class, title);
            if win.is_null() {
                return true;
            }
            if win != hwnd() {
                return false;
            }
        }
    }
}
pub fn begin() {
    let what = saved();
    if what != 0 && store::pref("exit_due") && alone() {
        lists(what, 0);
        STARTUP.set(true);
        if !engine(what, 0) {
            finished(true);
        }
    }
}
pub fn leaving() -> bool {
    LEAVING.get()
}
// Returns true while the engine still has something to delete.
pub fn leave() -> bool {
    let what = saved();
    if what == 0 || !alone() {
        return false;
    }
    lists(what, 0);
    if !store::pref("exit_due") {
        return false;
    }
    LEAVING.set(true);
    true
}
pub fn leave_engine() {
    if !engine(saved(), 0) {
        finished(true);
    }
}
