// Copies bookmarks and history from another browser on this PC. ViewZero reads a copy of the
// other browser's files, so that browser can stay open and nothing in it changes.
use super::*;
use std::path::{Path, PathBuf};
pub const DONE: u32 = WM_APP + 19;
pub const BOOKMARKS: u8 = 1;
pub const HISTORY: u8 = 2;
const LIMIT: usize = 3000;
#[derive(Clone, PartialEq)]
pub enum Step {
    Choose,
    Working,
    Finished(String),
}
#[derive(Clone)]
pub struct Source {
    pub name: String,
    folder: PathBuf,
    firefox: bool,
}
#[derive(Clone)]
pub struct Menu {
    pub sources: Vec<Source>,
    pub at: usize,
    pub what: u8,
    pub step: Step,
}
// A page: address, title, visits, and the time in seconds since 1970.
pub type Item = (String, String, i64, i64);
#[derive(Default)]
struct Found {
    bookmarks: Option<Vec<Item>>,
    history: Option<Vec<Item>>,
}
thread_local! {
    static MENU: RefCell<Menu> = const { RefCell::new(Menu {
        sources: vec![], at: 0, what: BOOKMARKS | HISTORY, step: Step::Choose,
    }) };
}
pub fn menu() -> Menu {
    MENU.with_borrow(|m| m.clone())
}
// "history" or "bookmarks" ticks only that part.
pub fn prepare(what: u8) {
    let sources = sources();
    MENU.with_borrow_mut(|m| {
        if m.step != Step::Working {
            *m = Menu { sources, at: 0, what, step: Step::Choose };
        }
    });
}
pub fn pick(i: usize) {
    MENU.with_borrow_mut(|m| {
        if m.step != Step::Working {
            m.at = i;
            m.step = Step::Choose;
        }
    });
}
pub fn tick(what: u8) {
    MENU.with_borrow_mut(|m| {
        if m.step != Step::Working {
            m.what ^= what;
            m.step = Step::Choose;
        }
    });
}
fn sources() -> Vec<Source> {
    let place = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
    let (local, roaming) = (place("LOCALAPPDATA"), place("APPDATA"));
    let mut out = vec![];
    for (name, folder) in [
        ("Brave", local.join(r"BraveSoftware\Brave-Browser\User Data")),
        ("Google Chrome", local.join(r"Google\Chrome\User Data")),
        ("Microsoft Edge", local.join(r"Microsoft\Edge\User Data")),
        ("Vivaldi", local.join(r"Vivaldi\User Data")),
        ("Chromium", local.join(r"Chromium\User Data")),
        ("Opera", roaming.join(r"Opera Software\Opera Stable")),
        ("Opera GX", roaming.join(r"Opera Software\Opera GX Stable")),
    ] {
        out.extend(chromium(name, &folder));
    }
    for e in std::fs::read_dir(roaming.join(r"Mozilla\Firefox\Profiles")).into_iter().flatten().flatten() {
        if e.path().join("places.sqlite").is_file() {
            // The folder is called "ab12cd34.default-release".
            let folder = e.file_name().to_string_lossy().into_owned();
            let profile = folder.split_once('.').map_or("", |p| p.1).to_owned();
            let usual = profile.starts_with("default");
            let name = if usual { "Firefox".into() } else { format!("Firefox   ·   {profile}") };
            out.push(Source { name, folder: e.path(), firefox: true });
        }
    }
    out
}
fn chromium(name: &str, folder: &Path) -> Vec<Source> {
    let has = |p: &Path| p.join("History").is_file() || p.join("Bookmarks").is_file();
    let mut places: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            n == "Default" || n.to_string_lossy().starts_with("Profile ")
        })
        .map(|e| e.path())
        .filter(|p| has(p))
        .collect();
    places.sort();
    if has(folder) {
        places.push(folder.into());
    }
    let state = std::fs::read_to_string(folder.join("Local State")).unwrap_or_default();
    let state: serde_json::Value = serde_json::from_str(&state).unwrap_or_default();
    let several = places.len() > 1;
    places
        .into_iter()
        .map(|folder| {
            let key = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let person = state["profile"]["info_cache"][&key]["name"].as_str().unwrap_or(&key);
            let name = if several { format!("{name}   ·   {person}") } else { name.into() };
            Source { name, folder, firefox: false }
        })
        .collect()
}
pub fn start() {
    let m = menu();
    let Some(source) = m.sources.get(m.at).cloned() else { return };
    if m.what == 0 || m.step == Step::Working || private() {
        return;
    }
    MENU.with_borrow_mut(|m| m.step = Step::Working);
    let window = hwnd() as usize;
    std::thread::spawn(move || {
        let found = Box::into_raw(Box::new(read(&source, m.what)));
        unsafe {
            if PostMessageW(window as HWND, DONE, 0, found as isize) == 0 {
                drop(Box::from_raw(found));
            }
        }
    });
}
pub unsafe fn finish(found: isize) {
    let found = *Box::from_raw(found as *mut Found);
    let mut words = vec![];
    for (list, kind, one, many) in [
        (found.bookmarks, "bookmarks", "bookmark", "bookmarks"),
        (found.history, "history", "page of history", "pages of history"),
    ] {
        if let Some(list) = list {
            let n = store::import(kind, &list, LIMIT);
            words.push(format!("{n} new {}", if n == 1 { one } else { many }));
        }
    }
    let text = if words.is_empty() {
        "Nothing could be read. Close the other browser and try again.".into()
    } else {
        format!("Added {}.", words.join(" and "))
    };
    MENU.with_borrow_mut(|m| m.step = Step::Finished(text));
    marks::changed();
    panel::refresh_import();
}
fn read(s: &Source, what: u8) -> Found {
    let wants = |w: u8| what & w != 0;
    let mut found = Found::default();
    if s.firefox {
        copy(&s.folder.join("places.sqlite"), |db| {
            if wants(HISTORY) {
                found.history = Some(items(&db(&format!("SELECT url,title,visit_count,last_visit_date/1000000 FROM moz_places WHERE last_visit_date>0 AND hidden=0 ORDER BY last_visit_date DESC LIMIT {LIMIT}"))));
            }
            if wants(BOOKMARKS) {
                found.bookmarks = Some(items(&db("SELECT p.url,b.title,p.visit_count,b.dateAdded/1000000 FROM moz_bookmarks b JOIN moz_places p ON p.id=b.fk WHERE b.type=1 ORDER BY b.dateAdded DESC")));
            }
        });
        return found;
    }
    if wants(BOOKMARKS) {
        let file = s.folder.join("Bookmarks");
        found.bookmarks = match std::fs::read_to_string(&file) {
            Ok(text) => Some(bookmarks(&text)),
            // A profile without the file has no bookmarks.
            Err(_) if !file.exists() => Some(vec![]),
            Err(_) => None,
        };
    }
    if wants(HISTORY) {
        copy(&s.folder.join("History"), |db| {
            // Chromium counts from the year 1601.
            found.history = Some(items(&db(&format!("SELECT url,title,visit_count,last_visit_time/1000000-11644473600 FROM urls WHERE hidden=0 AND last_visit_time>0 ORDER BY last_visit_time DESC LIMIT {LIMIT}"))));
        });
    }
    found
}
// Works on a copy in ViewZero's own folder, and removes it again.
fn copy(file: &Path, work: impl FnOnce(&dyn Fn(&str) -> Vec<Vec<String>>)) {
    let folder = std::env::temp_dir().join(format!("ViewZero-import-{}", std::process::id()));
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let target = folder.join("copy.db");
    if std::fs::copy(file, &target).is_ok() {
        // The newest changes can still be in this second file.
        let mut wal = file.as_os_str().to_owned();
        wal.push("-wal");
        let _ = std::fs::copy(wal, folder.join("copy.db-wal"));
        store::reading(&target, work);
    }
    let _ = std::fs::remove_dir_all(folder);
}
fn items(rows: &[Vec<String>]) -> Vec<Item> {
    rows.iter()
        .filter(|r| r.len() == 4 && allowed(&r[0]))
        .map(|r| (r[0].clone(), r[1].clone(), r[2].parse().unwrap_or(1), r[3].parse().unwrap_or(0)))
        .collect()
}
fn bookmarks(text: &str) -> Vec<Item> {
    fn walk(v: &serde_json::Value, out: &mut Vec<Item>) {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        if text("type") == "url" && allowed(text("url")) {
            let added = text("date_added").parse::<i64>().unwrap_or(0) / 1_000_000 - 11_644_473_600;
            out.push((text("url").into(), text("name").into(), 1, added.max(0)));
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let mut out = vec![];
    for root in v["roots"].as_object().into_iter().flat_map(|r| r.values()) {
        walk(root, &mut out);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_other_browsers() {
        let folder = std::env::temp_dir().join(format!("vz-import-{}", std::process::id()));
        let profile = folder.join("Default");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"type":"folder","children":[{"type":"folder","name":"In","children":[
            {"type":"url","name":"Deep \"one\"","url":"https://deep.example/","date_added":"13400000000000000"}]},
            {"type":"url","name":"Script","url":"javascript:alert(1)"}]},"other":{"children":[]},"synced":{}}}"#,
        )
        .unwrap();
        store::reading(&profile.join("History"), |db| {
            db("CREATE TABLE urls(id INTEGER,url TEXT,title TEXT,visit_count INTEGER,last_visit_time INTEGER,hidden INTEGER);
                INSERT INTO urls VALUES(1,'https://a.example/o''x','A page',7,13400000000000000,0),(2,'chrome://settings','S',1,13400000000000001,0),(3,'https://b.example/','B',2,13400000100000000,0);");
        });
        let s = chromium("Test", &folder);
        assert_eq!((s.len(), s[0].name.as_str()), (1, "Test"));
        let found = read(&s[0], BOOKMARKS | HISTORY);
        let (b, h) = (found.bookmarks.unwrap(), found.history.unwrap());
        assert_eq!(b, [("https://deep.example/".into(), "Deep \"one\"".into(), 1, 1_755_526_400)]);
        assert_eq!((h.len(), h[0].0.as_str(), h[1].2), (2, "https://b.example/", 7));
        assert!(read(&s[0], HISTORY).bookmarks.is_none());

        // The newest page comes first, and a second import adds nothing.
        store::clear("history");
        store::record("history", "https://mine.example/");
        assert_eq!(store::import("history", &h, 3000), 2);
        assert_eq!(store::import("history", &h, 3000), 0);
        let order: Vec<_> = store::rows("history").into_iter().map(|r| r[1].clone()).collect();
        assert_eq!(order, ["https://mine.example/", "https://b.example/", "https://a.example/o'x"]);
        assert_eq!(store::matching("a.ex")[0].visits, 7);
        // Past the limit the oldest go.
        store::import("history", &h, 2);
        assert!(!store::contains("history", "https://a.example/o'x"));
        store::clear("history");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
