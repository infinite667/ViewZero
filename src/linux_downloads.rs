// Downloads go to the Downloads folder and never replace a file that is already there.
use super::*;
use std::{cell::RefCell, path::PathBuf};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_download_set_destination(d: P, uri: Str);
    fn webkit_download_get_estimated_progress(d: P) -> f64;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_popup_at_widget(m: P, w: P, widget_side: i32, menu_side: i32, event: P);
    fn gtk_widget_set_sensitive(w: P, on: i32);
    fn gtk_menu_item_set_label(i: P, s: Str);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(p: P) -> P;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_special_dir(kind: i32) -> Str;
    fn g_get_home_dir() -> Str;
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_filename_to_uri(path: Str, host: Str, error: P) -> *mut c_char;
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Getting,
    Done,
    Failed,
}
struct Item {
    download: P,
    file: Option<PathBuf>,
    state: State,
    // When it began, in seconds.
    at: u64,
}
fn seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
// Finished downloads stay listed after a restart. One per line, oldest first: time, state, file.
const KEPT: usize = 200;
fn record() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/downloads.txt")
}
fn parse(line: &str) -> Option<(u64, &str, &str)> {
    let mut parts = line.splitn(3, '\t');
    Some((parts.next()?.parse().ok()?, parts.next()?, parts.next()?))
}
fn write(path: &std::path::Path, lines: &[&str]) {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(path);
    if let Ok(mut file) = file {
        let _ = std::io::Write::write_all(&mut file, text.as_bytes());
    }
}
fn keep(path: &std::path::Path, at: u64, state: &str, file: &str) {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let new = format!("{at}\t{state}\t{file}");
    let mut lines: Vec<&str> = old.lines().collect();
    lines.push(&new);
    write(path, &lines[lines.len().saturating_sub(KEPT)..]);
}
fn drop_from(path: &std::path::Path, from: u64) {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = old.lines().filter(|l| parse(l).is_some_and(|p| p.0 < from)).collect();
    write(path, &lines);
}
// How many finished entries of the list are from this time on.
pub fn count(from: u64) -> usize {
    std::fs::read_to_string(record()).unwrap_or_default().lines().filter(|l| parse(l).is_some_and(|p| p.0 >= from)).count()
}
// Takes them off the list. The files stay.
pub fn forget(from: u64) {
    ITEMS.with_borrow_mut(|all| all.retain(|i| i.state == State::Getting || i.at < from));
    if record().exists() {
        drop_from(&record(), from);
    }
}
thread_local! {
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(vec![]) };
    pub static BUTTON: Cell<P> = const { Cell::new(NIL) };
    // Rows of the open list that are still counting.
    static LIVE: RefCell<Vec<(P, P, String)>> = const { RefCell::new(vec![]) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}
