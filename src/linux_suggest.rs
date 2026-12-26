// Searches that the engine suggests, listed below the field as the person types. Windows does
// the same in suggest.rs. Addresses and private windows send nothing.
use super::*;
use crate::matching::{best, complete, plain, Found};
use std::{
    cell::RefCell,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_set_relative_to(p: P, widget: P);
    fn gtk_popover_set_modal(p: P, on: i32);
    fn gtk_popover_set_position(p: P, position: i32);
    fn gtk_popover_popdown(p: P);
    fn gtk_widget_is_focus(w: P) -> i32;
    fn gtk_widget_set_can_focus(w: P, on: i32);
    fn gtk_editable_set_position(e: P, position: i32);
    fn gtk_editable_get_position(e: P) -> i32;
    fn gtk_editable_select_region(e: P, from: i32, to: i32);
    fn gtk_label_set_ellipsize(l: P, how: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
// The same base that browser.rs uses. View::navigate turns it into the chosen engine.
const SEARCH_PAGE: &str = "https://www.google.com/search";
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
    // Where it goes, and what the field shows for it.
    url: String,
    typed: String,
    // Whether the × can take it out of the history.
    saved: bool,
}
#[derive(Default)]
struct List {
    entry: usize,
    typed: String,
    // The person added a letter, so the address may be completed.
    grew: bool,
    // The first row is already completed in the field.
    completed: bool,
    // When the words still have to be sent.
    since: Option<Instant>,
    busy: bool,
    ticking: bool,
    online: (String, Vec<String>),
    rows: Vec<Row>,
    lines: Vec<usize>,
    at: Option<usize>,
}
thread_local! {
    static LIST: RefCell<List> = RefCell::default();
    static POPOVER: Cell<P> = const { Cell::new(NIL) };
    // Set while this file itself changes the text of a field.
    static QUIET: Cell<bool> = const { Cell::new(false) };
}
static ANSWER: Mutex<Option<(String, Vec<String>)>> = Mutex::new(None);
fn answer() -> MutexGuard<'static, Option<(String, Vec<String>)>> {
    ANSWER.lock().unwrap_or_else(PoisonError::into_inner)
}

