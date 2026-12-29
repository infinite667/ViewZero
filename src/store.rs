// Use Windows' SQLite for atomic updates and safe sharing across browser windows.
use super::*;
// What says something about the person is encrypted: addresses, titles, files, sites and names
// of groups. Dates, counts and settings are not.
use std::ffi::{c_char, c_void, CStr, CString};
use zeroize::Zeroizing;
type Ptr = *mut c_void;
type Callback = unsafe extern "C" fn(Ptr, i32, *mut *mut c_char, *mut *mut c_char) -> i32;
#[link(name = "winsqlite3")]
extern "C" {
    fn sqlite3_open(name: *const c_char, db: *mut Ptr) -> i32;
    fn sqlite3_exec(db: Ptr, sql: *const c_char, cb: Option<Callback>, ctx: Ptr, err: Ptr) -> i32;
    fn sqlite3_close(db: Ptr) -> i32;
    fn sqlite3_open_v2(name: *const c_char, db: *mut Ptr, flags: i32, vfs: *const c_char) -> i32;
    fn sqlite3_create_function(db: Ptr, name: *const c_char, args: i32, kind: i32, app: Ptr, f: Option<Function>, step: Option<Function>, end: Option<unsafe extern "C" fn(Ptr)>) -> i32;
    fn sqlite3_value_type(v: Ptr) -> i32;
    fn sqlite3_value_blob(v: Ptr) -> *const u8;
    fn sqlite3_value_text(v: Ptr) -> *const u8;
    fn sqlite3_value_bytes(v: Ptr) -> i32;
    fn sqlite3_result_blob(ctx: Ptr, data: *const u8, n: i32, free: isize);
    fn sqlite3_result_text(ctx: Ptr, data: *const u8, n: i32, free: isize);
    fn sqlite3_result_value(ctx: Ptr, v: Ptr);
    fn sqlite3_result_null(ctx: Ptr);
}
type Function = unsafe extern "C" fn(Ptr, i32, *mut Ptr);
// SQLite makes its own copy of a result.
const COPY: isize = -1;
const BLOB: i32 = 4;
const TEXT: i32 = 3;
thread_local! {
    static KEY: RefCell<Option<cipher::Key>> = const { RefCell::new(None) };
    // Windows refused to open the key, because another account or PC made it.
    static LOST: Cell<bool> = const { Cell::new(false) };
}
// Text from before 0.4.6 passes through dec() as it is. Encrypted values are always blobs.
unsafe extern "C" fn dec(ctx: Ptr, _: i32, args: *mut Ptr) {
    let v = *args;
    if sqlite3_value_type(v) != BLOB {
        return sqlite3_result_value(ctx, v);
    }
    let (data, n) = (sqlite3_value_blob(v), sqlite3_value_bytes(v));
    let text = KEY.with_borrow(|k| {
        if data.is_null() { None } else { cipher::unseal(k.as_ref()?, b"", std::slice::from_raw_parts(data, n as usize)) }
    });
    match text {
        Some(t) => sqlite3_result_text(ctx, t.as_ptr(), t.len() as i32, COPY),
        None => sqlite3_result_null(ctx),
    }
}
unsafe extern "C" fn enc(ctx: Ptr, _: i32, args: *mut Ptr) {
    let v = *args;
    if sqlite3_value_type(v) != TEXT {
        return sqlite3_result_value(ctx, v);
    }
    let (data, n) = (sqlite3_value_text(v), sqlite3_value_bytes(v));
    let text = std::slice::from_raw_parts(data, n as usize);
    match KEY.with_borrow(|k| cipher::seal_same(k.as_ref()?, text)) {
        Some(b) => sqlite3_result_blob(ctx, b.as_ptr(), b.len() as i32, COPY),
        None => sqlite3_result_null(ctx),
    }
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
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
            profiles::folder().join("browser.db").to_string_lossy().into_owned()
        };
        Self::at(path)
    }
    fn at(path: String) -> Self {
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
        for (name, f) in [(c"dec", dec as Function), (c"enc", enc as Function)] {
            unsafe { sqlite3_create_function(p, name.as_ptr(), 1, 1, null_mut(), Some(f), None, None) };
        }
        db.run("PRAGMA busy_timeout=350; PRAGMA temp_store=MEMORY; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;
        CREATE TABLE IF NOT EXISTS library (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, value TEXT NOT NULL, added INTEGER DEFAULT (strftime('%s','now')), UNIQUE(kind,value));
        CREATE TABLE IF NOT EXISTS preferences (name TEXT PRIMARY KEY, enabled INTEGER NOT NULL);");
        db.run("CREATE TABLE IF NOT EXISTS sites (site TEXT NOT NULL, kind TEXT NOT NULL, allow INTEGER NOT NULL, PRIMARY KEY(site,kind));");
        db.run("CREATE TABLE IF NOT EXISTS tabs (n INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT, pinned INTEGER, grp INTEGER, front INTEGER); CREATE TABLE IF NOT EXISTS groups (id INTEGER PRIMARY KEY, name TEXT, color INTEGER, folded INTEGER);");
        // Older versions did not keep these. They fail when they are there already.
        db.run("ALTER TABLE library ADD COLUMN title TEXT;");
        db.run("ALTER TABLE library ADD COLUMN visits INTEGER;");
        // Site icons of bookmarks, encrypted as the rest.
        db.run("CREATE TABLE IF NOT EXISTS icons (site BLOB PRIMARY KEY, data BLOB NOT NULL);");
        db.run("CREATE TABLE IF NOT EXISTS keyring (id INTEGER PRIMARY KEY CHECK(id=1), key BLOB NOT NULL);");
        if private() && !cfg!(test) {
            if !guest() {
                db.inherit(&profiles::folder().join("browser.db"));
            }
        } else if db.run("PRAGMA user_version").first().is_some_and(|r| r[0] == "0") {
            db.encrypt_all();
        }
        db
    }
    // Opens the key of this file, or makes it. Windows keeps it for this account only.
    fn unlock(&self) -> bool {
        if KEY.with_borrow(|k| k.is_some()) {
            return true;
        }
        if LOST.get() {
            return false;
        }
        let read = || self.run("SELECT hex(key) FROM keyring").first().map(|r| r[0].clone());
        let saved = read().or_else(|| {
            let new = Zeroizing::new(cipher::random::<32>());
            let safe = cipher::account(&new[..], true)?;
            // Another window may be first. Then its key counts.
            self.run(&format!("INSERT OR IGNORE INTO keyring VALUES(1,X'{}')", hex(&safe)));
            read()
        });
        // A database that is busy may answer next time.
        let Some(saved) = saved else { return false };
        let key = unhex(&saved).and_then(|b| cipher::account(&b, false)).and_then(|k| Some(Zeroizing::new(k[..].try_into().ok()?)));
        LOST.set(key.is_none());
        KEY.set(key);
        !LOST.get()
    }
    // Versions before 0.4.6 kept everything as plain text.
    fn encrypt_all(&self) {
        if !self.unlock() {
            return;
        }
        // Either everything changes or nothing. The first line proves that all of it can be read back.
        let same = |table: &str, column: &str| format!("SELECT COUNT(*) FROM {table} WHERE dec(enc({column})) IS NOT {column};");
        let parts = [("library", "value"), ("library", "title"), ("sites", "site"), ("tabs", "url"), ("tabs", "title"), ("groups", "name")];
        if !self.exec("BEGIN IMMEDIATE") {
            return;
        }
        let ok = parts.iter().all(|(t, c)| self.run(&same(t, c)).first().is_some_and(|r| r[0] == "0"))
            && parts.iter().all(|(t, c)| self.exec(&format!("UPDATE {t} SET {c}=enc({c}) WHERE typeof({c})='text'")))
            && self.exec("PRAGMA user_version=1")
            && self.exec("COMMIT");
        if ok {
            // Nothing of the old text stays in the free parts of the files.
            self.run("PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
        } else {
            self.run("ROLLBACK");
        }
    }
    fn exec(&self, sql: &str) -> bool {
        let Ok(sql) = CString::new(sql) else { return false };
        !self.0.is_null() && unsafe { sqlite3_exec(self.0, sql.as_ptr(), None, null_mut(), null_mut()) } == 0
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
    DB.with(|db| {
        if sql.contains("dec(") {
            db.unlock();
        }
        db.run(sql)
    })
}
// The key of this profile from its file. Private windows need it too, and their own lists have
// another one.
pub fn file_key() -> Option<cipher::Key> {
    let path = CString::new(profiles::folder().join("browser.db").to_string_lossy().as_bytes()).ok()?;
    let mut p = null_mut();
    let ok = unsafe { sqlite3_open_v2(path.as_ptr(), &mut p, 1, null()) } == 0;
    let db = Db(p);
    db.run("PRAGMA busy_timeout=350");
    let saved = db.run("SELECT hex(key) FROM keyring").first().filter(|_| ok)?[0].clone();
    unhex(&saved).and_then(|b| Some(Zeroizing::new(cipher::account(&b, false)?[..].try_into().ok()?)))
}
fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}
// The encrypted form of a text, for a statement. Without the key it matches nothing, and
// nothing can be saved.
fn hide(s: &str) -> String {
    DB.with(|db| db.unlock());
    match KEY.with_borrow(|k| cipher::seal_same(k.as_ref()?, s.as_bytes())) {
        Some(b) => format!("X'{}'", hex(&b)),
        None => "NULL".into(),
    }
}
// The lists are there, but this Windows account cannot open them.
pub fn lost() -> bool {
    !private() && !DB.with(|db| db.unlock()) && LOST.get()
}
// Gives up what cannot be read, so that new things can be saved.
pub fn start_over() {
    query("BEGIN IMMEDIATE; DELETE FROM library; DELETE FROM icons; DELETE FROM sites; DELETE FROM tabs; DELETE FROM groups; DELETE FROM keyring; COMMIT; PRAGMA wal_checkpoint(TRUNCATE);");
    LOST.set(false);
    KEY.take();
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
                | "fingers"
                | "sleep"
                | "history"
                | "shortcuts"
                | "marks_bar"
                | "youtube"
                | "wallpaper"
                | "confirm"
                | "ask"
                | "secure"
                | "unload"
                | "suggest"
                | "passwords"
                | "recommend"
                | "translate"
        ),
        |r| r[0] == "1",
    )
}
pub fn permission(site: &str, kind: &str) -> Option<i32> {
    let sql = format!("SELECT allow FROM sites WHERE site={} AND kind={}", hide(site), quote(kind));
    query(&sql).first()?[0].parse().ok()
}
pub fn permit(site: &str, kind: &str, allow: Option<bool>) {
    query(&match allow {
        Some(a) => format!("INSERT OR REPLACE INTO sites VALUES({},{},{})", hide(site), quote(kind), a as i32),
        None => format!("DELETE FROM sites WHERE site={} AND kind={}", hide(site), quote(kind)),
    });
}
// Every site with a choice of its own, and how many it has.
pub fn permitted() -> Vec<(String, usize)> {
    query("SELECT dec(site),COUNT(*) FROM sites WHERE dec(site)!='' GROUP BY site ORDER BY 1")
        .into_iter()
        .map(|r| (r[0].clone(), r[1].parse().unwrap_or(0)))
        .collect()
}
pub fn reset_site(site: Option<&str>) {
    query(&match site {
        Some(s) => format!("DELETE FROM sites WHERE site={}", hide(s)),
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
    let v = hide(s);
    let old = format!("FROM library WHERE kind={k} AND value={v}");
    query(&format!("INSERT OR REPLACE INTO library(kind,value,title,visits) VALUES({k},{v},(SELECT title {old}),1+COALESCE((SELECT visits {old}),0)); DELETE FROM library WHERE kind={k} AND id<=(SELECT id FROM library WHERE kind={k} ORDER BY id DESC LIMIT 1 OFFSET {cap});"));
}
// Only for pages that are saved anyway, so the title goes when the entry goes.
pub fn title(url: &str, title: &str) {
    let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
    if !private() && !title.trim().is_empty() {
        query(&format!(
            "UPDATE library SET title={} WHERE value={} AND kind IN('history','bookmarks')",
            hide(title.trim()),
            hide(url)
        ));
    }
}
// Saved pages with the first typed word in the address or the title. The latest come first.
pub fn matching(typed: &str) -> Vec<crate::matching::Found> {
    let Some(word) = typed.split_whitespace().next().filter(|_| !private()) else {
        return vec![];
    };
    let word = word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let like = quote(&format!("%{word}%"));
    query(&format!(
        "SELECT id,dec(value),dec(title),COALESCE(visits,1),kind FROM library WHERE kind IN('history','bookmarks') AND (dec(value) LIKE {like} ESCAPE '\\' OR dec(title) LIKE {like} ESCAPE '\\') ORDER BY id DESC LIMIT 500"
    ))
    .into_iter()
    .map(|r| crate::matching::Found {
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
        let title = if title.trim().is_empty() { "NULL".into() } else { hide(title.trim()) };
        let url = hide(url);
        sql += &format!("INSERT OR IGNORE INTO mix VALUES({url},{added},{title},{visits});UPDATE mix SET title=COALESCE(title,{title}),visits=MAX(COALESCE(visits,1),{visits}) WHERE value={url};");
    }
    let limit = if kind == "history" { limit } else { 20_000 };
    sql += &format!("DELETE FROM library WHERE kind={k}; INSERT INTO library(kind,value,added,title,visits) SELECT {k},value,added,title,visits FROM (SELECT rowid AS n,* FROM mix ORDER BY added DESC,n DESC LIMIT {limit}) ORDER BY added,n; DROP TABLE mix; COMMIT;");
    query(&sql);
    // Leaves nothing half done if a step failed.
    query("ROLLBACK;");
    count().saturating_sub(before)
}
// The sites with a saved password, so that a sign-in page can offer to unlock the Vault. Only
// their addresses are here, encrypted like the history.
pub fn set_logins(sites: &[String]) {
    if private() || !DB.with(|db| db.unlock()) {
        return;
    }
    let mut sql = String::from("BEGIN IMMEDIATE; DELETE FROM library WHERE kind='logins';");
    for s in sites {
        sql += &format!("INSERT OR IGNORE INTO library(kind,value) VALUES('logins',{});", hide(s));
    }
    query(&(sql + "COMMIT;"));
}
pub fn rows(kind: &str) -> Rows {
    if private() {
        return vec![];
    }
    let mut rows = query(&format!(
        "SELECT id,dec(value),added,dec(title) FROM library WHERE kind={} AND dec(value)!='' ORDER BY id DESC",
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
        hide(url)
    ))
    .is_empty()
}
pub fn bookmark(url: &str) {
    if !opens(url) || private() {
        return;
    }
    if contains("bookmarks", url) {
        query(&format!(
            "DELETE FROM library WHERE kind='bookmarks' AND value={}",
            hide(url)
        ));
    } else {
        record("bookmarks", url)
    }
}
// The first bookmarks with their titles, in the order of the bookmarks bar.
pub fn first_marks(most: usize) -> Vec<(String, String)> {
    if private() {
        return vec![];
    }
    query(&format!("SELECT dec(value),dec(title) FROM library WHERE kind='bookmarks' ORDER BY id LIMIT {most}"))
        .into_iter()
        .filter(|r| !r[0].is_empty())
        .map(|r| (r[0].clone(), r[1].clone()))
        .collect()
}
// Moves a bookmark to the beginning. The lowest number comes first.
pub fn first(url: &str) {
    query(&format!("UPDATE library SET id=(SELECT MIN(id)-1 FROM library) WHERE kind='bookmarks' AND value={}", hide(url)));
}
// The most bytes of an icon that is kept.
pub const ICON: usize = 65536;
pub fn keep_icon(host: &str, png: &[u8]) -> bool {
    if private() || png.is_empty() || png.len() >= ICON || icon(host).is_some_and(|old| old == png) {
        return false;
    }
    DB.with(|db| db.unlock());
    let Some(data) = KEY.with_borrow(|k| cipher::seal_same(k.as_ref()?, png)) else { return false };
    query(&format!("INSERT OR REPLACE INTO icons VALUES({},X'{}')", hide(host), hex(&data)));
    true
}
pub fn icon(host: &str) -> Option<Vec<u8>> {
    let saved = query(&format!("SELECT hex(data) FROM icons WHERE site={}", hide(host))).first()?[0].clone();
    KEY.with_borrow(|k| cipher::unseal(k.as_ref()?, b"", &unhex(&saved)?).map(|d| d.to_vec()))
}
// Deletes the icons of sites that have no bookmark any more.
pub fn tidy_icons() {
    let icons = query("SELECT dec(site),hex(site) FROM icons");
    if private() || icons.is_empty() {
        return;
    }
    let hosts: std::collections::HashSet<_> = query("SELECT dec(value) FROM library WHERE kind='bookmarks'").iter().map(|r| crate::shield::hostname(&r[0])).collect();
    for r in icons.iter().filter(|r| !hosts.contains(&r[0])) {
        query(&format!("DELETE FROM icons WHERE site=X'{}'", r[1]));
    }
}
pub fn forget(kind: &str, value: &str) {
    if !private() && !value.is_empty() {
        query(&format!(
            "DELETE FROM library WHERE kind={} AND value={}",
            quote(kind),
            hide(value)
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
        "SELECT dec(value) FROM library WHERE kind={kind} AND added>={from} AND dec(value)!='' ORDER BY id DESC"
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
    fn encrypts_what_older_versions_saved() {
        let folder = std::env::temp_dir().join(format!("vz-old-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("browser.db").to_string_lossy().into_owned();
        let mut p = null_mut();
        assert_eq!(unsafe { sqlite3_open(CString::new(path.clone()).unwrap().as_ptr(), &mut p) }, 0);
        let old = Db(p);
        // The tables of 0.4.5.
        old.run("PRAGMA journal_mode=WAL; CREATE TABLE library (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, value TEXT NOT NULL, added INTEGER DEFAULT (strftime('%s','now')), title TEXT, visits INTEGER, UNIQUE(kind,value));
        CREATE TABLE preferences (name TEXT PRIMARY KEY, enabled INTEGER NOT NULL);
        CREATE TABLE sites (site TEXT NOT NULL, kind TEXT NOT NULL, allow INTEGER NOT NULL, PRIMARY KEY(site,kind));
        CREATE TABLE tabs (n INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT, pinned INTEGER, grp INTEGER, front INTEGER);
        CREATE TABLE groups (id INTEGER PRIMARY KEY, name TEXT, color INTEGER, folded INTEGER);
        INSERT INTO library(kind,value,title,visits,added) VALUES('history','https://secret.example/o''x','Bücher ☕',4,7),('bookmarks','https://secret.example/o''x',NULL,1,8),('downloads','C:\\secret\\file.zip',NULL,1,9);
        INSERT INTO preferences VALUES('duck',1);
        INSERT INTO sites VALUES('https://secret.example','camera',1);
        INSERT INTO tabs VALUES(0,'https://secret.example/tab','Secret tab',0,3,1);
        INSERT INTO groups VALUES(3,'Secret group',5,0);");
        const ALL: &str = "SELECT id,kind,dec(value),added,dec(title),visits FROM library ORDER BY id";
        let before = old.run("SELECT id,kind,value,added,title,visits FROM library ORDER BY id");
        assert_eq!(before.len(), 3);
        drop(old);
        KEY.take();
        let db = Db::at(path.clone());
        assert_eq!(db.run(ALL), before);
        assert_eq!(db.run("SELECT dec(site),kind,allow FROM sites"), [["https://secret.example", "camera", "1"]]);
        assert_eq!(db.run("SELECT dec(url),dec(title) FROM tabs"), [["https://secret.example/tab", "Secret tab"]]);
        assert_eq!(db.run("SELECT dec(name),color FROM groups"), [["Secret group", "5"]]);
        assert_eq!(db.run("SELECT enabled FROM preferences WHERE name='duck'"), [["1"]]);
        assert_eq!(db.run("PRAGMA integrity_check"), [["ok"]]);
        drop(db);
        for f in std::fs::read_dir(&folder).unwrap() {
            let raw = std::fs::read(f.unwrap().path()).unwrap();
            for word in ["secret", "Secret", "cher"] {
                assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
            }
        }
        // The next start opens the same key again.
        KEY.take();
        let db = Db::at(path.clone());
        assert!(db.unlock());
        assert_eq!(db.run(ALL), before);
        // With the key of another account nothing opens, and nothing is lost.
        db.run("UPDATE keyring SET key=X'0102'");
        KEY.take();
        assert!(!db.unlock() && LOST.get());
        assert_eq!(db.run(ALL)[0][2], "");
        drop(db);
        KEY.take();
        LOST.set(false);
        let db = Db::at(path);
        assert_eq!(db.run("SELECT COUNT(*) FROM library"), [["3"]]);
        LOST.set(false);
        drop(db);
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn finds_quickly() {
        let begin = std::time::Instant::now();
        query("BEGIN");
        for i in 0..3000 {
            let v = hide(&format!("https://example.org/page/{i}/with-a-usual-length"));
            query(&format!("INSERT INTO library(kind,value,title) VALUES('bookmarks',{v},{v})"));
        }
        query("COMMIT");
        println!("3000 saved in {:?}", begin.elapsed());
        let begin = std::time::Instant::now();
        assert!(matching("nothing-like-this").is_empty());
        println!("3000 searched in {:?}", begin.elapsed());
        assert_eq!(matching("page/2999/")[0].url, "https://example.org/page/2999/with-a-usual-length");
        clear("bookmarks");
    }
    #[test]
    fn dates_are_readable() {
        // Noon in London, so the day is the same in nearly every time zone.
        let date = local(1_797_940_800).unwrap();
        assert!(date.starts_with("2026-12-2") && date.len() == 16, "{date}");
        record("bookmarks", "https://dates.example/");
        record("bookmarks", "https://second.example/");
        assert_eq!(first_marks(9).iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["https://dates.example/", "https://second.example/"]);
        first("https://second.example/");
        assert_eq!(first_marks(1)[0].0, "https://second.example/");
        assert!(keep_icon("second.example", b"picture") && keep_icon("gone.example", b"old"));
        assert_eq!(query("SELECT 1 FROM icons WHERE CAST(data AS TEXT) LIKE '%picture%'").len(), 0);
        tidy_icons();
        assert_eq!((icon("second.example").as_deref(), icon("gone.example")), (Some(&b"picture"[..]), None));
        forget("bookmarks", "https://second.example/");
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
        // A new profile begins with its own colour.
        .or_else(|| profiles::current().filter(|p| p.id != 0).map(|p| p.color))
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
    if s.tabs.is_empty() && !profiles::first() || !DB.with(|db| db.unlock()) {
        return;
    }
    let mut sql = String::from("BEGIN IMMEDIATE; DELETE FROM library WHERE kind='session'; DELETE FROM tabs; DELETE FROM groups;");
    // The tab in front is always among those that are kept.
    let from = s.at.saturating_sub(199);
    for (i, (url, title, pinned, group)) in s.tabs.iter().enumerate().skip(from).take(200) {
        if opens(url) {
            let (url, title, front) = (hide(url), hide(title), i == s.at);
            sql += &format!("INSERT INTO tabs VALUES({i},{url},{title},{},{group},{});", *pinned as i32, front as i32);
        }
    }
    for g in &s.groups {
        sql += &format!("INSERT INTO groups VALUES({},{},{},{});", g.id, hide(&g.name), g.color, g.folded as i32);
    }
    query(&(sql + "COMMIT;"));
}
pub fn forget_session() {
    query("DELETE FROM library WHERE kind='session'; DELETE FROM tabs; DELETE FROM groups; PRAGMA wal_checkpoint(TRUNCATE);");
}
pub fn session() -> Session {
    if private() || !pref("restore") || !profiles::first() {
        return Session::default();
    }
    stored_session()
}
fn stored_session() -> Session {
    let mut s = Session::default();
    for r in query("SELECT dec(url),dec(title),pinned,grp,front FROM tabs ORDER BY n") {
        if opens(&r[0]) {
            if r[4] == "1" {
                s.at = s.tabs.len();
            }
            s.tabs.push((r[0].clone(), r[1].clone(), r[2] == "1", r[3].parse().unwrap_or(0)));
        }
    }
    for r in query("SELECT id,dec(name),color,folded FROM groups") {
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

