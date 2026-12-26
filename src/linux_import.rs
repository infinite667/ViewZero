// Copies bookmarks and history from another browser on this PC. ViewZero reads a copy of the
// other browser's files, so nothing in that browser changes.
use super::*;
use crate::{browser::allowed, rules::bookmarks};
use std::{ffi::c_char, os::unix::fs::OpenOptionsExt, path::{Path, PathBuf}, collections::HashSet, io::Write};

#[link(name = "sqlite3")]
extern "C" {
    fn sqlite3_open(file: Str, db: *mut P) -> i32;
    fn sqlite3_prepare_v2(db: P, sql: Str, len: i32, statement: *mut P, rest: *mut Str) -> i32;
    fn sqlite3_step(statement: P) -> i32;
    fn sqlite3_column_text(statement: P, column: i32) -> *const c_char;
    fn sqlite3_finalize(statement: P) -> i32;
    fn sqlite3_close(db: P) -> i32;
}
const LIMIT: usize = 3000;
pub struct Source {
    pub name: String,
    folder: PathBuf,
    firefox: bool,
}
pub fn sources() -> Vec<Source> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut chromium = vec![];
    let mut firefox = vec![];
    for (name, path) in [
        ("Google Chrome", ".config/google-chrome"),
        ("Chromium", ".config/chromium"),
        ("Chromium (snap)", "snap/chromium/common/chromium"),
        ("Brave", ".config/BraveSoftware/Brave-Browser"),
        ("Microsoft Edge", ".config/microsoft-edge"),
        ("Vivaldi", ".config/vivaldi"),
        ("Opera", ".config/opera"),
    ] {
        chromium.push((name.to_string(), home.join(path)));
    }
    for path in [".mozilla/firefox", "snap/firefox/common/.mozilla/firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"] {
        firefox.push(("Firefox".to_string(), home.join(path)));
    }
    // Under WSL the browsers of Windows are on drive C.
    for user in std::fs::read_dir("/mnt/c/Users").into_iter().flatten().flatten() {
        let data = user.path().join("AppData");
        for (name, path) in [
            ("Google Chrome", "Local/Google/Chrome/User Data"),
            ("Brave", "Local/BraveSoftware/Brave-Browser/User Data"),
            ("Microsoft Edge", "Local/Microsoft/Edge/User Data"),
        ] {
            chromium.push((format!("{name} (Windows)"), data.join(path)));
        }
        firefox.push(("Firefox (Windows)".into(), data.join("Roaming/Mozilla/Firefox/Profiles")));
    }
    let mut out = vec![];
    for (name, root) in chromium {
        // A browser keeps one folder per profile. Opera keeps its files in the root.
        let mut folders = vec![root.clone()];
        folders.extend(std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()));
        for folder in folders {
            if folder.join("History").is_file() || folder.join("Bookmarks").is_file() {
                let profile = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let name = if folder == root || profile == "Default" { name.clone() } else { format!("{name}   ·   {profile}") };
                out.push(Source { name, folder, firefox: false });
            }
        }
    }
    for (name, root) in firefox {
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if e.path().join("places.sqlite").is_file() {
                out.push(Source { name: name.clone(), folder: e.path(), firefox: true });
            }
        }
    }
    out
}
// Runs a query with two text columns on a copy of the file. None when it could not be read.
fn query(file: &Path, sql: &str) -> Option<Vec<(String, String)>> {
    let work = std::env::temp_dir().join(format!("viewzero-import-{}", std::process::id()));
    // A new folder only this user can enter.
    let _ = std::fs::remove_dir_all(&work);
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&work).ok()?;
    let copy = work.join("copy.db");
    let rows = std::fs::copy(file, &copy).ok().and_then(|_| {
        // The newest changes can still be in this second file.
        let mut wal = file.as_os_str().to_owned();
        wal.push("-wal");
        let _ = std::fs::copy(wal, work.join("copy.db-wal"));
        unsafe { rows(&copy, sql) }
    });
    let _ = std::fs::remove_dir_all(work);
    rows
}
unsafe fn rows(file: &Path, sql: &str) -> Option<Vec<(String, String)>> {
    let (mut db, mut statement) = (NIL, NIL);
    let mut out = None;
    if sqlite3_open(c(&file.to_string_lossy()).as_ptr(), &mut db) == 0 && sqlite3_prepare_v2(db, c(sql).as_ptr(), -1, &mut statement, std::ptr::null_mut()) == 0 {
        let text = |s: P, i| {
            let t = sqlite3_column_text(s, i);
            if t.is_null() { String::new() } else { std::ffi::CStr::from_ptr(t).to_string_lossy().into_owned() }
        };
        let mut list = vec![];
        let mut status = sqlite3_step(statement);
        // 100 is a row and 101 is the end.
        while status == 100 {
            list.push((text(statement, 0), text(statement, 1)));
            status = sqlite3_step(statement);
        }
        out = (status == 101).then_some(list);
    }
    sqlite3_finalize(statement);
    sqlite3_close(db);
    out
}
fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
    if v["type"] == "url" {
        out.extend(v["url"].as_str().map(String::from));
    }
    for child in v["children"].as_array().into_iter().flatten() {
        walk(child, out);
    }
}
// Adds the bookmarks that are not there yet and returns how many.
pub fn take_bookmarks(source: &Source, file: &Path) -> Option<usize> {
    let found = if source.firefox {
        query(&source.folder.join("places.sqlite"), "SELECT p.url,'' FROM moz_bookmarks b JOIN moz_places p ON p.id=b.fk WHERE b.type=1 ORDER BY b.dateAdded")?.into_iter().map(|r| r.0).collect()
    } else {
        let path = source.folder.join("Bookmarks");
        let mut list = vec![];
        if path.exists() {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
            v["roots"].as_object().into_iter().flat_map(|r| r.values()).for_each(|r| walk(r, &mut list));
        }
        list
    };
    let mut list = bookmarks(file);
    let mut have: HashSet<String> = list.iter().cloned().collect();
    let before = list.len();
    list.extend(found.into_iter().filter(|u: &String| allowed(u) && !u.contains('\n') && have.insert(u.clone())));
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(file, list.join("\n")).ok()?;
    Some(list.len() - before)
}
// The history file has the oldest page first. Imported pages go before those of ViewZero.
pub fn take_history(source: &Source, file: &Path) -> Option<usize> {
    let (name, sql) = if source.firefox {
        ("places.sqlite", "SELECT url,title FROM moz_places WHERE last_visit_date>0 AND hidden=0 ORDER BY last_visit_date DESC LIMIT 3000")
    } else {
        ("History", "SELECT url,title FROM urls WHERE hidden=0 AND last_visit_time>0 ORDER BY last_visit_time DESC LIMIT 3000")
    };
    let found = query(&source.folder.join(name), sql)?;
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let mut have: HashSet<String> = old.lines().map(|l| l.split('\t').next().unwrap_or(l).to_owned()).collect();
    let mut new: Vec<String> = found
        .into_iter()
        .filter(|(url, _)| allowed(url) && !url.contains(['\n', '\t']) && have.insert(url.clone()))
        .map(|(url, title)| format!("{url}\t{}", title.replace(['\n', '\t', '\r'], " ")))
        .collect();
    new.truncate(LIMIT.saturating_sub(old.lines().count()));
    new.reverse();
    let added = new.len();
    new.extend(old.lines().map(String::from));
    std::fs::create_dir_all(file.parent()?).ok()?;
    let mut out = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(file).ok()?;
    out.write_all(new.join("\n").as_bytes()).ok()?;
    if !old.is_empty() && old.ends_with('\n') || old.is_empty() && added > 0 {
        out.write_all(b"\n").ok()?;
    }
    Some(added)
}
