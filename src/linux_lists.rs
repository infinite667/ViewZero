// EasyList and EasyPrivacy on Linux. The web engine compiles its own fast filter from them, which
// needs a few seconds and much memory. A second ViewZero process does that once for each version
// of the lists and then ends. All windows and profiles use the result.
use super::*;
use crate::{convert, filters};
use adblock::Engine;
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command as Program, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, RwLock,
    },
    time::{Duration, UNIX_EPOCH},
};
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_main_loop_new(context: P, running: i32) -> P;
    fn g_main_loop_run(l: P);
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_get_major_version() -> u32;
    fn webkit_get_minor_version() -> u32;
    fn webkit_get_micro_version() -> u32;
    fn webkit_user_content_filter_store_load(s: P, id: Str, cancel: P, cb: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_user_content_filter_store_load_finish(s: P, result: P, error: P) -> P;
}
// The argument that makes ViewZero only prepare the lists.
const HELPER: &str = "--filters";
const NAMES: [&str; 2] = ["EasyList", "EasyPrivacy"];
const FRESH: Duration = Duration::from_secs(4 * 86400);
static ENGINE: RwLock<Option<Engine>> = RwLock::new(None);
static VERSIONS: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);
static UPDATING: AtomicBool = AtomicBool::new(false);
static WORKING: AtomicBool = AtomicBool::new(false);
thread_local! {
    // What the helper was last started for.
    static TRIED: std::cell::RefCell<PathBuf> = std::cell::RefCell::default();
}

// ---- Questions to the filter engine. Until it is ready it blocks nothing.
pub fn matches(uri: &str, origin: &str, kind: &str) -> bool {
    ENGINE.read().unwrap().as_ref().is_some_and(|e| filters::blocks(e, uri, origin, kind, "GET"))
}
pub fn popup(uri: &str, origin: &str) -> bool {
    ENGINE.read().unwrap().as_ref().is_some_and(|e| filters::popup(e, uri, origin))
}
pub fn selectors(uri: &str, classes: &[String], ids: &[String]) -> Vec<String> {
    ENGINE.read().unwrap().as_ref().map_or(vec![], |e| filters::selectors(e, uri, classes, ids))
}

// ---- Files
// The lists as they were downloaded, with a zero byte between them.
fn saved() -> PathBuf {
    persons::roots().0.join("viewzero/lists.txt")
}
fn cache() -> PathBuf {
    persons::roots().1.join("viewzero/filters")
}
fn seconds(path: &std::path::Path) -> u64 {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}
fn program() -> Option<PathBuf> {
    // After an update the system adds this to the name of the running program.
    let name = std::env::current_exe().ok()?.to_string_lossy().trim_end_matches(" (deleted)").to_owned();
    Some(name.into())
}
// Another version of ViewZero, the web engine or the lists needs another result.
fn folder() -> PathBuf {
    let app = program().and_then(|p| p.metadata().ok()).map_or(0, |m| m.len());
    let engine = unsafe { [webkit_get_major_version(), webkit_get_minor_version(), webkit_get_micro_version()] };
    cache().join(format!("{}-{app}-{}.{}.{}-{}", env!("CARGO_PKG_VERSION"), engine[0], engine[1], engine[2], seconds(&saved())))
}
fn unpack(data: &'static [u8]) -> Option<String> {
    let mut gzip = Program::new("gzip").arg("-dc").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let mut input = gzip.stdin.take()?;
    let feed = std::thread::spawn(move || input.write_all(data));
    let out = gzip.wait_with_output().ok()?;
    feed.join().ok()?.ok()?;
    String::from_utf8(out.stdout).ok()
}
fn bundled() -> Option<[String; 2]> {
    Some([unpack(include_bytes!("../assets/easylist.txt.gz"))?, unpack(include_bytes!("../assets/easyprivacy.txt.gz"))?])
}
fn downloaded() -> Option<[String; 2]> {
    let mut text = String::new();
    std::fs::File::open(saved()).ok()?.take((2 * filters::MAX + 2) as u64).read_to_string(&mut text).ok()?;
    let (a, b) = text.split_once('\0')?;
    Some([a.into(), b.into()])
}
fn versions(lists: &[String; 2]) -> Option<[String; 2]> {
    Some([filters::version(&lists[0], NAMES[0])?, filters::version(&lists[1], NAMES[1])?])
}

