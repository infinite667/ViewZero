// Downloads go to the Downloads folder and never replace a file that is already there.
use super::*;
use std::{cell::RefCell, path::PathBuf};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_download_set_destination(d: P, uri: Str);
    fn webkit_download_get_estimated_progress(d: P) -> f64;
    fn webkit_download_get_received_data_length(d: P) -> u64;
    fn webkit_download_get_web_view(d: P) -> P;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_set_relative_to(p: P, w: P);
    fn gtk_popover_popdown(p: P);
    fn gtk_widget_get_visible(w: P) -> i32;
    fn gtk_label_set_ellipsize(l: P, how: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
    fn gtk_progress_bar_new() -> P;
    fn gtk_progress_bar_set_fraction(b: P, part: f64);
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
const LIST: &str = "downloads.txt";
fn parse(line: &str) -> Option<(u64, &str, &str)> {
    let mut parts = line.splitn(3, '\t');
    Some((parts.next()?.parse().ok()?, parts.next()?, parts.next()?))
}
fn kept(old: &str, at: u64, state: &str, file: &str) -> String {
    let new = format!("{at}\t{state}\t{file}");
    let mut lines: Vec<&str> = old.lines().collect();
    lines.push(&new);
    lines[lines.len().saturating_sub(KEPT)..].join("\n")
}
fn before(old: &str, from: u64) -> String {
    old.lines().filter(|l| parse(l).is_some_and(|p| p.0 < from)).collect::<Vec<_>>().join("\n")
}
// How many finished entries of the list are from this time on.
pub fn count(from: u64) -> usize {
    files::read(LIST).lines().filter(|l| parse(l).is_some_and(|p| p.0 >= from)).count()
}
// Takes them off the list. The files stay.
pub fn forget(from: u64) {
    ITEMS.with_borrow_mut(|all| all.retain(|i| i.state == State::Getting || i.at < from));
    if !private() {
        files::change(LIST, |old| before(old, from));
    }
}
thread_local! {
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(vec![]) };
    pub static BUTTON: Cell<P> = const { Cell::new(NIL) };
}
pub fn folder() -> PathBuf {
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
    let page = webkit_download_get_web_view(d);
    if !page.is_null() && !sites::may_download(page, extra::last_click(page)) {
        webkit_download_cancel(d);
        return 1;
    }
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
    if !page.is_null() {
        extra::close_empty(page);
    }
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
            files::change(LIST, |old| kept(old, i.at, state, &file.to_string_lossy()));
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
// ---- The panel under the download button
unsafe extern "C" fn open_folder(_: P, _: P) {
    hide();
    let _ = std::process::Command::new("xdg-open").arg(folder()).spawn();
}
unsafe extern "C" fn stop(_: P, d: P) {
    webkit_download_cancel(d);
    draw();
}
unsafe extern "C" fn stop_video(_: P, key: P) {
    crate::grab::cancel(key as u64);
    draw();
}
unsafe extern "C" fn hold_video(_: P, key: P) {
    crate::grab::press(key as u64);
    draw();
    watch();
}
fn base(file: &str) -> String {
    std::path::Path::new(file).file_name().map_or("download".into(), |n| n.to_string_lossy().into_owned())
}
// Whether a finished file is no longer where it was saved.
fn gone(file: &str) -> bool {
    matches!(std::path::Path::new(file).try_exists(), Ok(false))
}
pub const GONE: &str = "Deleted or moved";
// Opens the folder of a finished download with the file selected.
pub unsafe fn reveal(file: &str) {
    let path = std::path::Path::new(file);
    let Some(dir) = path.parent().filter(|p| p.is_dir()) else {
        return ask::tell("This folder is no longer there. It was moved or deleted.");
    };
    let uri = g_filename_to_uri(c(file).as_ptr(), std::ptr::null(), NIL);
    let list = format!("['{}']", string(uri).replace('\'', "%27"));
    g_free(uri.cast());
    let (dir, there) = (dir.to_owned(), path.exists());
    std::thread::spawn(move || {
        // Most file managers can select the file. The others only open the folder.
        let selected = there
            && std::process::Command::new("gdbus")
                .args(["call", "--session", "--timeout", "5", "--dest", "org.freedesktop.FileManager1", "--object-path", "/org/freedesktop/FileManager1", "--method", "org.freedesktop.FileManager1.ShowItems", &list, ""])
                .output()
                .is_ok_and(|o| o.status.success());
        if !selected {
            let _ = std::process::Command::new("xdg-open").arg(dir).status();
        }
    });
}
pub struct Entry {
    // The line of the saved list, or nothing while it is being downloaded.
    pub line: Option<String>,
    pub name: String,
    pub detail: String,
    pub path: String,
    pub gone: bool,
    download: P,
    // One from YouTube: its number and how far it is.
    pub video: Option<(u64, f64, &'static str)>,
}
fn megabytes(n: u64) -> String {
    match n {
        0..=999_999 => format!("{} KB", n / 1000),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}
// Newest first, with those that are still being downloaded on top.
pub unsafe fn list() -> Vec<Entry> {
    let mut list: Vec<Entry> = crate::grab::rows()
        .into_iter()
        .rev()
        .map(|r| Entry { line: None, detail: r.detail(), video: Some((r.key, r.percent() as f64 / 100., r.button())), name: r.name, path: String::new(), gone: false, download: NIL })
        .collect();
    list.extend(ITEMS.with_borrow(|items| {
        items
            .iter()
            .rev()
            // A private window has only what it holds. Others read the finished ones from the file.
            .filter(|i| private() || i.state == State::Getting)
            .map(|i| {
                let path = i.file.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let going = i.state == State::Getting;
                let detail = match i.state {
                    State::Getting => progress(i.download),
                    State::Done => folder_of(&path),
                    State::Failed => "Not finished".into(),
                };
                Entry { line: None, name: base(&path), gone: i.state == State::Done && gone(&path), path, detail, download: if going { i.download } else { NIL }, video: None }
            })
            .collect::<Vec<_>>()
    }));
    if !private() {
        for line in files::read(LIST).lines().rev() {
            let Some((_, state, path)) = parse(line) else { continue };
            let done = state == "Done";
            let detail = if done { folder_of(path) } else { state.into() };
            list.push(Entry { line: Some(line.into()), name: base(path), detail, path: path.into(), gone: done && gone(path), download: NIL, video: None });
        }
    }
    list
}
fn folder_of(path: &str) -> String {
    std::path::Path::new(path).parent().map_or(String::new(), |p| p.display().to_string())
}
unsafe fn progress(d: P) -> String {
    let got = webkit_download_get_received_data_length(d);
    let part = webkit_download_get_estimated_progress(d);
    if part > 0.0 {
        format!("{} of {}   ·   {:.0}%", megabytes(got), megabytes((got as f64 / part) as u64), part * 100.)
    } else {
        megabytes(got)
    }
}
// Takes one entry off the list. The file stays.
pub fn drop_line(line: &str) {
    files::change(LIST, |old| old.lines().filter(|l| *l != line).collect::<Vec<_>>().join("\n"));
}
pub fn busy() -> bool {
    crate::grab::busy() || ITEMS.with_borrow(|items| items.iter().any(|i| i.state == State::Getting))
}
thread_local! {
    static PANEL: Cell<P> = const { Cell::new(NIL) };
    static BODY: Cell<P> = const { Cell::new(NIL) };
    // The files behind the rows.
    static SHOWN: RefCell<Vec<Entry>> = const { RefCell::new(vec![]) };
    // The text and the bar of each download that is on its way.
    static LIVE: RefCell<Vec<(P, Option<(u64, &'static str, String)>, P, P)>> = const { RefCell::new(vec![]) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}
unsafe fn showing() -> bool {
    !PANEL.get().is_null() && gtk_widget_get_visible(PANEL.get()) != 0
}
unsafe fn hide() {
    if showing() {
        gtk_popover_popdown(PANEL.get());
    }
}
unsafe extern "C" fn picked(_: P, i: P) {
    let Some((path, lost)) = SHOWN.with_borrow(|s| s.get(i as usize).map(|e| (e.path.clone(), e.gone))) else { return };
    if lost {
        return toast(GONE);
    }
    hide();
    reveal(&path);
}
unsafe extern "C" fn everything(_: P, _: P) {
    hide();
    vault::page::go("Downloads");
}
// Keeps the numbers of the open panel up to date.
unsafe extern "C" fn tick(_: P) -> i32 {
    if !showing() {
        TICKING.set(false);
        return 0;
    }
    let live = LIVE.with_borrow(Clone::clone);
    let videos = crate::grab::rows();
    let now = videos.len() + ITEMS.with_borrow(|i| i.iter().filter(|i| i.state == State::Getting).count());
    let same = |v: &Option<(u64, &str, String)>| v.as_ref().is_none_or(|v| videos.iter().any(|r| r.key == v.0 && r.button() == v.1 && r.name == v.2));
    if now != live.len() || !live.iter().all(|l| same(&l.1)) {
        draw();
    } else {
        for (d, video, text, bar) in live {
            if let Some(r) = video.and_then(|v| videos.iter().find(|r| r.key == v.0)) {
                gtk_label_set_text(text, c(&r.detail()).as_ptr());
                gtk_progress_bar_set_fraction(bar, r.percent() as f64 / 100.);
                continue;
            }
            gtk_label_set_text(text, c(&progress(d)).as_ptr());
            gtk_progress_bar_set_fraction(bar, webkit_download_get_estimated_progress(d));
        }
    }
    if now == 0 {
        TICKING.set(false);
    }
    (now != 0) as i32
}
unsafe fn words(into: P, s: &str, name: &str) -> P {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_label_set_ellipsize(l, 2);
    gtk_label_set_max_width_chars(l, 38);
    gtk_box_pack_start(into, l, 0, 0, 0);
    l
}
unsafe fn draw() {
    if PANEL.get().is_null() {
        return;
    }
    if !BODY.get().is_null() {
        gtk_widget_destroy(BODY.get());
    }
    LIVE.take();
    let body = gtk_box_new(1, 6);
    BODY.set(body);
    gtk_widget_set_size_request(body, 340, -1);
    let head = gtk_box_new(0, 8);
    words(head, "Downloads", "heading");
    let folder = gtk_button_new_with_label(c"Open folder".as_ptr());
    on(folder, "clicked", open_folder as P, 0);
    gtk_box_pack_end(head, folder, 0, 0, 0);
    gtk_box_pack_start(body, head, 0, 0, 4);
    let mut shown = list();
    shown.truncate(7);
    if shown.is_empty() {
        words(body, "Nothing downloaded yet.", "keys");
    }
    for (i, e) in shown.iter().enumerate() {
        let text = gtk_box_new(1, 1);
        if e.download.is_null() && e.video.is_none() {
            words(text, &e.name, if e.gone { "keys" } else { "strong" });
            words(text, if e.gone { GONE } else { &e.detail }, if e.gone { "warn" } else { "keys" });
            let row = gtk_button_new();
            gtk_widget_set_name(row, c"item".as_ptr());
            gtk_widget_set_tooltip_text(row, c"Show the file in its folder".as_ptr());
            gtk_container_add(row, text);
            on(row, "clicked", picked as P, i);
            gtk_box_pack_start(body, row, 0, 0, 0);
        } else {
            let line = gtk_box_new(0, 8);
            gtk_widget_set_name(line, c"card".as_ptr());
            words(text, &e.name, "strong");
            let detail = words(text, &e.detail, "keys");
            let bar = gtk_progress_bar_new();
            gtk_progress_bar_set_fraction(bar, e.video.map_or_else(|| webkit_download_get_estimated_progress(e.download), |v| v.1));
            gtk_box_pack_start(text, bar, 0, 0, 4);
            gtk_box_pack_start(line, text, 1, 1, 0);
            let cancel = gtk_button_new_with_label(c"Cancel".as_ptr());
            gtk_widget_set_valign(cancel, 3);
            match e.video {
                Some((key, _, label)) => {
                    on(cancel, "clicked", stop_video as P, key as usize);
                    gtk_box_pack_end(line, cancel, 0, 0, 0);
                    let hold = gtk_button_new_with_label(c(label).as_ptr());
                    gtk_widget_set_valign(hold, 3);
                    on(hold, "clicked", hold_video as P, key as usize);
                    gtk_box_pack_end(line, hold, 0, 0, 0);
                }
                None => {
                    on(cancel, "clicked", stop as P, e.download as usize);
                    gtk_box_pack_end(line, cancel, 0, 0, 0);
                }
            }
            gtk_box_pack_start(body, line, 0, 0, 0);
            LIVE.with_borrow_mut(|l| l.push((e.download, e.video.map(|v| (v.0, v.2, e.name.clone())), detail, bar)));
        }
    }
    SHOWN.set(shown);
    let all = gtk_button_new_with_label(c"All downloads".as_ptr());
    on(all, "clicked", everything as P, 0);
    gtk_box_pack_start(body, all, 0, 0, 4);
    gtk_container_add(PANEL.get(), body);
    gtk_widget_show_all(body);
}
pub unsafe fn show() {
    show_at(BUTTON.get())
}
pub unsafe fn show_at(button: P) {
    if PANEL.get().is_null() {
        let p = gtk_popover_new(button);
        gtk_widget_set_name(p, c"panel".as_ptr());
        PANEL.set(p);
    }
    gtk_popover_set_relative_to(PANEL.get(), button);
    draw();
    extra::show_panel(PANEL.get());
    watch();
}
unsafe fn watch() {
    if (busy() || !crate::grab::rows().is_empty()) && !TICKING.replace(true) {
        g_timeout_add(300, tick, NIL);
    }
}
// A file that did not come through the web engine.
pub fn keep(file: PathBuf) {
    if !private() {
        files::change(LIST, |old| kept(old, seconds(), "Done", &file.to_string_lossy()));
    }
    ITEMS.with_borrow_mut(|i| i.push(Item { download: NIL, file: Some(file), state: State::Done, at: seconds() }));
}
pub unsafe fn open_saved() {
    open_folder(NIL, NIL);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finished_downloads_are_kept() {
        let mut text = String::new();
        for at in 0..KEPT as u64 + 2 {
            text = kept(&text, at, "Done", "/x/a b.zip");
        }
        assert_eq!(text.lines().count(), KEPT);
        assert_eq!(parse(text.lines().next().unwrap()), Some((2, "Done", "/x/a b.zip")));
        assert_eq!(before(&text, 10).lines().count(), 8);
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
