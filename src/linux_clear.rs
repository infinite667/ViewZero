// Deletes browsing data, now or when the last window closes, with the same choices as on Windows.
// The web engine keeps cookies, site data and its cache. The rest is in ViewZero's own files.
use super::*;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_set_modal(w: P, on: i32);
    fn gtk_window_set_decorated(w: P, on: i32);
    fn gtk_window_set_transient_for(w: P, parent: P);
    fn gtk_window_set_resizable(w: P, on: i32);
    fn gtk_window_set_position(w: P, at: i32);
    fn gtk_check_button_new() -> P;
    fn gtk_toggle_button_set_active(b: P, on: i32);
    fn gtk_widget_set_sensitive(w: P, on: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_main_context_iteration(c: P, block: i32) -> i32;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_get_website_data_manager(c: P) -> P;
    fn webkit_website_data_manager_clear(m: P, types: u32, span: i64, cancel: P, done: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_web_context_get_favicon_database(c: P) -> P;
    fn webkit_favicon_database_clear(d: P);
}
const HISTORY: u8 = 1;
const COOKIES: u8 = 2;
const CACHE: u8 = 4;
const DOWNLOADS: u8 = 8;
const SITES: u8 = 16;
// WebKitGTK's number for cookies among its kinds of data.
const ENGINE_COOKIES: u32 = 256;
const RANGES: [(&str, u64); 5] = [("Last 15 min", 900), ("Last hour", 3600), ("24 hours", 86400), ("7 days", 604800), ("All time", 0)];
const KINDS: [(u8, &str, &str); 5] = [
    (HISTORY, "Browsing history", "exit_history"),
    (COOKIES, "Cookies and other site data", "exit_cookies"),
    (CACHE, "Cached images and files", "exit_cache"),
    (DOWNLOADS, "Download history", "exit_downloads"),
    (SITES, "Site and Shields settings", ""),
];
#[derive(Clone, Copy)]
struct Menu {
    exit: bool,
    range: usize,
    now: u8,
    later: u8,
    done: bool,
}
thread_local! {
    static MENU: Cell<Menu> = const { Cell::new(Menu { exit: false, range: 2, now: 15, later: 0, done: false }) };
    static WINDOW: Cell<P> = const { Cell::new(NIL) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<u8> = const { Cell::new(0) };
}

// ---- Files
use files::path as data;
use files::{read, remove};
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
// When each address was last visited, so that history can be deleted by time.
pub fn record(url: &str) {
    files::change("visits.txt", |old| {
        let same = |l: &&str| l.split_once('\t').is_some_and(|v| v.1 == url);
        let times = old.lines().find(same).map_or(0, times);
        let mut lines: Vec<&str> = old.lines().filter(|l| !same(l)).collect();
        let new = format!("{} {}\t{url}", seconds(), times + 1);
        lines.push(&new);
        lines[lines.len().saturating_sub(5000)..].join("\n")
    });
}
// How often a page was opened, from its line.
fn times(line: &str) -> i32 {
    line.split([' ', '\t']).nth(1).and_then(|n| n.parse().ok()).unwrap_or(1)
}
pub fn visits() -> std::collections::HashMap<String, i32> {
    read("visits.txt").lines().filter_map(|l| Some((l.split_once('\t')?.1.to_owned(), times(l)))).collect()
}
fn visited_since(visits: &str, from: u64) -> HashSet<&str> {
    visits
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|v| v.0.split(' ').next().unwrap_or_default().parse::<u64>().is_ok_and(|t| t >= from))
        .map(|v| v.1)
        .collect()
}
// History without the addresses that are to go. Visits from before times were kept stay.
fn without(history: &str, gone: &HashSet<&str>) -> String {
    history
        .lines()
        .filter(|l| !gone.contains(l.split('\t').next().unwrap_or_default()))
        .map(|l| format!("{l}\n"))
        .collect()
}
// Takes one page out of the history.
pub fn forget_page(url: &str) {
    files::change("history.txt", |old| without(old, &HashSet::from([url])));
    files::change("visits.txt", |old| old.lines().filter(|l| l.split_once('\t').is_none_or(|v| v.1 != url)).collect::<Vec<_>>().join("\n"));
}
fn forget_history(from: u64) {
    if from == 0 {
        remove("history.txt");
        remove("visits.txt");
    } else {
        let visits = read("visits.txt");
        let gone = visited_since(&visits, from);
        files::write("history.txt", &without(&read("history.txt"), &gone));
        let kept: Vec<&str> = visits.lines().filter(|l| l.split_once('\t').is_some_and(|v| !gone.contains(v.1))).collect();
        files::write("visits.txt", &kept.join("\n"));
    }
    // The tabs to open again are addresses too.
    remove("tabs.txt");
}

// ---- Deleting
unsafe extern "C" fn engine_done(_: P, _: P, _: P) {
    PENDING.set(PENDING.get().saturating_sub(1));
    if PENDING.get() > 0 {
        return;
    }
    BUSY.set(false);
    if !WINDOW.get().is_null() {
        let mut m = MENU.get();
        m.done = true;
        MENU.set(m);
        draw();
    }
}
unsafe fn context() -> P {
    if CONTEXT.get().is_null() {
        webkit_web_context_get_default()
    } else {
        CONTEXT.get()
    }
}
// Returns true while the web engine is still deleting.
unsafe fn delete(what: u8, from: u64) -> bool {
    if what & HISTORY != 0 {
        forget_history(from);
    }
    if what & DOWNLOADS != 0 {
        downloads::forget(from);
    }
    if what & SITES != 0 {
        sites::forget();
        shield::forget_choices();
    }
    let mut types = 0;
    if what & COOKIES != 0 {
        // Sessions, storage, databases, plugins, cookies, device ids, HSTS, tracking data and workers.
        types |= 8 | 16 | 32 | 64 | 128 | 256 | 512 | 1024 | 2048 | 4096;
    }
    if what & CACHE != 0 {
        // Memory, disk, offline applications and the DOM cache.
        types |= 1 | 2 | 4 | 8192;
        let icons = webkit_web_context_get_favicon_database(context());
        if !icons.is_null() {
            webkit_favicon_database_clear(icons);
        }
    }
    if types == 0 {
        return false;
    }
    BUSY.set(true);
    let span = if from == 0 { 0 } else { seconds().saturating_sub(from) as i64 * 1_000_000 };
    let manager = webkit_web_context_get_website_data_manager(context());
    // The engine cannot delete cookies by time and would keep them all, so they all go.
    if span != 0 && types & ENGINE_COOKIES != 0 {
        types &= !ENGINE_COOKIES;
        PENDING.set(PENDING.get() + 1);
        webkit_website_data_manager_clear(manager, ENGINE_COOKIES, 0, NIL, engine_done, NIL);
    }
    PENDING.set(PENDING.get() + 1);
    webkit_website_data_manager_clear(manager, types, span, NIL, engine_done, NIL);
    true
}

// ---- On exit
fn saved() -> u8 {
    if private() {
        return 0;
    }
    KINDS.iter().filter(|k| !k.2.is_empty() && vault::page::pref(k.2, false)).map(|k| k.0).sum()
}
// Whether another normal ViewZero window is open.
fn another() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    std::fs::read_dir("/proc").is_ok_and(|all| {
        all.flatten().any(|e| {
            e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()).is_some_and(|pid| pid != std::process::id())
                && std::fs::read_link(e.path().join("exe")).is_ok_and(|x| x == me)
                && !std::fs::read(e.path().join("cmdline")).unwrap_or_default().split(|b| *b == 0).any(|a| a == b"--private")
        })
    })
}
unsafe extern "C" fn overdue(_: P) -> i32 {
    delete(saved(), 0);
    0
}
// At the start: finishes what a window could not do when it closed, such as after a crash.
pub unsafe fn begin() {
    let what = saved();
    if what == 0 || another() {
        return;
    }
    if data("exit_due").exists() {
        // History goes at once, before the tabs are read. The engine needs its first view.
        delete(what & (HISTORY | DOWNLOADS), 0);
        g_idle_add(overdue, NIL);
    }
    let _ = std::fs::write(data("exit_due"), "");
}
// After the last window has closed.
pub unsafe fn leaving() {
    let what = saved();
    if what == 0 || another() {
        return;
    }
    if delete(what, 0) {
        for _ in 0..500 {
            while g_main_context_iteration(NIL, 0) != 0 {}
            if !BUSY.get() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if !BUSY.get() {
        let _ = std::fs::remove_file(data("exit_due"));
    }
}

// ---- The menu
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
// What each choice would delete, in words.
unsafe fn about(kind: u8, m: Menu) -> String {
    let from = since(m.range);
    match (m.exit, kind) {
        (true, HISTORY) => "Also the tabs that would open again".into(),
        (false, COOKIES) if from != 0 => "All cookies, whatever their age. Signs you out of most sites".into(),
        (_, COOKIES) => "Signs you out of most sites".into(),
        (true, CACHE) => "Pages load a little slower the next time".into(),
        (true, _) => "The list only. The files themselves stay".into(),
        (_, HISTORY) => {
            let (history, visits) = (read("history.txt"), read("visits.txt"));
            let recent = visited_since(&visits, from);
            let mut sites: Vec<String> = vec![];
            for url in history.lines().rev().filter_map(|l| l.split('\t').next()) {
                let host = crate::rules::hostname(url);
                if (from == 0 || recent.contains(url)) && !host.is_empty() && !sites.contains(&host) {
                    sites.push(host);
                }
            }
            match &sites[..] {
                [] => "None".into(),
                [one] => format!("From {one}"),
                [first, rest @ ..] => format!("From {first} + {} more", rest.len()),
            }
        }
        (_, CACHE) if private() => "From this private window".into(),
        (_, CACHE) => {
            let folder = PathBuf::from(string(g_get_user_cache_dir())).join("viewzero");
            match size(&folder) / 1_000_000 {
                0 => "Less than 1 MB".into(),
                mb if from == 0 => format!("{mb} MB"),
                mb => format!("Less than {} MB", mb + 1),
            }
        }
        (_, SITES) => match sites::count() {
            0 => "None".into(),
            1 => "1 choice".into(),
            n => format!("{n} choices"),
        },
        _ => match downloads::count(from) {
            0 => "None. Your files are never deleted".into(),
            1 => "1 item. The file itself stays".into(),
            n => format!("{n} items. The files themselves stay"),
        },
    }
}
unsafe fn label(into: P, words: &str, name: &str) {
    let l = gtk_label_new(c(words).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_box_pack_start(into, l, 0, 0, 0);
}
unsafe fn button(into: P, words: &str, lit: bool, code: usize, wide: i32) -> P {
    let b = gtk_button_new_with_label(c(words).as_ptr());
    gtk_widget_set_name(b, c(if lit { "main" } else { "soft" }).as_ptr());
    on(b, "clicked", clicked as P, code);
    gtk_box_pack_start(into, b, wide, wide, 0);
    b
}
// Builds the menu again, so that it always shows the present choices.
unsafe fn draw() {
    let win = WINDOW.get();
    if win.is_null() {
        return;
    }
    let old = gtk_bin_get_child(win);
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    let m = MENU.get();
    let body = gtk_box_new(1, 10);
    gtk_widget_set_name(body, c"clear".as_ptr());
    gtk_widget_set_size_request(body, 472, -1);
    let tabs = gtk_box_new(0, 8);
    button(tabs, "Delete browsing data", !m.exit, 1, 1);
    button(tabs, "Delete data on exit", m.exit, 2, 1);
    gtk_box_pack_start(body, tabs, 0, 0, 0);
    if m.exit {
        label(body, "Delete these every time you close ViewZero:", "site");
    } else {
        let ranges = gtk_box_new(0, 6);
        for (i, (name, _)) in RANGES.iter().enumerate() {
            button(ranges, name, m.range == i, 10 + i, 1);
        }
        gtk_box_pack_start(body, ranges, 0, 0, 0);
    }
    let ticks = if m.exit { m.later } else { m.now };
    let card = gtk_box_new(1, 0);
    gtk_widget_set_name(card, c"ticks".as_ptr());
    gtk_box_pack_start(body, card, 0, 0, 0);
    for (i, (kind, name, key)) in KINDS.iter().enumerate() {
        // The choices for sites have no switch for the exit, as on Windows.
        if m.exit && key.is_empty() {
            continue;
        }
        let tick = gtk_check_button_new();
        let words = gtk_box_new(1, 0);
        label(words, name, "site");
        let more = match (m.exit, *kind) {
            (true, HISTORY) => "Also the tabs that would open again".to_owned(),
            (true, CACHE) => "Pages load a little slower the next time".to_owned(),
            (true, DOWNLOADS) => "The list only. The files themselves stay".to_owned(),
            _ => about(*kind, m),
        };
        label(words, &more, "detail");
        gtk_container_add(tick, words);
        gtk_toggle_button_set_active(tick, (ticks & kind != 0) as i32);
        on(tick, "toggled", clicked as P, 20 + i);
        gtk_box_pack_start(card, tick, 0, 0, 0);
    }
    let busy = BUSY.get();
    let notes = if m.exit && private() {
        "Private windows always delete everything."
    } else if m.exit {
        "This happens when the last ViewZero window closes.\nPermissions stay. Shields changes are always forgotten on exit."
    } else if busy {
        "Deleting…"
    } else if m.done {
        "Deleted from this PC."
    } else {
        "Deletes from this PC. Bookmarks and downloaded files stay.\nSaved passwords stay too. ViewZero never saves other form entries."
    };
    label(body, notes, "detail");
    let foot = gtk_box_new(0, 8);
    gtk_widget_set_halign(foot, 2);
    let done = !m.exit && m.done;
    button(foot, if done { "Done" } else { "Cancel" }, done, 3, 0);
    let (words, code, ready) = if m.exit {
        ("Save", 5, !private() && m.later != saved())
    } else {
        ("Delete data", 4, m.now != 0 && !done && !busy)
    };
    let go = button(foot, words, ready, code, 0);
    gtk_widget_set_sensitive(go, ready as i32);
    gtk_box_pack_start(body, foot, 0, 0, 0);
    gtk_container_add(win, body);
    gtk_widget_show_all(win);
}
unsafe extern "C" fn act(code: P) -> i32 {
    let code = code as usize;
    let mut m = MENU.get();
    match code {
        1 | 2 => m.exit = code == 2,
        3 => {
            gtk_widget_destroy(WINDOW.get());
            return 0;
        }
        4 => {
            crate::browser::forget_closed();
            if !delete(m.now, since(m.range)) {
                m.done = true;
            }
        }
        5 => {
            for (kind, _, key) in KINDS.into_iter().filter(|k| !k.2.is_empty()) {
                if vault::page::pref(key, false) != (m.later & kind != 0) {
                    vault::page::flip_pref(key);
                }
            }
            // The engine already holds data from before this choice.
            if m.later != 0 {
                let _ = std::fs::write(data("exit_due"), "");
            }
            gtk_widget_destroy(WINDOW.get());
            return 0;
        }
        10..=14 => (m.range, m.done) = (code - 10, false),
        _ => {
            if m.exit {
                m.later ^= KINDS[code - 20].0;
            } else {
                m.now ^= KINDS[code - 20].0;
                m.done = false;
            }
        }
    }
    MENU.set(m);
    draw();
    0
}
// Acts a moment later, because the menu is built again and the button goes with it.
unsafe extern "C" fn clicked(_: P, code: P) {
    g_idle_add(act, code);
}
unsafe extern "C" fn closed(_: P, _: P) {
    WINDOW.set(NIL);
    extra::redraw();
}
unsafe extern "C" fn key(win: P, event: P, _: P) -> i32 {
    let mut key = 0;
    gdk_event_get_keyval(event, &mut key);
    if key == 0xff1b {
        gtk_widget_destroy(win);
        return 1;
    }
    0
}
pub unsafe fn open() {
    if !WINDOW.get().is_null() {
        gtk_widget_destroy(WINDOW.get());
    }
    let win = gtk_window_new(0);
    gtk_window_set_title(win, c"Clear browsing data".as_ptr());
    gtk_window_set_transient_for(win, WIN.get());
    gtk_window_set_modal(win, 1);
    gtk_window_set_resizable(win, 0);
    gtk_window_set_decorated(win, 0);
    gtk_window_set_position(win, 4);
    on(win, "destroy", closed as P, 0);
    on(win, "key-press-event", key as P, 0);
    gtk_widget_set_name(win, if ask::round(win) { c"clearround".as_ptr() } else { c"clearsquare".as_ptr() });
    WINDOW.set(win);
    let mut m = MENU.get();
    (m.exit, m.done, m.later) = (false, false, saved());
    MENU.set(m);
    draw();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_is_deleted_by_time() {
        let visits = "100\thttps://old.example/\n200\thttps://new.example/";
        let gone = visited_since(visits, 150);
        let history = "https://untimed.example/\tA\nhttps://old.example/\tB\nhttps://new.example/\tC\n";
        assert_eq!(without(history, &gone), "https://untimed.example/\tA\nhttps://old.example/\tB\n");
    }
}