// ---- The helper process
pub fn helper() -> bool {
    std::env::args_os().nth(1).is_some_and(|a| a == HELPER)
}
unsafe extern "C" fn compiled(store: P, result: P, data: P) {
    let (folder, note) = *Box::from_raw(data as *mut (PathBuf, String));
    let ok = !webkit_user_content_filter_store_save_finish(store, result, NIL).is_null()
        && std::fs::write(folder.join("ready"), note).is_ok();
    if ok {
        // Results of older versions. A window that still uses one keeps it until it closes.
        for e in std::fs::read_dir(cache()).into_iter().flatten().flatten() {
            if e.path().is_dir() && e.path() != folder {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    std::process::exit(!ok as i32);
}
pub unsafe fn prepare() -> ! {
    let folder = folder();
    let _ = std::fs::create_dir_all(&folder);
    // Several windows can start at once. The second helper finds the work done.
    let lock = std::fs::File::create(cache().join("lock"));
    if let Ok(l) = &lock {
        let _ = l.lock();
    }
    if folder.join("ready").exists() {
        std::process::exit(0);
    }
    let choose = |lists: [String; 2]| {
        let v = versions(&lists)?;
        let engine = filters::build(lists[0].clone(), lists[1].clone())?;
        Some((lists, v, engine))
    };
    let Some((lists, v, engine)) = downloaded().and_then(choose).or_else(|| bundled().and_then(choose)) else {
        std::process::exit(1)
    };
    if std::fs::write(folder.join("engine"), engine.serialize()).is_err() {
        std::process::exit(1);
    }
    drop(engine);
    let own = include_str!("../assets/extra.txt");
    let json = format!("[{}]", convert::rules(lists.iter().map(String::as_str).chain([own])).join(","));
    drop(lists);
    let store = webkit_user_content_filter_store_new(c(&folder.to_string_lossy()).as_ptr());
    let bytes = g_bytes_new(json.as_ptr(), json.len());
    drop(json);
    let note = Box::into_raw(Box::new((folder, v.join(" "))));
    webkit_user_content_filter_store_save(store, c"full".as_ptr(), bytes, NIL, compiled, note.cast());
    g_bytes_unref(bytes);
    g_main_loop_run(g_main_loop_new(NIL, 0));
    std::process::exit(1)
}

// ---- Loading what the helper made
unsafe extern "C" fn loaded(store: P, result: P, _: P) {
    let filter = webkit_user_content_filter_store_load_finish(store, result, NIL);
    WORKING.store(false, Ordering::Relaxed);
    arrived(filter);
}
// The engine is there before the filter, so that the first page can use both.
unsafe extern "C" fn open(folder: P) -> i32 {
    let folder = *Box::from_raw(folder as *mut PathBuf);
    let store = webkit_user_content_filter_store_new(c(&folder.to_string_lossy()).as_ptr());
    webkit_user_content_filter_store_load(store, c"full".as_ptr(), NIL, loaded, NIL);
    g_object_unref(store);
    0
}
// Loads the filter for the lists of today, or has it made first. `arrived` gets it in the end.
pub unsafe fn load() {
    crate::suffixes::ready();
    if WORKING.swap(true, Ordering::Relaxed) {
        return;
    }
    let folder = folder();
    if let Ok(note) = std::fs::read_to_string(folder.join("ready")) {
        note_versions(&note);
        std::thread::spawn(move || {
            let mut engine = Engine::default();
            if std::fs::read(folder.join("engine")).is_ok_and(|data| engine.deserialize(&data).is_ok()) {
                *ENGINE.write().unwrap() = Some(engine);
            }
            unsafe { g_idle_add(open, Box::into_raw(Box::new(folder)).cast()) };
        });
        return;
    }
    // A second try would end the same way.
    let tried = TRIED.with_borrow_mut(|t| std::mem::replace(t, folder.clone()) == folder);
    if !tried {
        std::thread::spawn(|| {
            let made = program().is_some_and(|exe| Program::new(exe).arg(HELPER).stdin(Stdio::null()).status().is_ok());
            unsafe { g_idle_add(ended, made as usize as P) };
        });
    } else {
        WORKING.store(false, Ordering::Relaxed);
    }
    arrived(NIL);
}
// The lists may have changed while the helper worked. Then it runs once more.
unsafe extern "C" fn ended(_: P) -> i32 {
    WORKING.store(false, Ordering::Relaxed);
    load();
    vault::page::redraw("Shields");
    0
}
pub fn ready() -> bool {
    ENGINE.read().unwrap().is_some()
}

// ---- Updates
fn note_versions(note: &str) {
    let mut words = note.split(' ').map(str::to_owned);
    *VERSIONS.lock().unwrap() = [words.next().unwrap_or_default(), words.next().unwrap_or_default()];
}
pub fn inspect() -> ([String; 2], String) {
    // On the home page nothing has asked for the filters yet.
    if VERSIONS.lock().unwrap()[0].is_empty() {
        if let Ok(note) = std::fs::read_to_string(folder().join("ready")) {
            note_versions(&note);
        }
    }
    let v = VERSIONS.lock().unwrap().clone().map(|v| if v.is_empty() { "…".into() } else { v });
    let age = saved().metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let status = if UPDATING.load(Ordering::Relaxed) {
        "Updating…".into()
    } else if WORKING.load(Ordering::Relaxed) {
        "Preparing the lists…".into()
    } else {
        match age.map(|a| a.as_secs() / 86400) {
            Some(0) => "Updated today".into(),
            Some(1) => "Updated yesterday".into(),
            Some(n) => format!("Updated {n} days ago"),
            None => "Bundled lists".into(),
        }
    };
    (v, status)
}
fn fetch(name: &str) -> Option<String> {
    let out = Program::new("curl")
        .args(["-fsS", "--proto", "=https", "--max-time", "90", "--retry", "1", "--compressed", "--max-filesize"])
        .arg(filters::MAX.to_string())
        .arg(format!("https://easylist.to/easylist/{name}.txt"))
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    String::from_utf8(out.stdout).ok()
}
fn refresh() -> bool {
    (|| {
        let lists = [fetch("easylist")?, fetch("easyprivacy")?];
        let new = versions(&lists)?;
        let old = VERSIONS.lock().unwrap().clone();
        if new.iter().zip(&old).any(|(n, o)| n < o) {
            return None;
        }
        let target = saved();
        let part = target.with_extension(format!("{}.part", std::process::id()));
        std::fs::create_dir_all(target.parent()?).ok()?;
        let done = std::fs::write(&part, lists.join("\0")).and_then(|()| std::fs::rename(&part, &target));
        let _ = std::fs::remove_file(part);
        done.ok()
    })()
    .is_some()
}
pub fn update(manual: bool) {
    if UPDATING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let ok = refresh();
        UPDATING.store(false, Ordering::Relaxed);
        // 0 is silent.
        let result: usize = if ok { 1 } else if manual { 2 } else { 0 };
        unsafe { g_idle_add(updated, result as P) };
    });
}
unsafe extern "C" fn updated(result: P) -> i32 {
    match result as usize {
        1 => load(),
        2 => extra::alert("The filter lists could not be downloaded. The previous ones stay active."),
        _ => {}
    }
    vault::page::redraw("Shields");
    0
}
// Every four days, as on Windows. Private windows only read.
pub fn check() {
    let fresh = saved().metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a < FRESH);
    if !private() && !fresh && vault::page::pref("lists", true) {
        update(false);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_lists_work() {
        let lists = bundled().unwrap();
        assert!(versions(&lists).is_some());
        let own = include_str!("../assets/extra.txt");
        let rules = convert::rules(lists.iter().map(String::as_str).chain([own]));
        assert!(rules.len() > 90_000, "{}", rules.len());
        let [a, b] = lists;
        let engine = filters::build(a, b).unwrap();
        // What the helper saves can be read again.
        let mut back = Engine::default();
        back.deserialize(&engine.serialize()).unwrap();
        assert!(filters::popup(&back, "https://adspredictiv.com/x", "https://example.org/"));
        assert!(!filters::popup(&back, "https://accounts.google.com/", "https://example.org/"));
        assert!(filters::selectors(&back, "https://example.org/", &["ad-banner-300".into()], &[]).iter().any(|s| s == ".ad-banner-300"));
    }
}
