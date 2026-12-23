// Torrents. ViewZero asks first, then a small separate program does the download. That program
// only runs while a torrent is active, so nobody else pays for it in memory.
use super::*;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::Mutex,
};
use windows_sys::Win32::UI::Shell::{
    AssocQueryStringW, FOLDERID_Downloads, SHGetKnownFolderPath, ShellExecuteW,
};
pub const CHANGED: u32 = WM_APP + 14;
const HELPER: &str = "ViewZero-Torrent.exe";
const LONGEST: usize = 8000;

#[derive(Clone, Default, PartialEq)]
pub enum Step {
    #[default]
    Ask,
    // The person said no. Holds the name of another app that can open it, if there is one.
    Other(Option<String>),
}
#[derive(Clone, Default)]
pub struct Question {
    pub source: String,
    pub name: String,
    pub step: Step,
}
#[derive(Clone, Default)]
pub struct Row {
    pub key: u64,
    pub name: String,
    pub state: State,
    source: String,
    folder: String,
    path: String,
    record: String,
    done: u64,
    total: u64,
    rate: u64,
    peers: u64,
    error: String,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum State {
    // Waits for the person, for example after ViewZero was closed.
    #[default]
    Stopped,
    Search,
    Active,
    Paused,
    Failed,
}
struct Engine {
    child: Child,
    orders: ChildStdin,
}
thread_local! {
    static QUESTION: RefCell<Option<Question>> = const { RefCell::new(None) };
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(vec![]) };
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static LOADED: Cell<bool> = const { Cell::new(false) };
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
// Called for a link the person clicked and for a torrent file that finished downloading.
pub fn offer(source: &str) {
    let source = if magnet(source) { tidy(source) } else { source.to_string() };
    // One question at a time, so a page cannot pile them up.
    if QUESTION.with_borrow(|q| q.is_some()) {
        return;
    }
    QUESTION.replace(Some(Question {
        name: title(&source),
        source,
        step: Step::Ask,
    }));
    unsafe {
        PostMessageW(hwnd(), CHANGED, 1, 0);
    }
}
pub fn question() -> Option<Question> {
    QUESTION.with_borrow(|q| q.clone())
}
pub fn forget() {
    QUESTION.take();
}
pub fn refuse() {
    QUESTION.with_borrow_mut(|q| {
        if let Some(q) = q {
            q.step = Step::Other(other_app(if magnet(&q.source) { "magnet" } else { ".torrent" }));
        }
    });
}
pub fn accept() {
    load();
    if let Some(q) = QUESTION.take() {
        if ROWS.with_borrow(|r| r.iter().any(|r| r.source == q.source)) {
            return;
        }
        let key = NEXT.replace(NEXT.get() + 1);
        ROWS.with_borrow_mut(|r| {
            r.push(Row {
                key,
                name: q.name,
                source: q.source,
                ..Default::default()
            })
        });
        begin(key);
    }
}
pub fn hand_on() {
    if let Some(q) = QUESTION.take() {
        let done = unsafe {
            ShellExecuteW(hwnd(), null(), wide(&q.source).as_ptr(), null(), null(), SW_SHOWNORMAL)
        };
        if done as isize <= 32 {
            actions::alert("The other app could not be opened.");
        }
    }
}
fn other_app(kind: &str) -> Option<String> {
    let ask = |what: i32| unsafe {
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        // 0x40: do not fall back to the "unknown file type" entry.
        let code = AssocQueryStringW(0x40, what, wide(kind).as_ptr(), null(), buf.as_mut_ptr(), &mut n);
        (code == 0 && n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    };
    // 2: the program. 4: its friendly name.
    let program = ask(2)?;
    if program.to_ascii_lowercase().ends_with("openwith.exe") {
        return None;
    }
    let file = Path::new(&program).file_stem().map(|s| s.to_string_lossy().into_owned());
    ask(4).filter(|n| !n.trim().is_empty()).or(file)
}
fn downloads() -> Option<PathBuf> {
    unsafe {
        let mut p = null_mut();
        let found = SHGetKnownFolderPath(&FOLDERID_Downloads, 0x8000, null_mut(), &mut p) >= 0;
        let folder = found.then(|| PWSTR(p).to_string().ok()).flatten();
        windows_sys::Win32::System::Com::CoTaskMemFree(p.cast());
        // Tests must not fill the real folder.
        #[cfg(debug_assertions)]
        if let Some(dir) = std::env::var_os("VZ_TORRENT_DIR") {
            return Some(dir.into());
        }
        folder.map(PathBuf::from)
    }
}
// All torrents go here, each in a folder of its own.
pub fn folder() -> Option<PathBuf> {
    let folder = downloads()?.join("ViewZero torrents");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}
fn start() -> Option<Engine> {
    let folder = folder()?;
    let program = std::env::current_exe().ok()?.with_file_name(HELPER);
    let mut command = Command::new(program);
    command.arg(&folder).current_dir(&folder);
    if !private() {
        command.arg(profiles::folder().join("Torrents"));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()
        .ok()?;
    let orders = child.stdin.take()?;
    let news = BufReader::new(child.stdout.take()?);
    let (id, window) = (child.id(), hwnd() as usize);
    std::thread::spawn(move || {
        for line in news.lines().map_while(|l| l.ok()) {
            NEWS.lock().unwrap().push((id, line));
            unsafe { PostMessageW(window as HWND, CHANGED, 0, 0) };
        }
        NEWS.lock().unwrap().push((id, String::new()));
        unsafe { PostMessageW(window as HWND, CHANGED, 0, 0) };
    });
    Some(Engine { child, orders })
}
fn send(order: Value) -> bool {
    ENGINE.with_borrow_mut(|e| {
        e.as_mut()
            .is_some_and(|e| writeln!(e.orders, "{order}").and_then(|_| e.orders.flush()).is_ok())
    })
}
fn change(key: u64, f: impl FnOnce(&mut Row)) {
    ROWS.with_borrow_mut(|r| {
        if let Some(r) = r.iter_mut().find(|r| r.key == key) {
            f(r)
        }
    });
}
fn begin(key: u64) {
    if ENGINE.with_borrow(|e| e.is_none()) {
        ENGINE.set(start());
    }
    let Some(row) = ROWS.with_borrow(|r| r.iter().find(|r| r.key == key).cloned()) else {
        return;
    };
    let sent = send(json!({"do": "add", "key": key, "source": row.source, "folder": row.folder}));
    change(key, |r| {
        r.state = if sent { State::Search } else { State::Failed };
        r.error = if sent { String::new() } else { "The torrent downloader could not start.".into() };
        (r.rate, r.peers) = (0, 0);
    });
    keep(key);
}
// Remembers an unfinished torrent, so a later start of ViewZero can go on with it.
fn keep(key: u64) {
    change(key, |r| {
        let record = json!({"source": r.source, "folder": r.folder, "name": r.name}).to_string();
        if record != r.record {
            store::forget("torrents", &r.record);
            store::record("torrents", &record);
            r.record = record;
        }
    });
}
fn load() {
    if LOADED.replace(true) {
        return;
    }
    for row in store::rows("torrents").iter().rev() {
        let Ok(v) = serde_json::from_str::<Value>(&row[1]) else { continue };
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        ROWS.with_borrow_mut(|r| {
            r.push(Row {
                key: NEXT.replace(NEXT.get() + 1),
                name: text("name"),
                source: text("source"),
                folder: text("folder"),
                record: row[1].clone(),
                ..Default::default()
            })
        });
    }
}
pub fn rows() -> Vec<Row> {
    load();
    ROWS.with_borrow(|r| r.clone())
}
pub fn active() -> bool {
    ROWS.with_borrow(|r| r.iter().any(|r| matches!(r.state, State::Search | State::Active)))
}
// The first button of a row: pause, go on, or try again.
pub fn press(key: u64) {
    let Some(state) = ROWS.with_borrow(|r| r.iter().find(|r| r.key == key).map(|r| r.state)) else {
        return;
    };
    match state {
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
pub fn cancel(key: u64) {
    let Some(row) = ROWS.with_borrow(|r| r.iter().find(|r| r.key == key).cloned()) else {
        return;
    };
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
    forget_row(&row);
}
fn forget_row(row: &Row) {
    store::forget("torrents", &row.record);
    ROWS.with_borrow_mut(|r| r.retain(|r| r.key != row.key));
    // The engine ends by itself once its pipe closes.
    let idle = ROWS.with_borrow(|r| {
        r.iter().all(|r| matches!(r.state, State::Stopped | State::Failed))
    });
    if idle {
        ENGINE.take();
    }
}
pub fn news() {
    let lines = std::mem::take(&mut *NEWS.lock().unwrap());
    let mut done = vec![];
    for (id, line) in lines {
        if ENGINE.with_borrow(|e| e.as_ref().map(|e| e.child.id())) != Some(id) {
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
                for (field, name) in [
                    (&mut r.name, "name"),
                    (&mut r.source, "saved"),
                    (&mut r.folder, "folder"),
                    (&mut r.path, "path"),
                ] {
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
                done.extend(ROWS.with_borrow(|r| r.iter().find(|r| r.key == key).cloned()));
            }
        }
    }
    for row in done {
        send(json!({"do": "remove", "key": row.key, "files": false}));
        store::record("finished", &row.path);
        forget_row(&row);
        site::tell(&format!("Downloaded {}", short(&row.name)));
    }
}
fn short(name: &str) -> String {
    if name.chars().count() > 30 {
        name.chars().take(29).chain(Some('…')).collect()
    } else {
        name.into()
    }
}
impl Row {
    pub fn percent(&self) -> i32 {
        (self.done.saturating_mul(100) / self.total.max(1)).min(100) as i32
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
        assert_eq!(title("magnet:?xt=urn:btih:08ada5a7"), "Torrent");
        assert_eq!(title(r"C:\Users\x\Downloads\debian.iso.torrent"), "debian.iso");
        for bad in ["https://a.b/?xt=urn:btih:1", "magnet:", "magnet:?dn=x", "magnet:?xt=urn:btih:1\n"] {
            assert!(!magnet(bad), "{bad:?}");
        }
        assert!(!tidy("magnet:?xt=urn:btih:1&dn=a\" b\\").contains(['"', ' ', '\\']));
    }
    #[test]
    fn finds_other_apps() {
        // Windows forgets the browser for links when a new one was installed, but some kind of
        // file always has a program. Nothing opens an invented kind of link.
        let known: Vec<_> = ["https", ".html", ".txt", ".msi", ".zip"].iter().filter_map(|k| other_app(k)).collect();
        assert!(!known.is_empty() && known.iter().all(|n| !n.trim().is_empty()));
        assert_eq!(other_app("viewzero-no-such-link"), None);
    }
    #[test]
    fn describes_progress() {
        let mut r = Row { state: State::Active, done: 50_000_000, total: 200_000_000, rate: 1_000_000, peers: 4, ..Default::default() };
        assert_eq!(r.detail(), "25%  ·  50 of 200 MB  ·  1.00 MB/s  ·  4 peers  ·  3 min left");
        r.rate = 0;
        assert_eq!(r.detail(), "25%  ·  50 of 200 MB  ·  0.00 MB/s  ·  4 peers");
        assert_eq!(Row::default().percent(), 0);
    }
}
