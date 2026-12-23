// Use Windows' SQLite for atomic updates and safe sharing across browser windows.
use super::*;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::PathBuf,
};
type Ptr = *mut c_void;
type Callback = unsafe extern "C" fn(Ptr, i32, *mut *mut c_char, *mut *mut c_char) -> i32;
#[link(name = "winsqlite3")]
extern "C" {
    fn sqlite3_open(name: *const c_char, db: *mut Ptr) -> i32;
    fn sqlite3_exec(db: Ptr, sql: *const c_char, cb: Option<Callback>, ctx: Ptr, err: Ptr) -> i32;
    fn sqlite3_close(db: Ptr) -> i32;
    fn sqlite3_open_v2(name: *const c_char, db: *mut Ptr, flags: i32, vfs: *const c_char) -> i32;
}
pub fn folder() -> PathBuf {
    let p = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into_os_string()),
    )
    .join("ViewZero");
    let _ = std::fs::create_dir_all(&p);
    p
}
type Rows = Vec<Vec<String>>;
unsafe extern "C" fn row(ctx: Ptr, n: i32, values: *mut *mut c_char, _: *mut *mut c_char) -> i32 {
    let mut r = vec![];
    for i in 0..n {
        let v = *values.add(i as usize);
        r.push(if v.is_null() {
            String::new()
        } else {
            CStr::from_ptr(v).to_string_lossy().into_owned()
        });
    }
    (*(ctx as *mut Rows)).push(r);
    0
}
struct Db(Ptr);
impl Drop for Db {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                sqlite3_close(self.0);
            }
        }
    }
}
impl Db {
    fn open() -> Self {
        let path = if private() || cfg!(test) {
            ":memory:".into()
        } else {
            folder().join("browser.db").to_string_lossy().into_owned()
        };
        let mut p = null_mut();
        if unsafe { sqlite3_open(CString::new(path).unwrap().as_ptr(), &mut p) } != 0 {
            if !p.is_null() {
                unsafe {
                    sqlite3_close(p);
                }
            }
            return Self(null_mut());
        }
        let db = Self(p);
        db.run("PRAGMA busy_timeout=350; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;
        CREATE TABLE IF NOT EXISTS library (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, value TEXT NOT NULL, added INTEGER DEFAULT (strftime('%s','now')), UNIQUE(kind,value));
        CREATE TABLE IF NOT EXISTS preferences (name TEXT PRIMARY KEY, enabled INTEGER NOT NULL);");
        db.run("CREATE TABLE IF NOT EXISTS sites (site TEXT NOT NULL, kind TEXT NOT NULL, allow INTEGER NOT NULL, PRIMARY KEY(site,kind));");
        db.run("CREATE TABLE IF NOT EXISTS tabs (n INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT, pinned INTEGER, grp INTEGER, front INTEGER); CREATE TABLE IF NOT EXISTS groups (id INTEGER PRIMARY KEY, name TEXT, color INTEGER, folded INTEGER);");
        // Older versions did not keep these. They fail when they are there already.
        db.run("ALTER TABLE library ADD COLUMN title TEXT;");
        db.run("ALTER TABLE library ADD COLUMN visits INTEGER;");
        if private() && !cfg!(test) {
            db.inherit(&folder().join("browser.db"));
        }
        db
    }
    // Private windows start from the saved settings. The file is opened read-only and
    // changes made in the private window stay in memory.
    fn inherit(&self, file: &std::path::Path) {
        const READONLY: i32 = 1;
        let Ok(name) = CString::new(file.to_string_lossy().as_bytes()) else {
            return;
        };
        let mut p = null_mut();
        let ok = unsafe { sqlite3_open_v2(name.as_ptr(), &mut p, READONLY, null()) } == 0;
        let saved = Self(p);
        if ok {
            saved.run("PRAGMA busy_timeout=350;");
            for r in saved.run("SELECT name,enabled FROM preferences") {
                if let Ok(value) = r[1].parse::<i64>() {
                    self.run(&format!(
                        "INSERT OR REPLACE INTO preferences VALUES({},{value})",
                        quote(&r[0])
                    ));
                }
            }
        }
    }
    fn run(&self, sql: &str) -> Rows {
        let mut rows: Rows = vec![];
        if !self.0.is_null() {
            if let Ok(query) = CString::new(sql) {
                unsafe {
                    sqlite3_exec(
                        self.0,
                        query.as_ptr(),
                        Some(row),
                        (&mut rows as *mut Rows).cast(),
                        null_mut(),
                    );
                }
            }
        }
        rows
    }
}
thread_local! {static DB:Db=Db::open();}
fn query(sql: &str) -> Rows {
    DB.with(|db| db.run(sql))
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
pub fn pref(name: &str) -> bool {
    query(&format!(
        "SELECT enabled FROM preferences WHERE name={}",
        quote(name)
    ))
    .first()
    .map_or(
        matches!(
            name,
            "warm"
                | "clock"
                | "updates"
                | "app_updates"
                | "ext_updates"
                | "tools_side"
                | "cosmetic"
                | "sleep"
                | "history"
                | "shortcuts"
                | "wallpaper"
                | "confirm"
                | "ask"
                | "secure"
                | "unload"
                | "suggest"
                | "passwords"
        ),
        |r| r[0] == "1",
    )
}
pub fn permission(site: &str, kind: &str) -> Option<i32> {
    let sql = format!("SELECT allow FROM sites WHERE site={} AND kind={}", quote(site), quote(kind));
    query(&sql).first()?[0].parse().ok()
}
pub fn permit(site: &str, kind: &str, allow: Option<bool>) {
    query(&match allow {
        Some(a) => format!("INSERT OR REPLACE INTO sites VALUES({},{},{})", quote(site), quote(kind), a as i32),
        None => format!("DELETE FROM sites WHERE site={} AND kind={}", quote(site), quote(kind)),
    });
}
// Every site with a choice of its own, and how many it has.
pub fn permitted() -> Vec<(String, usize)> {
    query("SELECT site,COUNT(*) FROM sites GROUP BY site ORDER BY site")
        .into_iter()
        .map(|r| (r[0].clone(), r[1].parse().unwrap_or(0)))
        .collect()
}
pub fn reset_site(site: Option<&str>) {
    query(&match site {
        Some(s) => format!("DELETE FROM sites WHERE site={}", quote(s)),
        None => "DELETE FROM sites".into(),
    });
}
pub fn number(name: &str) -> Option<i64> {
    let sql = format!("SELECT enabled FROM preferences WHERE name={}", quote(name));
    query(&sql).first()?[0].parse().ok()
}
pub fn put(name: &str, n: i64) {
    query(&format!("INSERT OR REPLACE INTO preferences VALUES({},{n})", quote(name)));
}
pub fn flip(name: &str) {
    query(&format!(
        "INSERT OR REPLACE INTO preferences VALUES({},{})",
        quote(name),
        (!pref(name)) as i32
    ));
}
pub fn record(kind: &str, s: &str) {
    if private()
        || s.is_empty()
        || s.len() > 8192
        || (kind == "history" && (!pref("history") || !allowed(s)))
    {
        return;
    }
    let k = quote(kind);
    let cap = match kind {
        "history" => 3000,
        "bookmarks" => 20_000,
        _ => 1000,
    };
    let v = quote(s);
    let old = format!("FROM library WHERE kind={k} AND value={v}");
    query(&format!("INSERT OR REPLACE INTO library(kind,value,title,visits) VALUES({k},{v},(SELECT title {old}),1+COALESCE((SELECT visits {old}),0)); DELETE FROM library WHERE kind={k} AND id<=(SELECT id FROM library WHERE kind={k} ORDER BY id DESC LIMIT 1 OFFSET {cap});"));
}
// Only for pages that are saved anyway, so the title goes when the entry goes.
pub fn title(url: &str, title: &str) {
    let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
    if !private() && !title.trim().is_empty() {
        query(&format!(
            "UPDATE library SET title={} WHERE value={} AND kind IN('history','bookmarks')",
            quote(title.trim()),
            quote(url)
        ));
    }
}
// Saved pages with the first typed word in the address or the title. The latest come first.
pub fn matching(typed: &str) -> Vec<suggest::Found> {
    let Some(word) = typed.split_whitespace().next().filter(|_| !private()) else {
        return vec![];
    };
    let word = word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let like = quote(&format!("%{word}%"));
    query(&format!(
        "SELECT id,value,title,COALESCE(visits,1),kind FROM library WHERE kind IN('history','bookmarks') AND (value LIKE {like} ESCAPE '\\' OR title LIKE {like} ESCAPE '\\') ORDER BY id DESC LIMIT 500"
    ))
    .into_iter()
    .map(|r| suggest::Found {
        bookmark: r[4] == "bookmarks",
        // The × is for history. A bookmark has its own page.
        id: if r[4] == "history" { r[0].parse().unwrap_or(0) } else { 0 },
        visits: r[3].parse().unwrap_or(1),
        url: r[1].clone(),
        title: r[2].clone(),
    })
    .collect()
}
// Opens the file of another browser. Only for a copy.
pub fn reading(file: &std::path::Path, work: impl FnOnce(&dyn Fn(&str) -> Vec<Vec<String>>)) {
    let Ok(name) = CString::new(file.to_string_lossy().as_bytes()) else { return };
    let mut p = null_mut();
    let ok = unsafe { sqlite3_open(name.as_ptr(), &mut p) } == 0;
    let db = Db(p);
    if ok {
        work(&|sql| db.run(sql));
    }
}
// Adds pages from another browser and returns how many were new. Lists show the highest
// number first, so everything gets a new number in the order of its time.
pub fn import(kind: &str, items: &[import::Item], limit: usize) -> usize {
    if private() {
        return 0;
    }
    let k = quote(kind);
    let count = || query(&format!("SELECT COUNT(*) FROM library WHERE kind={k}"))
        .first()
        .and_then(|r| r[0].parse::<usize>().ok())
        .unwrap_or(0);
    let before = count();
    let mut sql = String::from("BEGIN IMMEDIATE; CREATE TEMP TABLE mix(value TEXT PRIMARY KEY, added INTEGER, title TEXT, visits INTEGER);");
    sql += &format!("INSERT INTO mix SELECT value,added,title,visits FROM library WHERE kind={k} ORDER BY id;");
    for (url, title, visits, added) in items {
        if url.len() > 8192 {
            continue;
        }
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        let title = if title.trim().is_empty() { "NULL".into() } else { quote(title.trim()) };
        let url = quote(url);
        sql += &format!("INSERT OR IGNORE INTO mix VALUES({url},{added},{title},{visits});UPDATE mix SET title=COALESCE(title,{title}),visits=MAX(COALESCE(visits,1),{visits}) WHERE value={url};");
    }
    let limit = if kind == "history" { limit } else { 20_000 };
    sql += &format!("DELETE FROM library WHERE kind={k}; INSERT INTO library(kind,value,added,title,visits) SELECT {k},value,added,title,visits FROM (SELECT rowid AS n,* FROM mix ORDER BY added DESC,n DESC LIMIT {limit}) ORDER BY added,n; DROP TABLE mix; COMMIT;");
    query(&sql);
    // Leaves nothing half done if a step failed.
    query("ROLLBACK;");
    count().saturating_sub(before)
}
pub fn rows(kind: &str) -> Rows {
    if private() {
        return vec![];
    }
    let mut rows = query(&format!(
        "SELECT id,value,added,title FROM library WHERE kind={} ORDER BY id DESC",
        quote(kind)
    ));
    for r in &mut rows {
        r[2] = r[2].parse().ok().and_then(local).unwrap_or_default();
    }
    rows
}
// The database that comes with Windows cannot give the local time, so Windows itself does.
fn local(seconds: u64) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let ticks = seconds.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let (mut utc, mut t): (SYSTEMTIME, SYSTEMTIME) = std::mem::zeroed();
        (FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut t) != 0)
            .then(|| {
                format!(
                    "{}-{:02}-{:02} {:02}:{:02}",
                    t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
                )
            })
    }
}
pub fn contains(kind: &str, url: &str) -> bool {
    !query(&format!(
        "SELECT id FROM library WHERE kind={} AND value={}",
        quote(kind),
        quote(url)
    ))
    .is_empty()
}
pub fn bookmark(url: &str) {
    if !allowed(url) || private() {
        return;
    }
    if contains("bookmarks", url) {
        query(&format!(
            "DELETE FROM library WHERE kind='bookmarks' AND value={}",
            quote(url)
        ));
    } else {
        record("bookmarks", url)
    }
}
pub fn forget(kind: &str, value: &str) {
    if !private() && !value.is_empty() {
        query(&format!(
            "DELETE FROM library WHERE kind={} AND value={}",
            quote(kind),
            quote(value)
        ));
    }
}
pub fn remove(id: i64) {
    query(&format!("DELETE FROM library WHERE id={id}"));
}
pub fn set(name: &str, on: bool) {
    query(&format!(
        "INSERT OR REPLACE INTO preferences VALUES({},{})",
        quote(name),
        on as i32
    ));
}
pub fn since(kind: &str, from: u64) -> Vec<String> {
    if private() {
        return vec![];
    }
    let kind = quote(kind);
    query(&format!(
        "SELECT value FROM library WHERE kind={kind} AND added>={from} ORDER BY id DESC"
    ))
    .into_iter()
    .map(|r| r[0].clone())
    .collect()
}
pub fn clear_since(kind: &str, from: u64) {
    query(&format!(
        "DELETE FROM library WHERE kind={} AND added>={from}; PRAGMA wal_checkpoint(TRUNCATE);",
        quote(kind)
    ));
}
pub fn clear(kind: &str) {
    query(&format!(
        "DELETE FROM library WHERE kind={}; PRAGMA wal_checkpoint(TRUNCATE);",
        quote(kind)
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_readable() {
        // Noon in London, so the day is the same in nearly every time zone.
        let date = local(1_797_940_800).unwrap();
        assert!(date.starts_with("2026-12-2") && date.len() == 16, "{date}");
        record("bookmarks", "https://dates.example/");
        let row = &rows("bookmarks")[0];
        assert_eq!(row[2].len(), 16, "{row:?}");
        bookmark("https://dates.example/");
    }
    #[test]
    fn sessions_keep_groups() {
        set("restore", true);
        let group = Group { id: 3, name: "Bob's".into(), color: 5, folded: true };
        let tab = |u: &str, pinned, g| (format!("https://{u}.example/"), format!("{u}'s"), pinned, g);
        // The same address twice stays twice.
        let saved = Session {
            tabs: vec![tab("a", true, 0), tab("b", false, 3), tab("b", false, 3), tab("c", false, 0)],
            groups: vec![group],
            at: 3,
        };
        save_session(saved.clone());
        assert_eq!(stored_session(), saved);
        forget_session();
        assert!(stored_session().tabs.is_empty());
        set("restore", false);
    }
    #[test]
    fn clears_by_time() {
        for (url, age) in [("https://old.example/", 7200), ("https://new.example/", 60)] {
            query(&format!(
                "INSERT INTO library(kind,value,added) VALUES('visits','{url}',strftime('%s','now')-{age})"
            ));
        }
        let hour = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() - 3600;
        assert_eq!(since("visits", hour), ["https://new.example/"]);
        clear_since("visits", hour);
        assert_eq!(since("visits", 0), ["https://old.example/"]);
        clear_since("visits", 0);
        assert!(since("visits", 0).is_empty());
    }
    #[test]
    fn private_windows_inherit_settings() {
        let file = std::env::temp_dir().join(format!("vz-prefs-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let schema = "CREATE TABLE preferences (name TEXT PRIMARY KEY, enabled INTEGER NOT NULL);";
        let open = |name: &str| {
            let mut p = null_mut();
            let name = CString::new(name).unwrap();
            assert_eq!(unsafe { sqlite3_open(name.as_ptr(), &mut p) }, 0);
            Db(p)
        };
        let saved = open(&file.to_string_lossy());
        saved.run(schema);
        saved.run("INSERT INTO preferences VALUES('duck',1),('palette',7);");
        let memory = open(":memory:");
        memory.run(schema);
        memory.inherit(&file);
        memory.run("UPDATE preferences SET enabled=0 WHERE name='duck'");
        let query = "SELECT enabled FROM preferences ORDER BY name";
        assert_eq!(memory.run(query), [["0"], ["7"]]);
        assert_eq!(saved.run(query), [["1"], ["7"]]);
        drop((saved, memory));
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn items() {
        let url = "https://example.org/o'hara";
        record("history", url);
        record("history", url);
        assert_eq!(rows("history").len(), 1);
        title(url, "O'Hara\n ");
        record("history", url);
        let found = matching("hara");
        assert_eq!((found[0].title.as_str(), found[0].visits), ("O'Hara", 3));
        assert!(matching("h%a").is_empty() && matching("o'h").len() == 1);
        bookmark(url);
        clear("history");
        assert!(contains("bookmarks", url));
        bookmark(url);
        assert!(!contains("bookmarks", url));
        flip("history");
        record("history", url);
        assert!(rows("history").is_empty());
        flip("history");
    }
}
pub fn theme() -> usize {
    query("SELECT enabled FROM preferences WHERE name='palette'")
        .first()
        .and_then(|v| v[0].parse().ok())
        .unwrap_or(0)
        .min(11)
}
pub fn set_theme(i: usize) {
    query(&format!(
        "INSERT OR REPLACE INTO preferences VALUES('palette',{})",
        i.min(11)
    ));
}
pub fn save_session(s: Session) {
    if private() || !pref("restore") {
        return;
    }
    // A second window that stayed empty does not replace the tabs of the first.
    if s.tabs.is_empty() && std::env::args_os().len() > 1 {
        return;
    }
    let mut sql = String::from("BEGIN IMMEDIATE; DELETE FROM library WHERE kind='session'; DELETE FROM tabs; DELETE FROM groups;");
    // The tab in front is always among those that are kept.
    let from = s.at.saturating_sub(199);
    for (i, (url, title, pinned, group)) in s.tabs.iter().enumerate().skip(from).take(200) {
        if allowed(url) {
            let (url, title, front) = (quote(url), quote(title), i == s.at);
            sql += &format!("INSERT INTO tabs VALUES({i},{url},{title},{},{group},{});", *pinned as i32, front as i32);
        }
    }
    for g in &s.groups {
        sql += &format!("INSERT INTO groups VALUES({},{},{},{});", g.id, quote(&g.name), g.color, g.folded as i32);
    }
    query(&(sql + "COMMIT;"));
}
pub fn forget_session() {
    query("DELETE FROM library WHERE kind='session'; DELETE FROM tabs; DELETE FROM groups; PRAGMA wal_checkpoint(TRUNCATE);");
}
pub fn session() -> Session {
    if private() || !pref("restore") || std::env::args_os().len() > 1 {
        return Session::default();
    }
    stored_session()
}
fn stored_session() -> Session {
    let mut s = Session::default();
    for r in query("SELECT url,title,pinned,grp,front FROM tabs ORDER BY n") {
        if allowed(&r[0]) {
            if r[4] == "1" {
                s.at = s.tabs.len();
            }
            s.tabs.push((r[0].clone(), r[1].clone(), r[2] == "1", r[3].parse().unwrap_or(0)));
        }
    }
    for r in query("SELECT id,name,color,folded FROM groups") {
        s.groups.push(Group {
            id: r[0].parse().unwrap_or(0),
            name: r[1].clone(),
            color: r[2].parse().unwrap_or(0),
            folded: r[3] == "1",
        });
    }
    if s.tabs.is_empty() {
        // Older versions saved only addresses.
        s.tabs = rows("session")
            .into_iter()
            .filter(|r| allowed(&r[1]))
            .map(|r| (r[1].clone(), String::new(), false, 0))
            .collect();
    }
    s
}