// For the address bar and for the search field of the new tab.
pub unsafe fn attach(entry: P) {
    on(entry, "changed", changed as P, 0);
    on(entry, "key-press-event", pressed as P, 0);
    on(entry, "focus-out-event", left as P, 0);
    on(entry, "activate", activated as P, 0);
}
fn wanted(typed: &str) -> bool {
    !private()
        && vault::page::pref("suggest", true)
        && (2..=100).contains(&typed.chars().count())
        && !typed.contains("://")
        && resolve(typed).is_some_and(|u| u.starts_with(SEARCH_PAGE))
}
unsafe extern "C" fn changed(entry: P, _: P) {
    if QUIET.get() {
        return;
    }
    // Text that ViewZero puts there has no keyboard focus, or is a whole address.
    if gtk_widget_is_focus(entry) == 0 {
        if LIST.with_borrow(|l| l.entry == entry as usize) {
            hide();
        }
        return;
    }
    let typed = string(gtk_entry_get_text(entry));
    if typed.trim().is_empty() || typed.len() > 300 {
        return hide();
    }
    if vault::page::pref("warm", true) {
        warm();
    }
    LIST.with_borrow_mut(|l| {
        let before = if l.entry == entry as usize { std::mem::take(&mut l.typed) } else { String::new() };
        l.grew = typed.chars().count() == before.chars().count() + 1 && typed.starts_with(&before);
        (l.entry, l.typed) = (entry as usize, typed);
    });
    // The field is still in the middle of the change here.
    g_idle_add(refresh, NIL);
}
unsafe extern "C" fn refresh(_: P) -> i32 {
    let (entry, typed, grew) = LIST.with_borrow_mut(|l| (l.entry as P, l.typed.clone(), std::mem::take(&mut l.grew)));
    if entry.is_null() || typed.is_empty() || string(gtk_entry_get_text(entry)) != typed {
        return 0;
    }
    let length = typed.chars().count() as i32;
    let end = gtk_editable_get_position(entry) == length;
    let online = LIST.with_borrow(|l| if fits(&l.online.0, typed.trim()) { l.online.1.clone() } else { vec![] });
    let (rows, rest) = build(&typed, &online, grew && end);
    if let Some(rest) = rest.as_ref().filter(|r| !r.is_empty()) {
        QUIET.set(true);
        gtk_entry_set_text(entry, c(&format!("{typed}{rest}")).as_ptr());
        // The next letter replaces the rest.
        gtk_editable_select_region(entry, -1, length);
        QUIET.set(false);
    }
    let start = LIST.with_borrow_mut(|l| {
        (l.rows, l.at, l.completed) = (rows, None, rest.is_some());
        l.since = wanted(typed.trim()).then(Instant::now);
        l.since.is_some() && !std::mem::replace(&mut l.ticking, true)
    });
    show();
    if start {
        g_timeout_add(60, tick, NIL);
    }
    0
}
fn fits(asked: &str, typed: &str) -> bool {
    !asked.is_empty() && typed.starts_with(asked)
}
// The saved pages of this PC. Private windows know none.
fn saved() -> Vec<Found> {
    if private() {
        return vec![];
    }
    let visits = clear::visits();
    let found = |url: &str, title: String, bookmark: bool| Found {
        // The × is for history. A bookmark has its own page.
        id: !bookmark as i64,
        visits: visits.get(url).copied().unwrap_or(1),
        url: url.into(),
        title,
        bookmark,
    };
    let titles = files::read("bookmark-titles.txt");
    let titles: std::collections::HashMap<&str, &str> = titles.lines().filter_map(|l| l.split_once('\t')).collect();
    let mut all: Vec<Found> = extra::marks()
        .iter()
        .rev()
        .map(|u| found(u, titles.get(u.as_str()).copied().unwrap_or_default().into(), true))
        .collect();
    let history = files::read("history.txt");
    all.extend(history.lines().rev().map(|l| {
        let (url, title) = l.split_once('\t').unwrap_or((l, ""));
        found(url, title.into(), false)
    }));
    all
}
fn build(typed: &str, online: &[String], grew: bool) -> (Vec<Row>, Option<String>) {
    let mut all = saved();
    for (title, url) in crate::browser::LINKS {
        all.push(Found { id: 0, url: url.into(), title: title.into(), visits: 0, bookmark: false });
    }
    let found = best(typed, all);
    let mut rows = vec![];
    let done = if grew { complete(typed, &found) } else { None };
    let kind = |f: &Found| if f.bookmark { Kind::Bookmark } else { Kind::Page };
    if let Some((rest, url)) = &done {
        let same = found.iter().find(|f| plain(&f.url) == plain(url));
        let addr = plain(url).trim_end_matches('/').to_string();
        rows.push(Row {
            kind: same.map_or(Kind::Page, kind),
            label: same.map(|f| f.title.clone()).filter(|t| !t.is_empty()).unwrap_or(addr.clone()),
            detail: addr,
            url: url.clone(),
            typed: format!("{typed}{rest}"),
            saved: same.is_some_and(|f| f.id != 0),
        });
    }
    let searching = |words: &str, detail: String| Row {
        kind: Kind::Search,
        label: words.into(),
        detail,
        url: search(words).unwrap_or_default(),
        typed: words.into(),
        saved: false,
    };
    match resolve(typed) {
        Some(url) if !url.starts_with(SEARCH_PAGE) || typed.contains("://") => {
            rows.push(Row { kind: Kind::Address, label: typed.into(), detail: "Open this address".into(), url, typed: typed.into(), saved: false })
        }
        _ => rows.push(searching(typed.trim(), format!("{} Search", engine().0))),
    }
    let few = if found.is_empty() { 7 } else { 4 };
    rows.extend(online.iter().take(few).map(|s| searching(s, String::new())));
    let first = done.as_ref().map(|d| plain(&d.1).to_string());
    let left = 9usize.saturating_sub(rows.len());
    for f in found.iter().filter(|f| Some(plain(&f.url)) != first.as_deref()).take(left) {
        let addr = plain(&f.url).to_string();
        rows.push(Row {
            kind: kind(f),
            label: if f.title.is_empty() { addr.clone() } else { f.title.clone() },
            typed: addr.clone(),
            detail: addr,
            url: f.url.clone(),
            saved: f.id != 0,
        });
    }
    (rows, done.map(|d| d.0))
}
fn engine() -> (&'static str, &'static str) {
    if vault::page::pref("brave", false) {
        ("Brave", "https://search.brave.com/api/suggest?")
    } else if vault::page::pref("duck", false) {
        ("DuckDuckGo", "https://duckduckgo.com/ac/?type=list&")
    } else {
        ("Google", "https://www.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&")
    }
}
fn fetch(route: &str, typed: &str) -> Vec<String> {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let url = format!("{route}{}", query.append_pair("q", typed).finish());
    let out = std::process::Command::new("curl")
        .args(["--silent", "--fail", "--proto", "=https", "--max-time", "5", "--max-filesize", "65536"])
        .arg(url)
        .output();
    out.ok().filter(|o| o.status.success()).map(|o| parse(&o.stdout)).unwrap_or_default()
}
fn parse(data: &[u8]) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(data).unwrap_or_default();
    let words = v[1].as_array().into_iter().flatten().filter_map(|s| s.as_str());
    words.filter(|s| s.len() <= 120 && clean(s)).take(7).map(str::to_owned).collect()
}
// Runs only while words wait to be sent or an answer is on its way.
unsafe extern "C" fn tick(_: P) -> i32 {
    let arrived = answer().take();
    if let Some((asked, mut words)) = arrived {
        words.retain(|w| !w.eq_ignore_ascii_case(&asked));
        let (fresh, typed, completed) = LIST.with_borrow_mut(|l| {
            l.busy = false;
            l.online = (asked.clone(), words.clone());
            // The rows must not move under a choice.
            (l.entry != 0 && l.at.is_none() && !l.rows.is_empty() && fits(&asked, l.typed.trim()), l.typed.clone(), l.completed)
        });
        if fresh {
            let rows = build(&typed, &words, completed).0;
            LIST.with_borrow_mut(|l| l.rows = rows);
            show();
        }
    }
    let send = LIST.with_borrow_mut(|l| {
        if l.busy || !l.since.is_some_and(|t| t.elapsed() >= Duration::from_millis(130)) {
            return None;
        }
        (l.since, l.busy) = (None, true);
        Some(l.typed.trim().to_owned())
    });
    if let Some(typed) = send {
        // The settings are read on the thread of the window, and only the request leaves it.
        let route = engine().1;
        std::thread::spawn(move || {
            let words = fetch(route, &typed);
            *answer() = Some((typed, words));
        });
    }
    LIST.with_borrow_mut(|l| {
        l.ticking = l.busy || l.since.is_some();
        l.ticking as i32
    })
}
unsafe fn popover(entry: P) -> P {
    if POPOVER.get().is_null() {
        let p = gtk_popover_new(entry);
        gtk_widget_set_name(p, c"panel".as_ptr());
        // It must not take the keyboard from the field.
        gtk_popover_set_modal(p, 0);
        gtk_popover_set_position(p, 3);
        POPOVER.set(p);
    }
    gtk_popover_set_relative_to(POPOVER.get(), entry);
    POPOVER.get()
}
unsafe fn show() {
    let (entry, rows) = LIST.with_borrow(|l| (l.entry as P, l.rows.clone()));
    if rows.is_empty() || entry.is_null() || gtk_widget_is_focus(entry) == 0 {
        return close_list();
    }
    let list = popover(entry);
    gtk_container_foreach(list, remove, NIL);
    let body = gtk_box_new(1, 0);
    let wide = (f64::from(gtk_widget_get_allocated_width(entry)) / scale()) as i32;
    gtk_widget_set_size_request(body, wide.max(260), -1);
    let mut lines = vec![];
    for (i, row) in rows.iter().enumerate() {
        let line = gtk_box_new(0, 0);
        let button = gtk_button_new();
        gtk_widget_set_name(button, c"item".as_ptr());
        gtk_widget_set_can_focus(button, 0);
        let inside = gtk_box_new(0, 10);
        let icon = match row.kind {
            Kind::Search => "search",
            Kind::Bookmark => "star",
            Kind::Page => "clock",
            Kind::Address => "globe",
        };
        gtk_box_pack_start(inside, art::icon(icon), 0, 0, 0);
        let label = gtk_label_new(c(&row.label).as_ptr());
        gtk_label_set_xalign(label, 0.0);
        gtk_label_set_ellipsize(label, 3);
        gtk_box_pack_start(inside, label, 0, 0, 0);
        if !row.detail.is_empty() && row.detail != row.label {
            let detail = gtk_label_new(c(&row.detail).as_ptr());
            gtk_widget_set_name(detail, c"keys".as_ptr());
            gtk_label_set_xalign(detail, 0.0);
            gtk_label_set_ellipsize(detail, 3);
            gtk_box_pack_start(inside, detail, 1, 1, 0);
        }
        gtk_container_add(button, inside);
        on(button, "clicked", picked as P, i);
        gtk_box_pack_start(line, button, 1, 1, 0);
        if row.saved {
            let cross = gtk_button_new();
            gtk_widget_set_name(cross, c"item".as_ptr());
            gtk_widget_set_can_focus(cross, 0);
            gtk_widget_set_tooltip_text(cross, c"Remove from history".as_ptr());
            gtk_container_add(cross, art::icon("close"));
            on(cross, "clicked", dropped as P, i);
            gtk_box_pack_end(line, cross, 0, 0, 0);
        }
        gtk_box_pack_start(body, line, 0, 0, 0);
        lines.push(button as usize);
    }
    LIST.with_borrow_mut(|l| (l.lines, l.at) = (lines, None));
    gtk_container_add(list, body);
    gtk_widget_show_all(body);
    extra::show_panel(list);
}
// The × of a row. The list stays open without it.
unsafe extern "C" fn dropped(_: P, i: P) {
    let row = LIST.with_borrow(|l| l.rows.get(i as usize).cloned());
    if let Some(row) = row {
        clear::forget_page(&row.url);
        // The button of this row goes away with the list.
        g_idle_add(again, NIL);
    }
}
unsafe extern "C" fn again(_: P) -> i32 {
    let (typed, online) = LIST.with_borrow(|l| (l.typed.clone(), l.online.clone()));
    if !typed.is_empty() {
        let online = if fits(&online.0, typed.trim()) { online.1 } else { vec![] };
        let rows = build(&typed, &online, false).0;
        LIST.with_borrow_mut(|l| (l.rows, l.completed) = (rows, false));
        show();
    }
    0
}
unsafe fn close_list() {
    LIST.with_borrow_mut(|l| {
        l.lines.clear();
        l.rows.clear();
        l.at = None;
    });
    if !POPOVER.get().is_null() {
        gtk_popover_popdown(POPOVER.get());
    }
}
// Closes the list and forgets words that still wait for an answer.
unsafe fn hide() {
    LIST.with_borrow_mut(|l| {
        l.entry = 0;
        l.since = None;
        l.completed = false;
        l.typed.clear();
    });
    close_list();
}
fn search(words: &str) -> Option<String> {
    url::Url::parse_with_params(SEARCH_PAGE, [("q", words)]).ok().map(Into::into)
}
unsafe fn open(i: usize) {
    let row = LIST.with_borrow(|l| l.rows.get(i).cloned());
    hide();
    if let Some(url) = row.map(|r| r.url) {
        vault::page::close();
        dispatch(Event::Input(url));
        if let Some(view) = extra::front_view() {
            gtk_widget_grab_focus(view);
        }
    }
}
unsafe extern "C" fn picked(_: P, i: P) {
    open(i as usize);
}
unsafe fn fill(entry: P, text: &str) {
    QUIET.set(true);
    gtk_entry_set_text(entry, c(text).as_ptr());
    gtk_editable_set_position(entry, -1);
    QUIET.set(false);
}
// The address of the page. It is not typed, so nothing is suggested for it.
pub unsafe fn put(entry: P, text: &str) {
    if LIST.with_borrow(|l| l.entry == entry as usize) {
        hide();
    }
    QUIET.set(true);
    gtk_entry_set_text(entry, c(text).as_ptr());
    QUIET.set(false);
}
// Up and Down walk the list, Enter opens the choice, Escape closes it.
unsafe extern "C" fn pressed(entry: P, event: P, _: P) -> i32 {
    let (count, at, typed, completed) = LIST.with_borrow(|l| (l.rows.len(), l.at, l.typed.clone(), l.completed));
    if count == 0 || LIST.with_borrow(|l| l.entry != entry as usize) {
        return 0;
    }
    let mut key = 0;
    gdk_event_get_keyval(event, &mut key);
    match key {
        // Up and Down
        0xff52 | 0xff54 => {
            let down = key == 0xff54;
            // The completed first row counts as chosen already.
            let at = at.or((completed && down).then_some(0));
            let next = match at {
                None if down => Some(0),
                None => Some(count - 1),
                Some(i) if down => (i + 1 < count).then_some(i + 1),
                Some(i) => i.checked_sub(1),
            };
            let (rows, text) = LIST.with_borrow_mut(|l| {
                (l.at, l.completed) = (next, false);
                (l.lines.clone(), next.and_then(|i| l.rows.get(i)).map_or(typed, |r| r.typed.clone()))
            });
            for (i, row) in rows.into_iter().enumerate() {
                let name = if next == Some(i) { c"chosen" } else { c"item" };
                gtk_widget_set_name(row as P, name.as_ptr());
            }
            fill(entry, &text);
            1
        }
        0xff0d | 0xff8d => match at.or(completed.then_some(0)) {
            Some(i) => {
                open(i);
                1
            }
            None => 0,
        },
        0xff1b => {
            hide();
            fill(entry, &typed);
            1
        }
        _ => 0,
    }
}
unsafe extern "C" fn activated(_: P, _: P) {
    hide();
}
unsafe extern "C" fn left(_: P, _: P, _: P) -> i32 {
    hide();
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_answers() {
        assert_eq!(parse(br#"["a",["ab","a c"],[],{"x":1}]"#), ["ab", "a c"]);
        assert!(parse(b"<html>").is_empty());
        assert!(fits("gi", "gith") && !fits("", "gith") && !fits("git", "gi"));
    }
}
