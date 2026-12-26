// Torrents, as in torrent.rs on Windows. ViewZero asks first, then a small separate program does
// the download. It only runs while a torrent is active.
use super::*;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Stdio},
    sync::Mutex,
};

#[link(name = "gio-2.0")]
extern "C" {
    fn g_app_info_get_default_for_uri_scheme(scheme: Str) -> P;
    fn g_app_info_get_display_name(app: P) -> Str;
    fn g_app_info_launch_default_for_uri(uri: Str, context: P, error: P) -> i32;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(p: P) -> P;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_get_user_data_dir() -> Str;
    fn g_get_user_special_dir(kind: i32) -> Str;
    fn g_get_home_dir() -> Str;
}

const HELPER: &str = "viewzero-torrent";
const LONGEST: usize = 8000;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum State {
    // Waits for the person, for example after ViewZero was closed.
    #[default]
    Stopped,
    Search,
    Active,
    Paused,
    Failed,
}
#[derive(Clone, Default)]
pub struct Row {
    pub key: u64,
    pub name: String,
    pub state: State,
    source: String,
    folder: String,
    record: String,
    done: u64,
    total: u64,
    rate: u64,
    peers: u64,
    error: String,
}
struct Engine {
    id: u32,
    orders: ChildStdin,
}
thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(vec![]) };
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    // Names of the torrents that finished while this window was open, in a private window.
    static FINISHED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static LOADED: Cell<bool> = const { Cell::new(false) };
    static POLLING: Cell<bool> = const { Cell::new(false) };
    // One question at a time, so a page cannot pile them up.
    static ASKING: Cell<bool> = const { Cell::new(false) };
    // The text under each row of the Torrents page, and what the page was drawn with.
    static LABELS: RefCell<Vec<(u64, P)>> = const { RefCell::new(vec![]) };
    static DRAWN: RefCell<Vec<(u64, State)>> = const { RefCell::new(vec![]) };
}
// Lines from the engine, and the number of the engine that sent them.
static NEWS: Mutex<Vec<(u32, String)>> = Mutex::new(vec![]);

pub fn magnet(url: &str) -> bool {
    url.len() <= LONGEST
        && url.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("magnet:?"))
        && url.to_ascii_lowercase().contains("xt=urn:bt")
        && !url.chars().any(char::is_control)
}
// Other apps receive the link on a command line, so nothing in it may end the argument.
fn tidy(url: &str) -> String {
    let rest = url[8..].replace('"', "%22").replace(' ', "%20").replace('\\', "%5C");
    format!("magnet:?{rest}")
}
fn title(source: &str) -> String {
    let name = if magnet(source) {
        url::Url::parse(source)
            .ok()
            .and_then(|u| u.query_pairs().find(|(k, _)| k == "dn").map(|(_, v)| v.into_owned()))
    } else {
        Path::new(source).file_stem().map(|n| n.to_string_lossy().into_owned())
    };
    let name: String = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
    if name.trim().is_empty() {
        "Torrent".into()
    } else {
        name
    }
}
fn short(name: &str) -> String {
    if name.chars().count() > 60 {
        name.chars().take(59).chain(Some('…')).collect()
    } else {
        name.into()
    }
}
// Called for a link the person clicked and for a torrent file that finished downloading.
pub unsafe fn offer(source: &str) {
    let source = if magnet(source) { tidy(source) } else { source.to_string() };
    if !ASKING.replace(true) {
        // Asked a moment later, after the engine is done with the link.
        g_idle_add(question, Box::into_raw(Box::new(source)).cast());
    }
}
unsafe extern "C" fn question(data: P) -> i32 {
    let source = *Box::from_raw(data as *mut String);
    let text = format!("Download this torrent?\n\n{}\n\nOther people who share it can see your internet address. ViewZero does not upload.", short(&title(&source)));
    if ask::ask(&text, "Download", "Cancel", Kind::Careful) {
        accept(source);
    } else if magnet(&source) {
        hand_on(&source);
    }
    ASKING.set(false);
    0
}
// The person said no. Another app for magnet links may still be wanted.
unsafe fn hand_on(source: &str) {
    let app = g_app_info_get_default_for_uri_scheme(c"magnet".as_ptr());
    if app.is_null() {
        return;
    }
    let name: String = string(g_app_info_get_display_name(app)).chars().filter(|c| !c.is_control()).take(60).collect();
    g_object_unref(app);
    let text = format!("Open it in {name} instead?");
    if ask::ask(&text, "Open", "Cancel", Kind::Careful) {
        g_app_info_launch_default_for_uri(c(source).as_ptr(), NIL, NIL);
    }
}
unsafe fn accept(source: String) {
    load();
    if ROWS.with_borrow(|r| r.iter().any(|r| r.source == source)) {
        vault::page::go("Torrents");
        return;
    }
    let key = NEXT.replace(NEXT.get() + 1);
    ROWS.with_borrow_mut(|r| r.push(Row { key, name: title(&source), source, ..Default::default() }));
    begin(key);
    vault::page::go("Torrents");
}
unsafe fn data(name: &str) -> PathBuf {
    PathBuf::from(string(g_get_user_data_dir())).join("viewzero").join(name)
}
// All torrents go here, each in a folder of its own.
pub unsafe fn folder() -> Option<PathBuf> {
    let set = string(g_get_user_special_dir(2));
    let downloads = if set.is_empty() { PathBuf::from(string(g_get_home_dir())).join("Downloads") } else { set.into() };
    let folder = downloads.join("ViewZero torrents");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}
