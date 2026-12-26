// Finds a newer ViewZero on GitHub, like update.rs on Windows. Nothing is downloaded or
// installed until the person asks.
use super::*;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "infinite667/ViewZero";
const LARGEST: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    version: String,
    size: u64,
    sha256: String,
}
impl Release {
    fn file(&self) -> String {
        format!("viewzero_{}_amd64.deb", self.version)
    }
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> P;
    fn gtk_dialog_add_button(d: P, text: Str, response: i32) -> P;
    fn gtk_dialog_get_content_area(d: P) -> P;
    fn gtk_dialog_set_default_response(d: P, response: i32);
    fn gtk_window_set_transient_for(w: P, parent: P);
    fn gtk_window_set_modal(w: P, on: i32);
    fn gtk_scrolled_window_new(h: P, v: P) -> P;
    fn gtk_label_set_line_wrap(l: P, on: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
}
const CHANGES: &str = include_str!("../docs/CHANGES-linux.md");
const YES: i32 = -8;
const NO: i32 = -9;

unsafe fn words(into: P, s: &str, name: &str) {
    let label = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(label, c(name).as_ptr());
    gtk_label_set_xalign(label, 0.0);
    gtk_label_set_line_wrap(label, 1);
    gtk_label_set_max_width_chars(label, 58);
    gtk_box_pack_start(into, label, 0, 0, 0);
}
// A card without a title bar, as the questions on Windows.
unsafe fn notice() -> (P, P) {
    let d = gtk_dialog_new();
    gtk_widget_set_name(d, c"notice".as_ptr());
    gtk_window_set_transient_for(d, WIN.get());
    gtk_window_set_modal(d, 1);
    gtk_window_set_decorated(d, 0);
    let body = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(body, 24);
    (d, body)
}
unsafe fn answer_button(d: P, text: &str, name: &str, response: i32) -> P {
    let button = gtk_dialog_add_button(d, c(text).as_ptr(), response);
    gtk_widget_set_name(button, c(name).as_ptr());
    button
}
unsafe fn install_question(version: &str, megabytes: f64) -> bool {
    let (d, body) = notice();
    words(body, &format!("Install ViewZero {version}?"), "title");
    words(body, &format!("ViewZero downloads {megabytes:.1} MB from GitHub, updates and opens again. Your open pages will close."), "muted");
    answer_button(d, "Install", "primary", YES);
    let later = answer_button(d, "Not now", "secondary", NO);
    gtk_dialog_set_default_response(d, NO);
    gtk_widget_show_all(d);
    // This can appear while the person is typing. Enter or Space must not install.
    gtk_widget_grab_focus(later);
    let answer = gtk_dialog_run(d);
    gtk_widget_destroy(d);
    answer == YES
}
// The versions after "old", up to this one, each with its titles and texts.
fn since(text: &str, old: [u32; 3], now: [u32; 3]) -> Vec<(&str, Vec<(&str, &str)>)> {
    let mut out: Vec<(&str, Vec<(&str, &str)>)> = vec![];
    for line in text.lines() {
        if let Some(number) = line.strip_prefix("## ") {
            out.push((number.trim(), vec![]));
        } else if let (Some(v), Some(line)) = (out.last_mut(), line.strip_prefix("- ")) {
            v.1.push(line.split_once(": ").unwrap_or((line, "")));
        }
    }
    out.retain(|v| numbers(v.0).is_some_and(|n| n > old && n <= now));
    out
}
// Shown once after an update. A first installation shows nothing.
pub unsafe extern "C" fn whats_new(_: P) -> i32 {
    if private() {
        return 0;
    }
    let folder = PathBuf::from(string(g_get_user_data_dir())).join("viewzero");
    let record = folder.join("version_seen");
    let seen = std::fs::read_to_string(&record).ok().map(|s| s.trim().to_owned());
    // Versions before this one kept no record, but they did keep cookies.
    let before = seen.clone().or_else(|| folder.join("cookies.sqlite").metadata().is_ok_and(|m| m.len() > 0).then(|| "0.0.0".to_owned()));
    if seen.as_deref() != Some(CURRENT) {
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(&record, CURRENT);
    }
    let (Some(before), Some(now)) = (before, numbers(CURRENT)) else { return 0 };
    let Some(old) = numbers(&before) else { return 0 };
    let versions = since(CHANGES, old, now);
    if versions.is_empty() {
        return 0;
    }
    show(versions, (old != [0, 0, 0]).then_some(&before));
    0
}
// Every version, when the person asks for it.
pub unsafe fn news() {
    show(since(CHANGES, [0, 0, 0], numbers(CURRENT).unwrap_or_default()), None);
}
unsafe fn show(versions: Vec<(&str, Vec<(&str, &str)>)>, before: Option<&String>) {
    let (d, body) = notice();
    let head = gtk_box_new(0, 14);
    gtk_box_pack_start(head, art::mark(), 0, 0, 0);
    words(head, "What's new in ViewZero", "title");
    gtk_box_pack_start(body, head, 0, 0, 6);
    let list = gtk_box_new(1, 4);
    for (number, changes) in versions {
        words(list, &format!("Version {number}"), "version");
        for (title, about) in changes {
            words(list, title, "strong");
            words(list, about, "muted");
        }
    }
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_widget_set_size_request(scroll, 590, 440);
    gtk_container_add(scroll, list);
    gtk_box_pack_start(body, scroll, 1, 1, 0);
    if let Some(before) = before {
        words(body, &format!("Updated from {before} to {CURRENT}"), "muted");
    }
    answer_button(d, "Got it", "primary", YES);
    gtk_widget_show_all(d);
    gtk_dialog_run(d);
    gtk_widget_destroy(d);
}
enum Answer {
    Found(Release, bool),
    Ready(PathBuf),
    Now(State),
}
// Worker threads leave answers here. The GTK thread picks them up.
static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}
// None means unreadable, and Some(None) means this version is the latest.
fn read(text: &str, current: &str) -> Option<Option<Release>> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    if json["draft"] == true || json["prerelease"] == true {
        return Some(None);
    }
    let version = json["tag_name"].as_str()?.strip_prefix('v')?;
    if numbers(version)? <= numbers(current)? {
        return Some(None);
    }
    let mut r = Release { version: version.into(), size: 0, sha256: String::new() };
    let file = json["assets"].as_array()?.iter().find(|a| a["name"] == r.file().as_str())?;
    r.size = file["size"].as_u64()?;
    r.sha256 = file["digest"].as_str()?.strip_prefix("sha256:")?.into();
    (r.sha256.len() == 64 && r.sha256.bytes().all(|b| b.is_ascii_hexdigit()) && r.size <= LARGEST)
        .then_some(Some(r))
}
fn curl(url: &str) -> Command {
    let mut c = Command::new("curl");
    c.args(["--silent", "--fail", "--location", "--proto", "=https", "--max-time", "300"]);
    c.args(["--max-filesize", &LARGEST.to_string(), "--user-agent", "ViewZero", url]);
    c
}
fn latest(current: &str) -> Option<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let out = curl(&url).output().ok()?;
    if !out.status.success() {
        return None;
    }
    read(&String::from_utf8(out.stdout).ok()?, current)
}
fn genuine(file: &Path, r: &Release) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() == r.size)
        && Command::new("sha256sum").arg(file).output().is_ok_and(|o| {
            o.status.success() && o.stdout.starts_with(r.sha256.to_ascii_lowercase().as_bytes())
        })
}
fn download(r: &Release, folder: &Path) -> Result<PathBuf, &'static str> {
    std::fs::create_dir_all(folder).map_err(|_| "The update could not be saved.")?;
    let file = folder.join(r.file());
    let url = format!("https://github.com/{REPO}/releases/download/v{}/{}", r.version, r.file());
    if !curl(&url).arg("--output").arg(&file).status().is_ok_and(|s| s.success()) {
        return Err("The download did not finish.");
    }
    if !genuine(&file, r) {
        let _ = std::fs::remove_file(&file);
        return Err("The download did not match its checksum.");
    }
    Ok(file)
}
// The setup window installs for one user, in this folder. An update has to replace that copy,
// or the menu would keep opening the old one.
fn own_copy() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("HOME")?).join(".local/opt/viewzero");
    folder.join("viewzero").is_file().then_some(folder)
}
// Takes the programs out of the package. No password is needed.
fn replace(package: &Path, app: &Path) -> bool {
    let out = package.with_extension("files");
    let _ = std::fs::remove_dir_all(&out);
    let ok = Command::new("dpkg-deb").arg("-x").arg(package).arg(&out).status().is_ok_and(|s| s.success())
        && ["viewzero", "viewzero-torrent"].iter().all(|name| {
            let new = out.join("usr/bin").join(name);
            // A release without the torrent engine leaves the one in place.
            if !new.is_file() {
                return *name != "viewzero";
            }
            let part = app.join(format!("{name}.new"));
            std::fs::copy(new, &part).is_ok() && std::fs::rename(part, app.join(name)).is_ok()
        });
    let _ = std::fs::remove_dir_all(out);
    ok
}
fn install(package: &Path) -> bool {
    match own_copy() {
        Some(app) => replace(package, &app),
        // Asks for the password and installs.
        None => Command::new("pkexec").args(["apt-get", "install", "-y"]).arg(package).status().is_ok_and(|s| s.success()),
    }
}
fn answer(a: Answer) {
    *ANSWER.lock().unwrap() = Some(a);
}
// What the About page says. Asked is true when the person pressed the button there.
#[derive(Clone)]
enum State {
    Unknown,
    Checking,
    Latest,
    Found(Release),
    Getting(Release),
    Failed(Option<Release>, String),
}
static STATE: Mutex<State> = Mutex::new(State::Unknown);
fn set(s: State) {
    *STATE.lock().unwrap() = s;
}
// The title, the text, the button and whether that installs.
pub fn row() -> (String, String, &'static str, bool) {
    use State::*;
    let have = format!("You have version {CURRENT}");
    let size = |r: &Release| format!("{:.1} MB from GitHub", r.size as f64 / 1048576.);
    match STATE.lock().unwrap().clone() {
        Unknown => ("ViewZero updates".into(), format!("{have}."), "Check now", false),
        Checking => ("Looking for updates…".into(), format!("{have}."), "Checking…", false),
        Latest => ("ViewZero is up to date".into(), format!("Version {CURRENT} is the latest version."), "Check again", false),
        Found(r) => (format!("ViewZero {} is available", r.version), format!("{have}  •  {}", size(&r)), "Install", true),
        Getting(r) => (format!("Installing ViewZero {}", r.version), format!("{}. ViewZero closes and opens again.", size(&r)), "Installing…", false),
        Failed(Some(r), why) => (format!("ViewZero {} was not installed", r.version), format!("{why} {have}."), "Try again", true),
        Failed(None, why) => ("Could not look for updates".into(), format!("{why} {have}."), "Try again", false),
    }
}
unsafe fn redraw() {
    if vault::page::showing("About") {
        vault::page::go("About");
    }
}
pub fn check(asked: bool) {
    if private() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    set(State::Checking);
    if asked {
        unsafe { redraw() };
    }
    std::thread::spawn(move || {
        answer(match latest(CURRENT) {
            Some(Some(r)) => Answer::Found(r, asked),
            Some(None) => Answer::Now(State::Latest),
            None => Answer::Now(State::Failed(None, "GitHub could not be reached.".into())),
        });
        BUSY.store(false, Ordering::Release);
    });
}
fn fetch(r: Release) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    set(State::Getting(r.clone()));
    let folder = PathBuf::from(unsafe { string(g_get_user_cache_dir()) }).join("viewzero/update");
    std::thread::spawn(move || {
        answer(match download(&r, &folder) {
            Ok(file) if install(&file) => Answer::Ready(file),
            Ok(_) => Answer::Now(State::Failed(Some(r), "The update was not installed.".into())),
            Err(why) => Answer::Now(State::Failed(Some(r), why.into())),
        });
        BUSY.store(false, Ordering::Release);
    });
}
// The Install button of the About page.
pub unsafe fn install_found() {
    let found = match &*STATE.lock().unwrap() {
        State::Found(r) | State::Failed(Some(r), _) => Some(r.clone()),
        _ => None,
    };
    if let Some(r) = found {
        if install_question(&r.version, r.size as f64 / 1048576.) {
            fetch(r);
        }
        redraw();
    }
}
pub unsafe extern "C" fn poll(_: P) -> i32 {
    // Take first, so the lock is free while a dialog is open.
    let next = ANSWER.lock().unwrap().take();
    match next {
        Some(Answer::Now(state)) => {
            // An installation that failed is said at once, wherever the person is.
            if let State::Failed(Some(_), why) = &state {
                extra::alert(why);
            }
            set(state);
            redraw();
        }
        Some(Answer::Found(r, asked)) => {
            set(State::Found(r.clone()));
            redraw();
            if !asked && install_question(&r.version, r.size as f64 / 1048576.) {
                fetch(r);
                redraw();
            }
        }
        Some(Answer::Ready(file)) => {
            let _ = std::fs::remove_file(file);
            let program = own_copy().map_or_else(|| "/usr/bin/viewzero".into(), |a| a.join("viewzero"));
            if Command::new(program).env("VIEWZERO_RESTART", "1").spawn().is_ok() {
                quit();
            }
        }
        None => {}
    }
    1
}
#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, name: &str, digest: &str) -> String {
        serde_json::json!({"tag_name": tag, "assets": [{"name": name, "size": 2, "digest": digest}]}).to_string()
    }
    #[test]
    fn reads_releases_and_checks_files() {
        let good = format!("sha256:{}", "ab".repeat(32));
        let name = "viewzero_0.10.0_amd64.deb";
        assert!(read(&release("v0.10.0", name, &good), "0.9.9").unwrap().is_some());
        assert_eq!(read(&release("v0.10.0", name, &good), "0.10.0"), Some(None));
        assert_eq!(read(&release("v0.10.0", "other.deb", &good), "0.9.9"), None);
        assert_eq!(read(&release("v0.10.0", name, "sha256:ab"), "0.9.9"), None);
        let file = std::env::temp_dir().join("viewzero-update-test");
        std::fs::write(&file, "MZ").unwrap();
        let mut r = Release {
            version: "1.0.0".into(),
            size: 2,
            sha256: "9b8db510ef42b8ed54a3712636fda55a4f8cfcd5493e20b74ab00cd4f3979f2d".into(),
        };
        assert!(genuine(&file, &r));
        r.sha256 = "0".repeat(64);
        assert!(!genuine(&file, &r));
    }
    #[test]
    #[ignore = "downloads the latest public release"]
    fn live_release() {
        let r = latest("0.0.1").expect("GitHub").expect("a release");
        let file = download(&r, &std::env::temp_dir().join("vz-live")).unwrap();
        eprintln!("Verified {} with {} bytes at {}", r.version, r.size, file.display());
    }
}
