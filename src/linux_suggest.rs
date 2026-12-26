// Searches that the engine suggests, listed below the field as the person types. Windows does
// the same in suggest.rs. Addresses and private windows send nothing.
use super::*;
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
    fn gtk_popover_popup(p: P);
    fn gtk_popover_popdown(p: P);
    fn gtk_widget_is_focus(w: P) -> i32;
    fn gtk_widget_set_can_focus(w: P, on: i32);
    fn gtk_editable_set_position(e: P, position: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
// The same base that browser.rs uses. View::navigate turns it into the chosen engine.
const SEARCH_PAGE: &str = "https://www.google.com/search";
#[derive(Default)]
struct List {
    entry: usize,
    typed: String,
    // When the words still have to be sent.
    since: Option<Instant>,
    busy: bool,
    ticking: bool,
    words: Vec<String>,
    rows: Vec<usize>,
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
    let typed = string(gtk_entry_get_text(entry)).trim().to_owned();
    if !typed.is_empty() && vault::page::pref("warm", true) {
        warm();
    }
    if !wanted(&typed) {
        return hide();
    }
    let start = LIST.with_borrow_mut(|l| {
        (l.entry, l.typed, l.since, l.at) = (entry as usize, typed, Some(Instant::now()), None);
        !std::mem::replace(&mut l.ticking, true)
    });
    if start {
        g_timeout_add(60, tick, NIL);
    }
}
fn engine() -> &'static str {
    if vault::page::pref("brave", false) {
        "https://search.brave.com/api/suggest?"
    } else if vault::page::pref("duck", false) {
        "https://duckduckgo.com/ac/?type=list&"
    } else {
        "https://www.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&"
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
    if let Some((asked, words)) = arrived {
        let fresh = LIST.with_borrow_mut(|l| {
            l.busy = false;
            // An answer to older words is dropped.
            asked == l.typed && l.entry != 0 && l.since.is_none()
        });
        if fresh {
            show(words);
        }
    }
    let send = LIST.with_borrow_mut(|l| {
        if l.busy || !l.since.is_some_and(|t| t.elapsed() >= Duration::from_millis(130)) {
            return None;
        }
        (l.since, l.busy) = (None, true);
        Some(l.typed.clone())
    });
    if let Some(typed) = send {
        // The settings are read on the thread of the window, and only the request leaves it.
        let route = engine();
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
unsafe fn show(words: Vec<String>) {
    let (entry, typed) = LIST.with_borrow(|l| (l.entry as P, l.typed.clone()));
    let words: Vec<String> = words.into_iter().filter(|w| !w.eq_ignore_ascii_case(&typed)).collect();
    if words.is_empty() || gtk_widget_is_focus(entry) == 0 {
        return close_list();
    }
    let list = popover(entry);
    gtk_container_foreach(list, remove, NIL);
    let body = gtk_box_new(1, 0);
    let wide = (f64::from(gtk_widget_get_allocated_width(entry)) / scale()) as i32;
    gtk_widget_set_size_request(body, wide.max(260), -1);
    let mut rows = vec![];
    for (i, word) in words.iter().enumerate() {
        let row = gtk_button_new();
        gtk_widget_set_name(row, c"item".as_ptr());
        gtk_widget_set_can_focus(row, 0);
        let label = gtk_label_new(c(word).as_ptr());
        gtk_label_set_xalign(label, 0.0);
        gtk_container_add(row, label);
        on(row, "clicked", picked as P, i);
        gtk_box_pack_start(body, row, 0, 0, 0);
        rows.push(row as usize);
    }
    LIST.with_borrow_mut(|l| (l.words, l.rows, l.at) = (words, rows, None));
    gtk_container_add(list, body);
    gtk_widget_show_all(body);
    gtk_popover_popup(list);
}
unsafe fn close_list() {
    LIST.with_borrow_mut(|l| {
        l.words.clear();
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
        l.typed.clear();
    });
    close_list();
}
fn search(words: &str) -> Option<String> {
    url::Url::parse_with_params(SEARCH_PAGE, [("q", words)]).ok().map(Into::into)
}
unsafe fn open(i: usize) {
    let word = LIST.with_borrow(|l| l.words.get(i).cloned());
    hide();
    if let Some(url) = word.and_then(|w| search(&w)) {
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
// Up and Down walk the list, Enter opens the choice, Escape closes it.
unsafe extern "C" fn pressed(entry: P, event: P, _: P) -> i32 {
    let (count, at, typed) = LIST.with_borrow(|l| (l.rows.len(), l.at, l.typed.clone()));
    if count == 0 || LIST.with_borrow(|l| l.entry != entry as usize) {
        return 0;
    }
    let mut key = 0;
    gdk_event_get_keyval(event, &mut key);
    match key {
        // Up and Down
        0xff52 | 0xff54 => {
            let down = key == 0xff54;
            let next = match at {
                None if down => Some(0),
                None => Some(count - 1),
                Some(i) if down => (i + 1 < count).then_some(i + 1),
                Some(i) => i.checked_sub(1),
            };
            let (rows, text) = LIST.with_borrow_mut(|l| {
                l.at = next;
                (l.rows.clone(), next.and_then(|i| l.words.get(i).cloned()).unwrap_or(typed))
            });
            for (i, row) in rows.into_iter().enumerate() {
                let name = if next == Some(i) { c"chosen" } else { c"item" };
                gtk_widget_set_name(row as P, name.as_ptr());
            }
            fill(entry, &text);
            1
        }
        0xff0d | 0xff8d => match at {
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
    }
}
