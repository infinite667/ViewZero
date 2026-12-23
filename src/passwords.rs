// The Passwords page, the list behind the key in the address bar, and the question after a
// sign-in. The vault itself is in vault.rs.
use super::*;
use crate::platform::{
    login,
    vault::{self, Entry, Fault, Vault},
};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroize;
pub const DONE: u32 = WM_APP + 20;
const IDLE: u32 = 10 * 60 * 1000;
const LEAST: usize = 10;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    None,
    Add,
    Edit(u64),
    Master,
    Backup,
}
#[derive(Clone, PartialEq)]
pub enum Act {
    Create,
    Unlock,
    Lock,
    Form(Form),
    Keep,
    Show(u64),
    Copy(u64),
    Delete(u64),
    Fill(u64),
    Strong,
    Import,
    Restore,
    Save,
    Both,
    Later,
    Never,
    Manage,
}
struct State {
    vault: Option<Vault>,
    list: Vec<Entry>,
    busy: bool,
    note: String,
    form: Form,
    shown: Option<u64>,
    copied: u32,
    // The tab that the question after a sign-in belongs to.
    tab: u64,
    // The form that a saved login was offered for, by its tab, document and kind.
    offered: Option<(u64, String, u8)>,
    // Tabs where the person closed that offer, until they go to another site.
    quiet: Vec<(u64, String)>,
}
thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        vault: None, list: vec![], busy: false, note: String::new(), form: Form::None, shown: None, copied: 0, tab: 0, offered: None, quiet: vec![],
    }) };
}
enum Job {
    Opened(std::result::Result<(Vault, Vec<Entry>), Fault>),
    // The vault comes back after its master password changed.
    Changed(Vault, std::result::Result<(), Fault>),
    Saved(Vault, std::result::Result<(), Fault>),
}
fn say(s: &str) {
    STATE.with_borrow_mut(|t| t.note = s.into());
}
fn words(f: Fault) -> &'static str {
    match f {
        Fault::Wrong => "That master password is not right.",
        Fault::Account => "These passwords belong to another Windows account. Use a backup here.",
        Fault::Stale => "The master password changed in another window. Unlock again.",
        Fault::Disk => "The passwords could not be read or saved on this PC.",
    }
}
// Guests have no Vault.
pub fn exists() -> bool {
    !guest() && vault::file().exists()
}
// Someone who turned the question off can still fill in what is saved.
pub fn wanted() -> bool {
    !guest() && (store::pref("passwords") || exists())
}
pub fn unlocked() -> bool {
    STATE.with_borrow(|s| s.vault.is_some())
}
// The address without "www.", because both are the same site to the person.
fn plain(site: &str) -> String {
    site.replacen("://www.", "://", 1)
}
fn matching(site: &str) -> Vec<Entry> {
    let site = plain(site);
    let mut list: Vec<Entry> =
        STATE.with_borrow(|s| s.list.iter().filter(|e| plain(&e.site) == site).cloned().collect());
    list.sort_by_key(|e| std::cmp::Reverse(e.changed));
    list
}
// A form for a new password often has no name in it. One saved account is a safe guess.
fn name_of(t: &login::Typed) -> String {
    match &matching(&t.site)[..] {
        [one] if t.user.is_empty() => one.user.clone(),
        _ => t.user.clone(),
    }
}
// Shown in the address bar for a page with a sign-in form.
pub fn key() -> bool {
    if !wanted() {
        return false;
    }
    match login::front() {
        Some((_, 2)) => true,
        Some((_, 1)) => exists(),
        Some((site, _)) => unlocked() && !matching(&site).is_empty(),
        None => false,
    }
}
fn work(job: impl FnOnce() -> Job + Send + 'static) {
    STATE.with_borrow_mut(|s| {
        s.busy = true;
        s.note = "One moment…".into();
    });
    let window = hwnd() as usize;
    // Making a key takes about a second on purpose.
    std::thread::spawn(move || {
        let done = Box::into_raw(Box::new(job()));
        unsafe {
            if PostMessageW(window as HWND, DONE, 0, done as isize) == 0 {
                drop(Box::from_raw(done));
            }
        }
    });
}
pub unsafe fn finish(p: isize) {
    let job = *Box::from_raw(p as *mut Job);
    let mut opened = false;
    STATE.with_borrow_mut(|s| {
        s.busy = false;
        s.note.clear();
        match job {
            Job::Opened(Ok((v, l))) => {
                (s.vault, s.list, opened) = (Some(v), l, true);
                s.form = Form::None;
            }
            Job::Opened(Err(f)) => s.note = words(f).into(),
            Job::Changed(v, r) | Job::Saved(v, r) => {
                let backup = s.form == Form::Backup;
                s.vault = Some(v);
                match r {
                    Ok(()) => {
                        s.form = Form::None;
                        s.note = if backup {
                            "Backup saved. It opens with your master password."
                        } else {
                            "The master password is changed."
                        }
                        .into();
                    }
                    Err(f) => s.note = words(f).into(),
                }
            }
        }
    });
    let page = UI.with_borrow(|s| s.page);
    if opened && login::waiting().is_some() && matches!(page, Passwords | SaveLogin) {
        let known = login::waiting().is_some_and(|t| already(&t));
        let ask = login::waiting().is_some_and(|t| differs(&t));
        if page == Passwords {
            offer(0);
            return;
        } else if known {
            login::done();
            hide();
            site::tell("This password was already saved");
            layout();
            return;
        } else if !ask {
            save(false);
            return;
        }
        // Another password is saved, which only shows now. Ask before it changes.
    }
    if opened {
        index();
        if page == SignIn && login::entrance().is_none_or(|e| matching(&e.0).is_empty()) {
            hide();
            site::tell("Nothing is saved for this site");
        }
    }
    layout();
    reload();
}
fn index() {
    let mut sites = STATE.with_borrow(|s| s.list.iter().map(|e| plain(&e.site)).collect::<Vec<_>>());
    sites.sort();
    sites.dedup();
    store::set_logins(&sites);
}
// Builds the text fields that the current state needs.
pub fn reload() {
    let page = UI.with_borrow(|s| s.page);
    if !matches!(page, Passwords | Logins | SaveLogin | SignIn) {
        return;
    }
    drop_fields();
    let (open, busy, form) = STATE.with_borrow(|s| (s.vault.is_some(), s.busy, s.form));
    unsafe {
        if !open || busy {
            if !busy {
                let new = !exists();
                if !new || page == Passwords {
                    add_field("", true, 200);
                }
                if new && page == Passwords {
                    add_field("", true, 200);
                }
            }
        } else if page == SaveLogin {
            add_field(&login::waiting().map_or(String::new(), |t| name_of(&t)), false, 300);
        } else if page == Passwords {
            match form {
                Form::None => {}
                Form::Add | Form::Edit(_) => {
                    let e = match form {
                        Form::Edit(id) => entry(id).unwrap_or_default(),
                        _ => Entry { id: 0, site: login::front().map_or(String::new(), |f| f.0), user: String::new(), pass: String::new(), changed: 0 },
                    };
                    add_field(&e.site, false, 500);
                    add_field(&e.user, false, 300);
                    add_field(&e.pass, false, 1000);
                }
                Form::Master => (0..3).for_each(|_| add_field("", true, 200)),
                Form::Backup => add_field("", true, 200),
            }
        }
        // What opens by itself must not take the keyboard from the page.
        if !matches!(page, SaveLogin | SignIn) && !field(0).is_null() {
            SetFocus(field(0));
        }
    }
    UI.with_borrow_mut(|s| s.hover = None);
    fit();
    refresh();
}
fn entry(id: u64) -> Option<Entry> {
    STATE.with_borrow(|s| s.list.iter().find(|e| e.id == id).cloned())
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn saved_on(at: u64) -> String {
    use windows_sys::Win32::{Foundation::*, System::Time::*};
    let n = (at + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut utc, mut t) = unsafe { std::mem::zeroed::<(SYSTEMTIME, SYSTEMTIME)>() };
    unsafe {
        FileTimeToSystemTime(&file, &mut utc);
        SystemTimeToTzSpecificLocalTime(null(), &utc, &mut t);
    }
    format!("Saved {:04}-{:02}-{:02} at {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}
fn change(what: impl FnOnce(&mut Vec<Entry>)) -> bool {
    let done = STATE.with_borrow_mut(|s| {
        let Some(v) = &s.vault else { return false };
        match v.change(what) {
            Ok(list) => {
                s.list = list;
                s.note.clear();
                true
            }
            Err(f) => {
                s.note = words(f).into();
                if f == Fault::Stale {
                    s.vault = None;
                    s.list.clear();
                }
                false
            }
        }
    });
    if done {
        index();
    }
    done
}
// Adds an entry, or replaces the password of the same person on the same site.
fn keep(list: &mut Vec<Entry>, site: &str, user: &str, pass: &str, when: u64) -> bool {
    let same = |e: &&mut Entry| plain(&e.site) == plain(site) && e.user == user;
    // Someone can keep two passwords. The newer one is the one that changed.
    if let Some(e) = list.iter_mut().filter(same).max_by_key(|e| e.changed) {
        if e.pass == pass {
            return false;
        }
        e.pass = pass.into();
        e.changed = when;
        return true;
    }
    add(list, site, user, pass, when);
    true
}
fn add(list: &mut Vec<Entry>, site: &str, user: &str, pass: &str, when: u64) {
    let id = list.iter().map(|e| e.id).max().unwrap_or(0) + 1;
    list.push(Entry { id, site: site.into(), user: user.into(), pass: pass.into(), changed: when });
}
pub fn lock() {
    let had = STATE.with_borrow_mut(|s| {
        s.list.clear();
        s.shown = None;
        s.form = Form::None;
        s.vault.take().is_some()
    });
    if had {
        reload();
        layout();
    }
}
// Every five seconds: locks when nobody has used the PC for ten minutes.
pub fn tick() {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    if !unlocked() || store::pref("vault_stay") {
        return;
    }
    let mut last = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut last) != 0 && GetTickCount().wrapping_sub(last.dwTime) > IDLE {
            lock();
        }
    }
}

// ---- After a sign-in
pub fn offer(id: usize) {
    let Some(t) = login::waiting() else { return };
    let front = SCREEN.with_borrow(|s| s.page);
    if private()
        || !store::pref("passwords")
        || (id != 0 && id as u64 != front)
        || permit::blocked(&t.site, "password")
        // Saved already, just the way it was typed.
        || already(&t)
    {
        login::done();
        return;
    }
    say("");
    STATE.with_borrow_mut(|s| s.tab = front);
    open(SaveLogin);
}
// ---- Before a sign-in
// Shows a small offer near the Vault when the page in front asks for a login that is saved.
pub fn recommend() {
    let tab = SCREEN.with_borrow(|s| s.page);
    let form = login::entrance();
    let site = login::front().map(|f| f.0);
    let open_now = UI.with_borrow(|s| (!s.win.is_null()).then_some(s.page));
    let quiet = STATE.with_borrow_mut(|s| {
        s.quiet.retain(|q| q.0 != tab || Some(&q.1) == site.as_ref());
        s.quiet.iter().any(|q| q.0 == tab)
    });
    let Some((site, page, kind)) = form.filter(|_| !quiet && wanted() && store::pref("recommend")) else {
        // The form went away, for example because the person signed in.
        if open_now == Some(SignIn) {
            hide();
        }
        return;
    };
    let now = Some((tab, page, kind));
    if STATE.with_borrow(|s| s.offered == now) || open_now.is_some_and(|p| p != SignIn) || question::open() || !exists() {
        return;
    }
    let saved = if unlocked() { !matching(&site).is_empty() } else { store::contains("logins", &plain(&site)) };
    if saved {
        say("");
        STATE.with_borrow_mut(|s| s.offered = now);
        open(SignIn);
    }
}
// The name in the question, which the person can correct.
fn name_now(t: &login::Typed) -> String {
    if field(0).is_null() || !unlocked() { name_of(t) } else { field_text(0).trim().to_owned() }
}
// Saved with the same name, but another password.
fn differs(t: &login::Typed) -> bool {
    let name = name_now(t);
    matching(&t.site).iter().any(|e| e.user == name)
}
fn already(t: &login::Typed) -> bool {
    matching(&t.site).iter().any(|e| e.pass == t.pass && (e.user == t.user || t.user.is_empty()))
}
fn save(both: bool) {
    let Some(t) = login::waiting() else { return };
    let user = name_now(&t);
    if change(|l| {
        if both {
            add(l, &t.site, &user, &t.pass, now());
        } else {
            keep(l, &t.site, &user, &t.pass, now());
        }
    }) {
        login::done();
        hide();
        site::tell("Password saved in ViewZero");
        layout();
    } else {
        reload();
    }
}
pub fn height(page: Page) -> i32 {
    let (open, note) = STATE.with_borrow(|s| (s.vault.is_some(), !s.note.is_empty()));
    let more = if note { 26 } else { 0 };
    if page == SignIn {
        let n = login::entrance().map_or(0, |e| matching(&e.0).len());
        return more + if open { 72 + n.clamp(1, 3) as i32 * 52 + if n > 3 { 40 } else { 0 } } else { 190 };
    }
    if page == SaveLogin {
        return more + if open { 214 } else if exists() { 190 } else { 168 };
    }
    let site = login::front().unwrap_or_default();
    more + match (exists(), open) {
        (false, _) => 172,
        (_, false) => 190,
        _ => 62 + (matching(&site.0).len().clamp(1, 5) as i32) * 52 + 14 + if site.1 == 2 { 96 } else { 54 },
    }
}

// The question belongs to the page that was in front.
pub fn page_changed() {
    let front = SCREEN.with_borrow(|s| s.page);
    let other = STATE.with_borrow(|s| s.tab != front);
    match UI.with_borrow(|s| s.page) {
        Logins => hide(),
        SaveLogin if other => act(Act::Later),
        _ => {}
    }
    unsafe { PostMessageW(hwnd(), login::FORM, 0, 0) };
}

// ---- Clicks
pub fn enter(page: Page) {
    let (open, form) = STATE.with_borrow(|s| (s.vault.is_some(), s.form));
    act(match (page, open, form) {
        (SaveLogin, true, _) => Act::Save,
        (Passwords, true, Form::None) => return,
        (_, true, _) => Act::Keep,
        _ if exists() => Act::Unlock,
        _ => Act::Create,
    });
}
fn enough(a: &str, b: &str) -> bool {
    if a.chars().count() < LEAST {
        say("Use at least 10 characters. A few random words work well.");
    } else if a != b {
        say("The two entries are not the same.");
    } else {
        return true;
    }
    refresh();
    fit();
    false
}
pub fn act(a: Act) {
    if STATE.with_borrow(|s| s.busy) {
        return;
    }
    match a {
        Act::Create => {
            let (one, mut two) = (field_text(0), field_text(1));
            let ok = enough(&one, &two);
            two.zeroize();
            if ok {
                work(move || {
                    let mut one = one;
                    let v = Vault::create(&vault::file(), &one);
                    one.zeroize();
                    Job::Opened(v.map(|v| (v, vec![])))
                });
                reload();
            }
        }
        Act::Unlock => {
            let mut master = field_text(0);
            if master.is_empty() {
                return;
            }
            work(move || {
                let v = Vault::open(&vault::file(), &master);
                master.zeroize();
                Job::Opened(v.and_then(|v| v.list().map(|l| (v, l))))
            });
            reload();
        }
        Act::Lock => {
            say("");
            lock();
        }
        Act::Form(f) => {
            STATE.with_borrow_mut(|s| {
                s.form = if s.form == f { Form::None } else { f };
                s.note.clear();
            });
            UI.with_borrow_mut(|s| s.scroll = 0);
            reload();
        }
        Act::Keep => keep_form(),
        Act::Show(id) => {
            STATE.with_borrow_mut(|s| s.shown = if s.shown == Some(id) { None } else { Some(id) });
            refresh();
        }
        Act::Copy(id) => {
            if let Some(e) = entry(id) {
                copy(&e.pass);
                say("Copied. It leaves the clipboard after 30 seconds.");
                fit();
                refresh();
            }
        }
        Act::Delete(id) => {
            let Some(e) = entry(id) else { return };
            let who = if e.user.is_empty() { "this account" } else { &e.user };
            if api::ask(&format!("Delete the password of {who} for {}?\n\nThis cannot be undone.", permit::name(&e.site)), "Delete", "Cancel", api::Kind::Danger) {
                change(|l| l.retain(|x| x.id != id));
            }
            fit();
            refresh();
        }
        Act::Fill(id) => {
            let (Some(e), Some((site, _))) = (entry(id), login::front()) else { return };
            if plain(&e.site) == plain(&site) {
                hide();
                login::fill(&site, &e.user, &e.pass);
            }
        }
        Act::Strong => {
            let Some((site, _)) = login::front() else { return };
            let mut pass = vault::suggest();
            hide();
            // The question after the form is sent saves it.
            login::fill_new(&site, &pass);
            pass.zeroize();
        }
        Act::Import => import_file(),
        Act::Restore => restore(),
        Act::Save => save(false),
        Act::Both => save(true),
        Act::Later => {
            if UI.with_borrow(|s| s.page) == SignIn {
                if let Some((site, _)) = login::front() {
                    let tab = SCREEN.with_borrow(|s| s.page);
                    STATE.with_borrow_mut(|s| s.quiet.push((tab, site)));
                }
            } else {
                login::done();
            }
            hide();
        }
        Act::Never => {
            if exists() {
                if let Some(t) = login::waiting() {
                    store::permit(&t.site, "password", Some(false));
                }
            } else {
                store::set("passwords", false);
            }
            login::done();
            hide();
            layout();
        }
        Act::Manage => {
            say("");
            open(Passwords);
        }
    }
}
fn keep_form() {
    let form = STATE.with_borrow(|s| s.form);
    match form {
        Form::None => {}
        Form::Add | Form::Edit(_) => {
            let (site, user, pass) = (field_text(0), field_text(1).trim().to_owned(), field_text(2));
            let typed = site.trim();
            let url = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
            let Some(site) = permit::site(&url).filter(|s| login::safe(s)) else {
                say("Enter the address of the site, such as example.com.");
                fit();
                refresh();
                return;
            };
            if pass.is_empty() {
                say("Enter a password.");
                fit();
                refresh();
                return;
            }
            if change(|l| {
                let old = match form {
                    Form::Edit(id) => l.iter_mut().find(|e| e.id == id),
                    _ => None,
                };
                if let Some(e) = old {
                    (e.site, e.user, e.pass, e.changed) = (site.clone(), user.clone(), pass.clone(), now());
                } else {
                    keep(l, &site, &user, &pass, now());
                }
            }) {
                STATE.with_borrow_mut(|s| s.form = Form::None);
            }
            reload();
            layout();
        }
        Form::Master => {
            let (mut old, new, mut again) = (field_text(0), field_text(1), field_text(2));
            let ok = enough(&new, &again);
            again.zeroize();
            if ok {
                let Some(mut v) = STATE.with_borrow_mut(|s| s.vault.take()) else { return };
                work(move || {
                    let mut new = new;
                    let r = v.new_master(&old, &new);
                    old.zeroize();
                    new.zeroize();
                    Job::Changed(v, r)
                });
                reload();
            }
        }
        Form::Backup => {
            let mut master = field_text(0);
            let Some(to) = choose(true, "ViewZero passwords.vault", "ViewZero backup\0*.vault\0") else { return };
            let Some(v) = STATE.with_borrow_mut(|s| s.vault.take()) else { return };
            work(move || {
                let r = v.backup(&master, &to);
                master.zeroize();
                Job::Saved(v, r)
            });
            open(Passwords);
        }
    }
}
fn choose(save: bool, name: &str, filter: &str) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = wide(name);
    path.resize(32768, 0);
    let filter = wide(filter);
    let kind = wide("vault");
    let mut d = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrDefExt: if save { kind.as_ptr() } else { null() },
        Flags: OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_EXPLORER
            | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST | OFN_HIDEREADONLY },
        ..Default::default()
    };
    let ok = unsafe { if save { GetSaveFileNameW(&mut d) } else { GetOpenFileNameW(&mut d) } };
    let n = path.iter().position(|c| *c == 0)?;
    (ok != 0).then(|| String::from_utf16_lossy(&path[..n]).into())
}
fn import_file() {
    let file = choose(false, "", "Passwords from another browser\0*.csv\0");
    if let Some(file) = file {
        let mut text = std::fs::read(&file).map_or(String::new(), |b| String::from_utf8_lossy(&b).into_owned());
        let found = table(&text);
        text.zeroize();
        let mut added = 0;
        if !found.is_empty() {
            change(|l| {
                added = found.iter().filter(|e| keep(l, &e.site, &e.user, &e.pass, now())).count();
            });
        }
        say(&if found.is_empty() {
            "No passwords were found in that file.".into()
        } else {
            format!("{added} passwords added. Delete the file now, because anyone can read it.")
        });
    }
    open(Passwords);
}
// The columns differ between browsers, so their names decide.
fn table(text: &str) -> Vec<Entry> {
    let mut rows: Vec<Vec<String>> = vec![vec![String::new()]];
    let (mut quoted, mut chars) = (false, text.trim_start_matches('\u{feff}').chars().peekable());
    while let Some(c) = chars.next() {
        let row = rows.last_mut().unwrap();
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                row.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            '\r' if !quoted => {}
            c => row.last_mut().unwrap().push(c),
        }
    }
    let find = |names: &[&str]| rows[0].iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
    let (Some(url), Some(pass)) = (find(&["url", "login_uri", "website", "origin"]), find(&["password", "login_password"])) else {
        return vec![];
    };
    let user = find(&["username", "login_username", "user", "email"]);
    let list = rows[1..]
        .iter()
        .filter_map(|r| {
            let site = permit::site(r.get(url)?).filter(|s| login::safe(s))?;
            let pass = r.get(pass).filter(|p| !p.is_empty())?.clone();
            let user = user.and_then(|u| r.get(u)).cloned().unwrap_or_default();
            Some(Entry { id: 0, site, user, pass, changed: 0 })
        })
        .collect();
    rows.iter_mut().flatten().for_each(|s| s.zeroize());
    list
}
fn restore() {
    if let Some(from) = choose(false, "", "ViewZero backup\0*.vault\0") {
        say(if exists() {
            ""
        } else if !vault::is_vault(&from) {
            "That file is not a ViewZero backup."
        } else if std::fs::copy(&from, vault::file()).is_err() {
            "The backup could not be copied."
        } else {
            "Backup found. Unlock it with its master password."
        });
    }
    open(Passwords);
}
fn copy(s: &str) {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        if OpenClipboard(hwnd()) == 0 {
            return;
        }
        EmptyClipboard();
        let put = |format: u32, data: &[u16]| {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
            let p = GlobalLock(h);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len());
                GlobalUnlock(h);
                SetClipboardData(format, h);
            }
        };
        let mut text = wide(s);
        put(13, &text);
        text.zeroize();
        // Keeps it out of the clipboard history and away from other devices.
        for name in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            put(RegisterClipboardFormatW(wide(name).as_ptr()), &[0, 0]);
        }
        CloseClipboard();
        STATE.with_borrow_mut(|t| t.copied = GetClipboardSequenceNumber());
        SetTimer(hwnd(), CLEAN, 30000, None);
    }
}
pub const CLEAN: usize = 13;
// Only when nothing else was copied since.
pub fn clean() {
    use windows_sys::Win32::System::DataExchange::*;
    unsafe {
        KillTimer(hwnd(), CLEAN);
        let mine = STATE.with_borrow_mut(|s| std::mem::take(&mut s.copied));
        if mine != 0 && GetClipboardSequenceNumber() == mine && OpenClipboard(hwnd()) != 0 {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}
pub fn end() {
    clean();
    login::done();
    STATE.with_borrow_mut(|s| {
        s.list.clear();
        s.vault = None;
    });
}

// ---- Drawing
impl Draw<'_> {
    unsafe fn label(&mut self, s: &str) {
        text(self.dc, rect(self.x + 4, self.y, self.w, 22), s, 13, 600, MUTED, false);
        self.y += 23;
    }
    unsafe fn input(&mut self, i: usize, label: &str, w: i32) {
        self.label(label);
        let r = rect(self.x, self.y, w, 36);
        self.place(i, r);
        self.y += 46;
    }
    unsafe fn note_line(&mut self) {
        let note = STATE.with_borrow(|s| s.note.clone());
        if !note.is_empty() {
            text(self.dc, rect(self.x + 4, self.y, self.w - 6, 24), &note, 13, 550, accent(), false);
            self.y += 26;
        }
    }
    unsafe fn head(&mut self, title: &str, detail: &str) {
        let (x, w) = (self.x, self.w);
        self.g.glyph(rect(x, 10, 32, 36), 0xe8d7, 18, accent());
        text(self.dc, rect(x + 38, 8, w - 80, 24), title, 16, 650, WHITE, false);
        text(self.dc, rect(x + 38, 29, w - 80, 20), detail, 12, 400, MUTED, false);
        self.button_icon(rect(x + w - 32, 12, 32, 32), 0xe711, Click::Vault(Act::Later));
        self.y = 58;
    }
    unsafe fn unlock_form(&mut self, w: i32) {
        self.note_line();
        if !STATE.with_borrow(|s| s.busy) {
            self.input(0, "Master password", w);
            self.button(rect(self.x, self.y, w.min(180), 36), "Unlock", Click::Vault(Act::Unlock), true);
            self.y += 44;
        }
    }
    unsafe fn login_rows(&mut self, list: &[Entry], most: usize) {
        let (x, w) = (self.x, self.w);
        for e in list.iter().take(most) {
            let r = rect(x, self.y, w, 46);
            let hot = self.hit(r, Click::Vault(Act::Fill(e.id)));
            self.g.panel(r, 10, if hot { 0x352c49 } else { CARD });
            let who = if e.user.is_empty() { "No user name" } else { &e.user };
            text(self.dc, rect(x + 14, self.y + 3, w - 90, 23), who, 14, 600, WHITE, false);
            text(self.dc, rect(x + 14, self.y + 23, w - 90, 19), &saved_on(e.changed), 12, 400, MUTED, false);
            text(self.dc, rect(x + w - 64, self.y, 54, 46), "Fill in", 13, 600, accent(), true);
            self.y += 52;
        }
    }
    // Opens by itself on a page that asks for a saved login.
    pub unsafe fn sign_in(&mut self) {
        let Some((site, _)) = login::front() else { return };
        let list = matching(&site);
        let title = match (unlocked(), list.len()) {
            (false, _) => "Log in with a saved account?",
            (_, 0 | 1) => "Log in with this account?",
            _ => "Log in with one of these?",
        };
        self.head(title, permit::name(&site));
        if !unlocked() {
            self.unlock_form(self.w);
            return;
        }
        self.login_rows(&list, 3);
        if list.len() > 3 {
            self.entry(0xe72e, "More in the Vault", 0xe76c, Click::Vault(Act::Manage));
        }
    }
    // Behind the key in the address bar.
    pub unsafe fn logins(&mut self) {
        let site = login::front().map_or(String::new(), |f| f.0);
        self.head("Passwords", permit::name(&site));
        let (x, w) = (self.x, self.w);
        if !exists() {
            text(self.dc, rect(x + 4, self.y, w, 44), "Save your passwords encrypted on this PC.", 13, 450, WHITE, false);
            self.y += 50;
            self.button(rect(x, self.y, w, 38), "Set up", Click::Vault(Act::Manage), true);
            self.y += 40;
            return;
        }
        if !unlocked() {
            self.unlock_form(w);
            return;
        }
        self.note_line();
        let list = matching(&site);
        if list.is_empty() {
            text(self.dc, rect(x + 4, self.y, w, 44), "Nothing is saved for this site yet.", 13, 400, MUTED, false);
            self.y += 52;
        }
        self.login_rows(&list, 5);
        self.separator();
        if login::front().is_some_and(|f| f.1 == 2) {
            self.entry(0xe72e, "Suggest a strong password", 0, Click::Vault(Act::Strong));
        }
        self.entry(0xe713, "Open the Vault", 0xe76c, Click::Vault(Act::Manage));
    }
    pub unsafe fn save_login(&mut self) {
        let Some(t) = login::waiting() else { return };
        let open = unlocked();
        let same = differs(&t);
        let site = permit::name(&t.site);
        let detail = if same {
            format!("{site}  ·  the saved one is different")
        } else if !matching(&t.site).is_empty() {
            format!("{site}  ·  your other logins stay")
        } else {
            site.to_owned()
        };
        self.head(if same { "Update this password?" } else { "Save this password?" }, &detail);
        let (x, w) = (self.x, self.w);
        if !exists() {
            text(self.dc, rect(x + 4, self.y, w, 26), "ViewZero can keep it encrypted on this PC.", 13, 450, WHITE, false);
            text(self.dc, rect(x + 4, self.y + 21, w, 26), "First choose a master password.", 13, 400, MUTED, false);
            self.y += 56;
        } else if !open {
            self.note_line();
            if STATE.with_borrow(|s| s.busy) {
                return;
            }
            self.input(0, "Unlock with your master password", w);
        } else {
            self.note_line();
            self.input(0, "User name", w);
            let dots = "•".repeat(t.pass.chars().count().min(24));
            text(self.dc, rect(x + 4, self.y, 90, 22), "Password", 13, 600, MUTED, false);
            text(self.dc, rect(x + 84, self.y, w - 84, 22), &dots, 13, 400, WHITE, false);
            self.y += 32;
        }
        let third = (w - 16) / 3;
        let y = if !open && exists() { self.y + 10 } else { self.y };
        let (label, act) = match (exists(), open) {
            (false, _) => ("Set up", Act::Manage),
            (_, false) => ("Save", Act::Unlock),
            _ => (if same { "Update" } else { "Save" }, Act::Save),
        };
        self.button(rect(x, y, third, 36), label, Click::Vault(act), true);
        let more = if open && same {
            [("Keep both", Act::Both), ("Not now", Act::Later)]
        } else {
            [("Not now", Act::Later), ("Never", Act::Never)]
        };
        for (i, (label, act)) in more.into_iter().enumerate() {
            let left = x + (i as i32 + 1) * (third + 8);
            self.button(rect(left, y, third, 36), label, Click::Vault(act), false);
        }
        self.y = y + 38;
    }
    pub unsafe fn passwords(&mut self) {
        let (x, w) = (self.x, self.w);
        let form = STATE.with_borrow(|s| s.form);
        let busy = STATE.with_borrow(|s| s.busy);
        if guest() {
            self.info("Guest windows have no Vault. Open a profile to use its passwords.");
            return;
        }
        if private() {
            self.info("Private windows can fill in passwords but never save them.");
        }
        if !exists() {
            self.caption("Choose a master password");
            self.info("It opens all saved passwords. ViewZero never stores or sends it.");
            self.info("If you forget it, nobody can recover your passwords. Write it down in a safe place.");
            self.y += 4;
            self.note_line();
            if !busy {
                let half = w.min(420);
                self.input(0, "Master password, at least 10 characters", half);
                self.input(1, "The same again", half);
                self.button(rect(x, self.y, 200, 36), "Create", Click::Vault(Act::Create), true);
                self.button(rect(x + 210, self.y, 200, 36), "Restore a backup", Click::Vault(Act::Restore), false);
                self.y += 50;
            }
            self.about_vault();
            return;
        }
        if !unlocked() {
            self.caption("Your passwords are locked");
            self.unlock_form(w.min(420));
            self.about_vault();
            return;
        }
        let mut left = x;
        for (label, wide, act, on) in [
            ("Add", 66, Act::Form(Form::Add), form == Form::Add),
            ("Import", 78, Act::Import, false),
            ("Back up", 86, Act::Form(Form::Backup), form == Form::Backup),
            ("Master password", 146, Act::Form(Form::Master), form == Form::Master),
            ("Lock", 66, Act::Lock, false),
        ] {
            self.button(rect(left, self.y, wide, 34), label, Click::Vault(act), on);
            left += wide + 8;
        }
        self.y += 44;
        self.note_line();
        let half = w.min(420);
        match form {
            Form::None => {}
            Form::Add | Form::Edit(_) => {
                self.input(0, "Site", half);
                self.input(1, "User name", half);
                self.input(2, "Password", half);
            }
            Form::Master => {
                self.input(0, "Master password you have now", half);
                self.input(1, "New master password, at least 10 characters", half);
                self.input(2, "The new one again", half);
            }
            Form::Backup => {
                self.info("The backup is encrypted. It opens on any PC with the master password.");
                self.input(0, "Master password", half);
            }
        }
        if form != Form::None {
            let name = if form == Form::Backup { "Choose where" } else { "Save" };
            self.button(rect(x, self.y, 150, 36), name, Click::Vault(Act::Keep), true);
            self.button(rect(x + 160, self.y, 120, 36), "Cancel", Click::Vault(Act::Form(form)), false);
            self.y += 48;
            return;
        }
        let query = self.s.filter.to_lowercase();
        // The logins of the page in front come first.
        let here = login::front().filter(|_| query.is_empty());
        let first = here.as_ref().map_or(vec![], |f| matching(&f.0));
        if let (Some((site, kind)), false) = (&here, first.is_empty()) {
            self.caption(&format!("For {}", permit::name(site)));
            for e in &first {
                self.saved_row(e, *kind > 0);
            }
            self.y += 6;
        }
        self.toggle("recommend", "Suggest saved logins", "Shows a small prompt on a page where you can sign in.");
        self.toggle("passwords", "Offer to save passwords", "Asks after you sign in to a site. Never in private windows.");
        self.toggle("vault_stay", "Stay unlocked", "Off locks after 10 minutes without use, and when Windows locks.");
        self.g.panel(rect(x, self.y, w, 35), 9, CARD);
        let hint = if query.is_empty() { "Type to filter this list…" } else { &self.s.filter };
        text(self.dc, rect(x + 14, self.y, w - 28, 35), hint, 14, 400, WHITE, false);
        self.y += 45;
        let mut list = STATE.with_borrow(|s| s.list.clone());
        list.retain(|e| !first.iter().any(|f| f.id == e.id));
        list.retain(|e| query.is_empty() || e.site.to_lowercase().contains(&query) || e.user.to_lowercase().contains(&query));
        list.sort_by_cached_key(|e| permit::name(&plain(&e.site)).to_owned());
        if list.is_empty() && first.is_empty() {
            self.info("No passwords here yet. Import takes the CSV file that other browsers export.");
        }
        for e in &list {
            self.saved_row(e, false);
        }
    }
    unsafe fn saved_row(&mut self, e: &Entry, fill: bool) {
        let (x, y, w) = (self.x, self.y, self.w);
        self.y += 64;
        if y + 60 < 0 || y >= self.h {
            return;
        }
        let shown = STATE.with_borrow(|s| s.shown) == Some(e.id);
        self.g.panel(rect(x, y, w, 58), 11, CARD);
        let mut right = x + w - 12;
        let mut buttons = vec![
            ("×", 34, Act::Delete(e.id)),
            ("Edit", 54, Act::Form(Form::Edit(e.id))),
            ("Copy", 60, Act::Copy(e.id)),
            (if shown { "Hide" } else { "Show" }, 60, Act::Show(e.id)),
        ];
        if fill {
            buttons.push(("Fill in", 66, Act::Fill(e.id)));
        }
        for (label, wide, act) in buttons {
            right -= wide;
            self.button(rect(right, y + 12, wide, 33), label, Click::Vault(act), label == "Fill in");
            right -= 6;
        }
        let room = right - x - 20;
        text(self.dc, rect(x + 15, y + 3, room, 28), permit::name(&e.site), 14, 600, WHITE, false);
        let secret = if shown { e.pass.as_str() } else { "••••••••" };
        let detail = if e.user.is_empty() { secret.to_owned() } else { format!("{}   ·   {secret}", e.user) };
        text(self.dc, rect(x + 15, y + 29, room, 22), &detail, 13, 400, MUTED, false);
    }
    unsafe fn about_vault(&mut self) {
        self.y += 6;
        self.caption("How they are protected");
        self.info("AES-256-GCM encrypts them. 256-bit keys also hold against quantum computers.");
        self.info("Argon2id makes each guess of the master password cost 256 MB and about a second.");
        self.info("The file is also tied to your Windows account, so a stolen copy does not open.");
        self.info("A program that controls this PC while they are unlocked could still read them.");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_exports() {
        let chrome = "\u{feff}name,url,username,password,note\r\nA,https://a.example/login?x,me,\"p,\"\"1\"\"\",\r\nB,android://x,me,q,\r\nC,http://c.example/,me,q,\r\n";
        let l = table(chrome);
        assert_eq!((l.len(), l[0].site.as_str(), l[0].pass.as_str()), (1, "https://a.example", "p,\"1\""));
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://b.example\",\"you\",\"two\nlines\",\"\"";
        let l = table(firefox);
        assert_eq!((l[0].user.as_str(), l[0].pass.as_str()), ("you", "two\nlines"));
        assert!(table("nothing").is_empty() && table("").is_empty());
    }
    #[test]
    fn keeps_one_for_each_person() {
        let mut l = vec![];
        assert!(keep(&mut l, "https://a.example", "me", "1", 1));
        assert!(!keep(&mut l, "https://www.a.example", "me", "1", 2));
        assert!(keep(&mut l, "https://a.example", "me", "2", 3));
        assert!(keep(&mut l, "https://a.example", "you", "3", 4));
        assert!(keep(&mut l, "https://b.a.example", "me", "3", 4));
        // Both kept: a later change goes to the newer one.
        let mut two = l.clone();
        add(&mut two, "https://a.example", "me", "second", 5);
        assert!(keep(&mut two, "https://a.example", "me", "third", 6));
        assert_eq!((two.len(), two[0].pass.as_str(), two[3].pass.as_str()), (4, "2", "third"));
        assert_eq!((l.len(), l[0].pass.as_str(), l[2].id), (3, "2", 3));
    }
}