pub unsafe fn open_folder() {
    if let Some(folder) = folder() {
        let _ = Command::new("xdg-open").arg(folder).spawn();
    }
}
unsafe fn start() -> Option<Engine> {
    let folder = folder()?;
    let program = std::env::current_exe().ok()?.with_file_name(HELPER);
    let mut command = Command::new(program);
    command.arg(&folder).current_dir(&folder);
    if !private() {
        command.arg(data("torrents"));
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let orders = child.stdin.take()?;
    let news = BufReader::new(child.stdout.take()?);
    let id = child.id();
    std::thread::spawn(move || {
        for line in news.lines().map_while(|l| l.ok()) {
            NEWS.lock().unwrap().push((id, line));
        }
        NEWS.lock().unwrap().push((id, String::new()));
        let _ = child.wait();
    });
    if !POLLING.replace(true) {
        g_timeout_add_seconds(1, poll, NIL);
    }
    Some(Engine { id, orders })
}
fn send(order: Value) -> bool {
    ENGINE.with_borrow_mut(|e| {
        e.as_mut().is_some_and(|e| writeln!(e.orders, "{order}").and_then(|_| e.orders.flush()).is_ok())
    })
}
fn change(key: u64, f: impl FnOnce(&mut Row)) {
    ROWS.with_borrow_mut(|r| {
        if let Some(r) = r.iter_mut().find(|r| r.key == key) {
            f(r)
        }
    });
}
fn find(key: u64) -> Option<Row> {
    ROWS.with_borrow(|r| r.iter().find(|r| r.key == key).cloned())
}
unsafe fn begin(key: u64) {
    if ENGINE.with_borrow(|e| e.is_none()) {
        ENGINE.set(start());
    }
    let Some(row) = find(key) else { return };
    let sent = send(json!({"do": "add", "key": key, "source": row.source, "folder": row.folder}));
    change(key, |r| {
        r.state = if sent { State::Search } else { State::Failed };
        r.error = if sent { String::new() } else { "The torrent downloader could not start.".into() };
        (r.rate, r.peers) = (0, 0);
    });
    keep(key);
}
// Adds or removes one line of a list file. Private windows write nothing.
unsafe fn rewrite(name: &str, drop: &str, add: &str) {
    if private() {
        return;
    }
    let path = data(name);
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().filter(|l| *l != drop && *l != add).collect();
    if !add.is_empty() {
        lines.push(add);
    }
    let from = lines.len().saturating_sub(50);
    let _ = std::fs::write(path, lines[from..].join("\n"));
}
// Remembers an unfinished torrent, so a later start of ViewZero can go on with it.
unsafe fn keep(key: u64) {
    let Some(row) = find(key) else { return };
    let record = json!({"source": row.source, "folder": row.folder, "name": row.name}).to_string();
    if record != row.record {
        rewrite("torrents.txt", &row.record, &record);
        change(key, |r| r.record = record);
    }
}
unsafe fn load() {
    if LOADED.replace(true) || private() {
        return;
    }
    for line in std::fs::read_to_string(data("torrents.txt")).unwrap_or_default().lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        ROWS.with_borrow_mut(|r| {
            r.push(Row {
                key: NEXT.replace(NEXT.get() + 1),
                name: text("name"),
                source: text("source"),
                folder: text("folder"),
                record: line.to_string(),
                ..Default::default()
            })
        });
    }
}
pub fn busy() -> bool {
    ROWS.with_borrow(|r| r.iter().any(|r| matches!(r.state, State::Search | State::Active)))
}
pub unsafe fn rows() -> Vec<Row> {
    load();
    ROWS.with_borrow(|r| r.clone())
}
// Newest first.
pub unsafe fn finished() -> Vec<String> {
    let mut list: Vec<String> = if private() {
        FINISHED.with_borrow(Clone::clone)
    } else {
        std::fs::read_to_string(data("torrents_done.txt")).unwrap_or_default().lines().map(String::from).collect()
    };
    list.reverse();
    list
}
// Empties the list. The files stay.
pub unsafe fn clear_finished() {
    FINISHED.with_borrow_mut(Vec::clear);
    let _ = std::fs::remove_file(data("torrents_done.txt"));
}
// The first button of a row: pause, go on, or try again.
pub unsafe fn press(key: u64) {
    let Some(row) = find(key) else { return };
    match row.state {
        State::Active => {
            send(json!({"do": "pause", "key": key}));
            change(key, |r| r.state = State::Paused);
        }
        State::Paused if ENGINE.with_borrow(|e| e.is_some()) => {
            send(json!({"do": "resume", "key": key}));
            change(key, |r| r.state = State::Active);
        }
        State::Failed => {
            send(json!({"do": "remove", "key": key, "files": false, "keep": true}));
            begin(key);
        }
        State::Search => {}
        _ => begin(key),
    }
}
pub unsafe fn cancel(key: u64) {
    let Some(row) = find(key) else { return };
    // Unfinished files are useless. A failed torrent may have stopped because of files that
    // were there before, so those stay.
    let files = matches!(row.state, State::Active | State::Paused);
    if row.state == State::Stopped {
        // Started before ViewZero was closed, so the engine has to look up its files again.
        if !row.folder.is_empty() {
            if ENGINE.with_borrow(|e| e.is_none()) {
                ENGINE.set(start());
            }
            send(json!({"do": "discard", "key": key, "source": row.source, "folder": row.folder}));
        }
    } else {
        send(json!({"do": "remove", "key": key, "files": files}));
    }
    forget(&row);
}
unsafe fn forget(row: &Row) {
    rewrite("torrents.txt", &row.record, "");
    ROWS.with_borrow_mut(|r| r.retain(|r| r.key != row.key));
    // The engine ends by itself once its pipe closes.
    if ROWS.with_borrow(|r| r.iter().all(|r| matches!(r.state, State::Stopped | State::Failed))) {
        ENGINE.take();
    }
}
// Takes in what the engine reported.
unsafe fn news() {
    let lines = std::mem::take(&mut *NEWS.lock().unwrap());
    let mut done = vec![];
    for (id, line) in lines {
        if ENGINE.with_borrow(|e| e.as_ref().map(|e| e.id)) != Some(id) {
            continue;
        }
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if line.is_empty() || v["fatal"].is_string() {
            ENGINE.take();
            ROWS.with_borrow_mut(|r| {
                for r in r.iter_mut().filter(|r| r.state != State::Stopped) {
                    r.state = State::Failed;
                    r.error = "The torrent downloader stopped.".into();
                }
            });
            continue;
        }
        for t in v["torrents"].as_array().into_iter().flatten() {
            let key = t["key"].as_u64().unwrap_or(0);
            let text = |k: &str| t[k].as_str().unwrap_or_default().to_string();
            let number = |k: &str| t[k].as_u64().unwrap_or(0);
            change(key, |r| {
                for (field, name) in [(&mut r.name, "name"), (&mut r.source, "saved"), (&mut r.folder, "folder")] {
                    if t[name].is_string() {
                        *field = text(name);
                    }
                }
                (r.done, r.total) = (number("done"), number("total"));
                (r.rate, r.peers) = (number("rate"), number("peers"));
                match (t["state"].as_str(), r.state) {
                    (Some("error"), _) => {
                        r.state = State::Failed;
                        r.error = text("error");
                    }
                    (Some("active"), State::Search) => r.state = State::Active,
                    _ => {}
                }
            });
            keep(key);
            if t["state"] == "finished" {
                done.extend(find(key));
            }
        }
    }
    for row in done {
        send(json!({"do": "remove", "key": row.key, "files": false}));
        let name: String = row.name.chars().filter(|c| !c.is_control()).collect();
        if private() {
            FINISHED.with_borrow_mut(|f| f.push(name.clone()));
        } else {
            rewrite("torrents_done.txt", "", &name);
        }
        forget(&row);
        toast(&format!("Downloaded {}", short(&name)));
    }
}
// What the Torrents page shows, to tell whether it must be drawn again.
fn shape() -> Vec<(u64, State)> {
    ROWS.with_borrow(|r| r.iter().map(|r| (r.key, r.state)).collect())
}
// The page is about to list the rows.
pub unsafe fn drawing() {
    for (_, label) in LABELS.take() {
        g_object_unref(label);
    }
    DRAWN.set(shape());
}
// Keeps a row's label, so its progress can change while the page is open.
pub unsafe fn watch(key: u64, label: P) {
    if !label.is_null() {
        g_object_ref(label);
        LABELS.with_borrow_mut(|l| l.push((key, label)));
    }
}
unsafe extern "C" fn poll(_: P) -> i32 {
    let before = finished().len();
    news();
    if vault::page::showing("Torrents") {
        if shape() != DRAWN.with_borrow(Clone::clone) || finished().len() != before {
            vault::page::go("Torrents");
        } else {
            for (key, label) in LABELS.with_borrow(Clone::clone) {
                if let Some(row) = find(key) {
                    gtk_label_set_text(label, c(&row.detail()).as_ptr());
                }
            }
        }
    }
    1
}
impl Row {
    pub fn percent(&self) -> u64 {
        (self.done.saturating_mul(100) / self.total.max(1)).min(100)
    }
    pub fn button(&self) -> &'static str {
        match self.state {
            State::Active | State::Search => "Pause",
            State::Failed => "Try again",
            _ => "Resume",
        }
    }
    pub fn detail(&self) -> String {
        let mb = |n: u64| n as f64 / 1e6;
        let size = format!("{}%  ·  {:.0} of {:.0} MB", self.percent(), mb(self.done), mb(self.total));
        match self.state {
            State::Stopped => "Torrent  ·  Not finished".into(),
            State::Search => "Torrent  ·  Looking for people who share it…".into(),
            State::Failed => format!("Torrent  ·  {}", self.error),
            State::Paused => format!("Paused  ·  {size}"),
            State::Active => {
                let left = match (self.total - self.done.min(self.total)).checked_div(self.rate) {
                    Some(s) if s >= 5400 => format!("  ·  {} h left", (s + 1800) / 3600),
                    Some(s) if s >= 90 => format!("  ·  {} min left", (s + 30) / 60),
                    Some(s) if s > 0 => format!("  ·  {s} s left"),
                    _ => String::new(),
                };
                format!("{size}  ·  {:.2} MB/s  ·  {} peers{left}", mb(self.rate), self.peers)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const LINK: &str = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel+film";
    #[test]
    fn reads_magnet_links() {
        assert!(magnet(LINK));
        assert_eq!(title(LINK), "Sintel film");
        assert_eq!(title("/home/x/Downloads/debian.iso.torrent"), "debian.iso");
        for bad in ["https://a.b/?xt=urn:btih:1", "magnet:", "magnet:?dn=x", "magnet:?xt=urn:btih:1\n"] {
            assert!(!magnet(bad), "{bad:?}");
        }
        assert!(!tidy("magnet:?xt=urn:btih:1&dn=a\" b\\").contains(['"', ' ', '\\']));
    }
    #[test]
    fn describes_progress() {
        let r = Row { state: State::Active, done: 50_000_000, total: 200_000_000, rate: 1_000_000, peers: 4, ..Default::default() };
        assert_eq!(r.detail(), "25%  ·  50 of 200 MB  ·  1.00 MB/s  ·  4 peers  ·  3 min left");
    }
}