fn folder() -> PathBuf {
    unsafe {
        let set = string(g_get_user_special_dir(2));
        if set.is_empty() {
            PathBuf::from(string(g_get_home_dir())).join("Downloads")
        } else {
            set.into()
        }
    }
}
// A website chooses the name, so it must stay a plain visible file inside the folder.
fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(60)
        .collect();
    let name = name.trim_start_matches(['.', ' ']);
    if name.is_empty() { "download".into() } else { name.into() }
}
fn free_path(folder: &std::path::Path, name: &str, taken: &dyn Fn(&std::path::Path) -> bool) -> PathBuf {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut path = folder.join(name);
    let mut n = 1;
    while path.symlink_metadata().is_ok() || taken(&path) {
        path = folder.join(format!("{stem} ({n}){ending}"));
        n += 1;
    }
    path
}
pub unsafe extern "C" fn started(_: P, d: P, _: P) {
    // Kept for the list, so the pointer must stay valid.
    g_object_ref(d);
    ITEMS.with_borrow_mut(|i| i.push(Item { download: d, file: None, state: State::Getting, at: seconds() }));
    on(d, "decide-destination", destination as P, 0);
    on(d, "failed", failed as P, 0);
    on(d, "finished", finished as P, 0);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_file_chooser_native_new(title: Str, parent: P, action: i32, ok: Str, cancel: Str) -> P;
    fn gtk_native_dialog_run(d: P) -> i32;
    fn gtk_file_chooser_set_current_folder(d: P, folder: Str) -> i32;
    fn gtk_file_chooser_set_current_name(d: P, name: Str);
    fn gtk_file_chooser_set_do_overwrite_confirmation(d: P, on: i32);
    fn gtk_file_chooser_get_filename(d: P) -> *mut std::ffi::c_char;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_download_set_allow_overwrite(d: P, on: i32);
}
unsafe extern "C" fn destination(d: P, suggested: Str, _: P) -> i32 {
    let dir = folder();
    let _ = std::fs::create_dir_all(&dir);
    let path = ITEMS.with_borrow(|items| {
        free_path(&dir, &safe_name(&string(suggested)), &|p| {
            items.iter().any(|i| i.state == State::Getting && i.file.as_deref() == Some(p))
        })
    });
    let mut path = path;
    if super::vault::page::pref("confirm", false) {
        let ask = gtk_file_chooser_native_new(c"Save file".as_ptr(), NIL, 1, c"Save".as_ptr(), c"Cancel".as_ptr());
        gtk_file_chooser_set_current_folder(ask, c(&dir.to_string_lossy()).as_ptr());
        gtk_file_chooser_set_current_name(ask, c(&path.file_name().unwrap_or_default().to_string_lossy()).as_ptr());
        gtk_file_chooser_set_do_overwrite_confirmation(ask, 1);
        // -3 is "accept".
        let answer = gtk_native_dialog_run(ask);
        let chosen = if answer == -3 { gtk_file_chooser_get_filename(ask) } else { std::ptr::null_mut() };
        if !chosen.is_null() {
            path = PathBuf::from(string(chosen));
            g_free(chosen.cast());
        }
        g_object_unref(ask);
        if answer != -3 {
            webkit_download_cancel(d);
            return 1;
        }
        // The person agreed to replace it.
        webkit_download_set_allow_overwrite(d, 1);
    }
    let uri = g_filename_to_uri(c(&path.to_string_lossy()).as_ptr(), std::ptr::null(), NIL);
    webkit_download_set_destination(d, uri);
    g_free(uri.cast());
    ITEMS.with_borrow_mut(|items| {
        if let Some(i) = items.iter_mut().find(|i| i.download == d) {
            i.file = Some(path);
        }
    });
    show();
    1
}
// Gives back the file if this answer is the one that counts.
fn end(d: P, state: State) -> Option<PathBuf> {
    ITEMS.with_borrow_mut(|items| {
        // "finished" also follows "failed", so only the first answer counts.
        let i = items.iter_mut().find(|i| i.download == d && i.state == State::Getting)?;
        i.state = state;
        // Private windows leave no list behind.
        if let (Some(file), false) = (&i.file, private()) {
            let state = if state == State::Done { "Done" } else { "Not finished" };
            keep(&record(), i.at, state, &file.to_string_lossy());
        }
        i.file.clone()
    })
}
unsafe extern "C" fn failed(d: P, _: P, _: P) {
    end(d, State::Failed);
}
unsafe extern "C" fn finished(d: P, _: P) {
    let done = end(d, State::Done);
    if let Some(file) = done.filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("torrent"))) {
        torrent::offer(&file.to_string_lossy());
    }
}
unsafe extern "C" fn open_folder(_: P, _: P) {
    let _ = std::process::Command::new("xdg-open").arg(folder()).spawn();
}
unsafe extern "C" fn stop(_: P, d: P) {
    webkit_download_cancel(d);
}
unsafe fn row(menu: P, text: &str) -> P {
    let item = gtk_menu_item_new_with_label(c(text).as_ptr());
    gtk_menu_shell_append(menu, item);
    item
}
unsafe fn line(name: &str, state: State, download: P) -> String {
    let state = match state {
        State::Getting => format!("{:.0}%  (click to cancel)", webkit_download_get_estimated_progress(download) * 100.),
        State::Done => "Done".into(),
        State::Failed => "Not finished".into(),
    };
    format!("{name}   •   {state}")
}
// Keeps the percentages of the open list up to date.
unsafe extern "C" fn tick(_: P) -> i32 {
    let rows = LIVE.with_borrow(Clone::clone);
    let mut running = false;
    for (item, download, name) in rows {
        let state = ITEMS.with_borrow(|i| i.iter().find(|i| i.download == download).map(|i| i.state));
        if let Some(state) = state {
            gtk_menu_item_set_label(item, c(&line(&name, state, download)).as_ptr());
            running |= state == State::Getting;
        }
    }
    TICKING.set(running);
    running as i32
}
// The list under the download button.
pub fn busy() -> bool {
    ITEMS.with_borrow(|items| items.iter().any(|i| i.state == State::Getting))
}
pub unsafe fn show() {
    show_at(BUTTON.get())
}
pub unsafe fn show_at(button: P) {
    let menu = gtk_menu_new();
    // The rows of an earlier list are kept alive until here, so a late tick is safe.
    for (item, _, _) in LIVE.take() {
        g_object_unref(item);
    }
    ITEMS.with_borrow(|items| {
        if items.is_empty() {
            gtk_widget_set_sensitive(row(menu, "No downloads yet"), 0);
        }
        for i in items.iter().rev().take(8) {
            let name = i.file.as_ref().and_then(|f| f.file_name()).map_or("download".into(), |n| n.to_string_lossy());
            let item = row(menu, &line(&name, i.state, i.download));
            if i.state == State::Getting {
                g_object_ref(item);
                LIVE.with_borrow_mut(|l| l.push((item, i.download, name.to_string())));
            }
            match i.state {
                State::Getting => on(item, "activate", stop as P, i.download as usize),
                _ => on(item, "activate", open_folder as P, 0),
            }
        }
    });
    on(row(menu, "Open Downloads folder"), "activate", open_folder as P, 0);
    gtk_widget_show_all(menu);
    gtk_menu_popup_at_widget(menu, button, 8, 2, NIL);
    if !TICKING.get() && LIVE.with_borrow(|l| !l.is_empty()) {
        TICKING.set(true);
        g_timeout_add(300, tick, NIL);
    }
}
// For the Downloads page: names and states, newest first.
pub unsafe fn list() -> Vec<(String, String)> {
    let name = |f: Option<&std::path::Path>| f.and_then(|f| f.file_name()).map_or("download".into(), |n| n.to_string_lossy().into_owned());
    let mut list: Vec<(String, String)> = ITEMS.with_borrow(|items| {
        items
            .iter()
            .rev()
            // A private window has only what it holds. Others read the finished ones from the file.
            .filter(|i| private() || i.state == State::Getting)
            .map(|i| {
                let state = match i.state {
                    State::Getting => "Downloading",
                    State::Done => "Done",
                    State::Failed => "Not finished",
                };
                (name(i.file.as_deref()), state.into())
            })
            .collect()
    });
    if !private() {
        let kept = std::fs::read_to_string(record()).unwrap_or_default();
        list.extend(kept.lines().rev().filter_map(parse).map(|p| (name(Some(std::path::Path::new(p.2))), p.1.into())));
    }
    list
}
pub unsafe fn open_saved() {
    open_folder(NIL, NIL);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finished_downloads_are_kept() {
        let path = std::env::temp_dir().join(format!("vz-kept-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        for at in 0..KEPT as u64 + 2 {
            keep(&path, at, "Done", "/x/a b.zip");
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), KEPT);
        assert_eq!(parse(text.lines().next().unwrap()), Some((2, "Done", "/x/a b.zip")));
        drop_from(&path, 10);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 8);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn names_are_safe_and_never_overwrite() {
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name(""), "download");
        assert_eq!(safe_name("a\u{202e}b.txt"), "ab.txt");
        let dir = std::env::temp_dir().join(format!("vz-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.zip"), "x").unwrap();
        assert_eq!(free_path(&dir, "a.zip", &|_| false), dir.join("a (1).zip"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
