// Extensions from the Chrome Web Store: the list, the download with its signature, and the scripts
// and styles they put into pages. The rest of an extension runs in linux_ext_run.rs.
use super::*;
use crate::addons::{access, gained, numbers, offers, proper, valid};
use serde_json::Value;
#[path = "linux_ext_run.rs"]
pub mod run;
pub use crate::addons::offered;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, process::Command, cell::RefCell, sync::Mutex};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_script_new(source: Str, frames: i32, time: i32, allow: P, block: P) -> P;
    fn webkit_user_script_new_for_world(source: Str, frames: i32, time: i32, world: Str, allow: P, block: P) -> P;
    fn webkit_user_style_sheet_new_for_world(source: Str, frames: i32, level: i32, world: Str, allow: P, block: P) -> P;
    fn webkit_user_content_manager_add_script(m: P, s: P);
    fn webkit_user_content_manager_remove_script(m: P, s: P);
    fn webkit_user_content_manager_add_style_sheet(m: P, s: P);
    fn webkit_user_content_manager_remove_all_style_sheets(m: P);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
const STORE: &str = "https://chromewebstore.google.com/*";
const ENGINE: &str = "140.0";
enum News {
    Ready(Vec<(String, PathBuf)>, bool, String),
    Newer(Vec<String>),
}
static NEWS: Mutex<Vec<News>> = Mutex::new(vec![]);
thread_local! {
    static SCRIPTS: RefCell<HashMap<usize, Vec<P>>> = RefCell::default();
    static BUSY: Cell<bool> = const { Cell::new(false) };
    // Those with a newer version in the store.
    static NEWER: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static NOTE: RefCell<String> = const { RefCell::new(String::new()) };
}
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub on: bool,
    // It does something when its button is pressed.
    pub opens: bool,
    pub options: Option<String>,
}
fn folder() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/extensions")
}
fn manifest(dir: &Path) -> Option<Value> {
    serde_json::from_str(fs::read_to_string(dir.join("manifest.json")).ok()?.trim_start_matches('\u{feff}')).ok()
}
// A name such as __MSG_name__ is looked up in the extension's own language file.
fn name(m: &Value, dir: &Path) -> String {
    let raw = m["name"].as_str().unwrap_or("Extension");
    let key = raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")).unwrap_or("");
    let locale = m["default_locale"].as_str().filter(|l| !l.contains(['/', '.'])).unwrap_or("en");
    fs::read_to_string(dir.join("_locales").join(locale).join("messages.json")).ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object()?.iter().find(|e| e.0.eq_ignore_ascii_case(key))?.1["message"].as_str().map(String::from))
        .unwrap_or_else(|| raw.into())
        .chars().filter(|c| !c.is_control()).take(80).collect()
}
pub fn list() -> Vec<Extension> {
    if private() {
        return vec![];
    }
    let mut all: Vec<_> = fs::read_dir(folder()).into_iter().flatten().flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let m = manifest(&e.path()).filter(|_| valid(&id))?;
            let name = name(&m, &e.path());
            Some(Extension {
                name,
                version: m["version"].as_str().unwrap_or("").into(),
                on: !e.path().join(".off").exists(),
                opens: !run::popup_of(&id, &m).is_empty() || ["action", "browser_action"].iter().any(|k| m[*k].is_object()),
                options: run::options(&m),
                id,
            })
        })
        .collect();
    all.sort_by_key(|e| e.name.to_lowercase());
    all
}
// The first field of each number in a protobuf message.
fn fields(mut data: &[u8]) -> Vec<(u64, &[u8])> {
    fn number(data: &mut &[u8]) -> Option<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let (&b, rest) = data.split_first()?;
            *data = rest;
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    let mut out = vec![];
    while let Some(key) = number(&mut data) {
        // Only length-delimited fields occur here.
        let Some(len) = number(&mut data).filter(|&l| key & 7 == 2 && l <= data.len() as u64) else { break };
        let (value, rest) = data.split_at(len as usize);
        out.push((key >> 3, value));
        data = rest;
    }
    out
}
// Checks that the package is signed with the key that the id is made from, then unpacks it.
fn unpack(crx: &[u8], id: &str, temp: &Path) -> Option<()> {
    if crx.get(..8)? != b"Cr24\x03\0\0\0" {
        return None;
    }
    let size = u32::from_le_bytes(crx.get(8..12)?.try_into().ok()?) as usize;
    let header = fields(crx.get(12..12 + size.min(crx.len()))?);
    let zip = crx.get(12 + size..)?;
    let signed = header.iter().find(|f| f.0 == 10000)?.1;
    let owner = fields(signed).into_iter().find(|f| f.0 == 1)?.1;
    let spelled: String = owner.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect();
    if spelled != id {
        return None;
    }
    let message = [b"CRX3 SignedData\0".as_slice(), &(signed.len() as u32).to_le_bytes(), signed, zip].concat();
    fs::write(temp.join("message"), message).ok()?;
    let proven = header.iter().filter(|f| f.0 == 2).any(|proof| {
        let parts = fields(proof.1);
        let part = |n| parts.iter().find(|f| f.0 == n).map(|f| f.1);
        let (Some(key), Some(signature)) = (part(1), part(2)) else { return false };
        if fs::write(temp.join("key"), key).is_err() || fs::write(temp.join("signature"), signature).is_err() {
            return false;
        }
        let openssl = |args: &[&str]| Command::new("openssl").current_dir(temp).args(args).output().ok().filter(|o| o.status.success());
        openssl(&["dgst", "-sha256", "-binary", "key"]).is_some_and(|o| o.stdout.starts_with(owner))
            && openssl(&["dgst", "-sha256", "-keyform", "DER", "-verify", "key", "-signature", "signature", "message"]).is_some()
    });
    fs::write(temp.join("zip"), zip).ok()?;
    let unzipped = proven && Command::new("python3").current_dir(temp).args(["-m", "zipfile", "-e", "zip", "files"]).status().is_ok_and(|s| s.success());
    (unzipped && manifest(&temp.join("files")).is_some()).then_some(())
}
// Leaves the files in a folder of their own until the person has answered.
fn download(id: &str) -> Result<PathBuf, String> {
    let temp = folder().join(format!(".new-{id}"));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion={ENGINE}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    let got = Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "120", "--max-filesize", "100000000", "-o"])
        .arg(temp.join("crx")).arg(url).status().is_ok_and(|s| s.success());
    let crx = got.then(|| fs::read(temp.join("crx")).ok()).flatten().ok_or("The extension could not be downloaded.")?;
    unpack(&crx, id, &temp).ok_or("The extension could not be checked or unpacked.")?;
    let files = temp.join("files");
    let fine = manifest(&files).is_some_and(|m| m["version"].as_str().is_some_and(proper));
    let _ = fs::remove_dir_all(files.join("_metadata"));
    fine.then_some(files).ok_or_else(|| "This extension is damaged, so it was not added.".into())
}
fn tell(news: News) {
    NEWS.lock().unwrap().push(news);
    unsafe { g_idle_add(arrived, NIL) };
}
pub fn note() -> String {
    NOTE.with_borrow(Clone::clone)
}
pub fn waiting() -> usize {
    NEWER.with_borrow(Vec::len)
}
fn versions() -> Vec<(String, Vec<u32>)> {
    list().into_iter().map(|e| (e.id, numbers(&e.version))).collect()
}
// Asks the store which of these have a newer version. Only their ids and versions are sent.
fn newer(old: &[(String, Vec<u32>)]) -> Option<Vec<String>> {
    let mut all = vec![];
    for some in old.chunks(20) {
        let mut url = format!("https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion={ENGINE}&acceptformat=crx3");
        for (id, version) in some {
            let version: Vec<_> = version.iter().map(u32::to_string).collect();
            url += &format!("&x=id%3D{id}%26v%3D{}%26uc", version.join("."));
        }
        let out = Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "60", "--max-filesize", "1000000"]).arg(url).output().ok()?;
        all.extend(offers(&String::from_utf8_lossy(&out.stdout), some)?);
    }
    Some(all)
}
// Once after each start, a moment later so that it does not slow the start down.
pub fn check() {
    let old = versions();
    if private() || old.is_empty() || !vault::page::pref("ext_updates", true) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        if let Some(ids) = newer(&old).filter(|n| !n.is_empty()) {
            tell(News::Newer(ids));
        }
    });
}
pub unsafe fn add(id: &str) {
    if !valid(id) || private() || BUSY.replace(true) {
        return;
    }
    toast("Downloading the extension…");
    let id = id.to_string();
    std::thread::spawn(move || {
        let (list, why) = match download(&id) {
            Ok(files) => (vec![(id, files)], String::new()),
            Err(why) => (vec![], why),
        };
        tell(News::Ready(list, false, why));
    });
}
// Downloads newer versions of those that are here.
pub unsafe fn update() {
    if BUSY.replace(true) {
        return;
    }
    NOTE.set("Looking for updates…".into());
    let old = versions();
    std::thread::spawn(move || {
        let Some(ids) = newer(&old) else { return tell(News::Ready(vec![], true, "The Chrome Web Store did not answer.".into())) };
        let (mut list, mut note) = (vec![], String::new());
        for id in ids {
            match download(&id) {
                Ok(files) => list.push((id, files)),
                Err(why) => note = why,
            }
        }
        if list.is_empty() && note.is_empty() {
            note = "Everything is up to date.".into();
        }
        tell(News::Ready(list, true, note));
    });
}
fn put(id: &str, files: &Path) -> bool {
    let (home, off) = (folder().join(id), folder().join(id).join(".off").exists());
    // The new version knows which one was here before it.
    let seen = fs::read(home.join(".seen")).ok();
    let _ = fs::remove_dir_all(&home);
    if fs::rename(files, &home).is_err() {
        return false;
    }
    if off {
        let _ = fs::write(home.join(".off"), "");
    }
    if let Some(seen) = seen {
        let _ = fs::write(home.join(".seen"), seen);
    }
    true
}
// Asks before anything is added, as on Windows. An update that can do more asks too.
unsafe extern "C" fn arrived(_: P) -> i32 {
    let news = std::mem::take(&mut *NEWS.lock().unwrap());
    for n in news {
        match n {
            News::Newer(ids) => {
                NEWER.set(ids);
                show_dot();
            }
            News::Ready(list, update, why) => {
                let mut done = 0;
                if !update && !why.is_empty() {
                    ask::tell(&why);
                }
                for (id, files) in list {
                    let m = manifest(&files).unwrap_or_default();
                    let title = name(&m, &files);
                    let more = manifest(&folder().join(&id)).map(|old| gained(&old, &m)).unwrap_or_default();
                    let points = |l: &[String]| l.iter().map(|s| format!("•  {s}")).collect::<Vec<_>>().join("\n");
                    let yes = if !update {
                        ask::ask(&format!("Add {title}?\n\nIt can:\n{}", points(&access(&m))), "Add extension", "Cancel", ask::Kind::Plain)
                    } else {
                        more.is_empty() || ask::ask(&format!("Update {title}?\n\nThe new version can also:\n{}", points(&more)), "Update", "Not now", ask::Kind::Plain)
                    };
                    if yes && put(&id, &files) {
                        done += 1;
                        NEWER.with_borrow_mut(|n| n.retain(|i| *i != id));
                        run::changed(&id);
                        if !update {
                            toast(&format!("{title} was added"));
                        }
                    }
                    if let Some(temp) = files.parent() {
                        let _ = fs::remove_dir_all(temp);
                    }
                }
                NOTE.set(if done == 0 || !update { if update { why } else { String::new() } } else if done == 1 { "Updated 1 extension.".into() } else { format!("Updated {done} extensions.") });
                BUSY.set(false);
                shield::refresh();
                show_dot();
                menu::extensions_changed();
            }
        }
    }
    0
}
// The dot on the puzzle button says that updates wait.
unsafe fn show_dot() {
    menu::dot(waiting() > 0);
}
pub unsafe fn toggle(id: &str) {
    let off = folder().join(id).join(".off");
    if fs::remove_file(&off).is_err() {
        let _ = fs::write(off, "");
    }
    run::changed(id);
    shield::refresh();
}
pub unsafe fn remove(id: &str) {
    if valid(id) {
        let _ = fs::remove_dir_all(folder().join(id));
        run::changed(id);
        run::remove_data(id);
        NEWER.with_borrow_mut(|n| n.retain(|i| i != id));
        show_dot();
        shield::refresh();
    }
}
// Chrome's patterns, in the form WebKit reads.
fn patterns(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
        .flat_map(|p| match p {
            "<all_urls>" => vec!["http://*/*".into(), "https://*/*".into()],
            _ => match p.strip_prefix("*://") {
                Some(rest) => vec![format!("http://{rest}"), format!("https://{rest}")],
                None => vec![p.into()],
            },
        })
        .collect()
}
unsafe fn script(m: P, source: &str, frames: i32, time: i32, world: Option<&str>, allow: &[String], block: &[String]) {
    let owned: Vec<_> = allow.iter().map(|p| c(p)).collect();
    let owned_block: Vec<_> = block.iter().map(|p| c(p)).collect();
    let mut yes: Vec<Str> = owned.iter().map(|s| s.as_ptr()).collect();
    let mut no: Vec<Str> = owned_block.iter().map(|s| s.as_ptr()).collect();
    yes.push(std::ptr::null());
    no.push(std::ptr::null());
    let (source, yes, no) = (c(source), yes.as_ptr() as P, no.as_ptr() as P);
    let s = match world {
        Some(w) => webkit_user_script_new_for_world(source.as_ptr(), frames, time, c(w).as_ptr(), yes, no),
        None => webkit_user_script_new(source.as_ptr(), frames, time, yes, no),
    };
    webkit_user_content_manager_add_script(m, s);
    SCRIPTS.with_borrow_mut(|all| all.entry(m as usize).or_default().push(s));
}
// Gives a view the scripts and styles of all extensions, in place of what it had.
pub unsafe fn apply(m: P) {
    webkit_user_content_manager_remove_all_style_sheets(m);
    for old in SCRIPTS.with_borrow_mut(|all| all.remove(&(m as usize))).unwrap_or_default() {
        webkit_user_content_manager_remove_script(m, old);
    }
    if grabber::wanted() {
        script(m, crate::grab::SCRIPT, 1, 1, None, &["https://www.youtube.com/*".into()], &[]);
    }
    // As on Windows, extensions stay out of private windows.
    if private() {
        return;
    }
    let all = list();
    // The "Add to ViewZero" button of the store, the same script as on Windows.
    let known: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
    let source = format!("{}({})", include_str!("store_page.js").trim_end(), serde_json::json!(known));
    script(m, &source, 1, 1, Some("ViewZeroStore"), &[STORE.into()], &[]);
    let on: Vec<_> = all.iter().filter(|e| e.on).collect();
    run::join(m, &on.iter().map(|e| e.id.clone()).collect::<Vec<_>>());
    let registered = run::REGISTERED.lock().unwrap().clone().unwrap_or_default();
    for e in on {
        let dir = folder().join(&e.id);
        let Some(found) = manifest(&dir) else { continue };
        let world = run::world(&e.id);
        let own = found["content_scripts"].as_array().into_iter().flatten().chain(registered.get(&e.id).into_iter().flatten());
        let parts: Vec<_> = own.collect();
        // The calls come first, on every page where the extension can have a script.
        let everywhere = found["permissions"].as_array().is_some_and(|p| p.iter().any(|p| p == "scripting" || p == "activeTab" || p == "<all_urls>"));
        let mut reach: Vec<String> = parts.iter().flat_map(|p| patterns(&p["matches"])).collect();
        if everywhere || found["manifest_version"] == 2 {
            reach = patterns(&serde_json::json!(["<all_urls>"]));
        }
        reach.sort();
        reach.dedup();
        if !reach.is_empty() {
            script(m, &run::api(&e.id, &found, "content"), 0, 0, Some(&world), &reach, &[]);
        }
        for part in parts {
            let allow = patterns(&part["matches"]);
            // An empty list would mean every page.
            if allow.is_empty() {
                continue;
            }
            // Scripts that were registered later spell these names in another way.
            let either = |a: &str, b: &str| if part[a].is_null() { part[b].clone() } else { part[a].clone() };
            let block = patterns(&either("exclude_matches", "excludeMatches"));
            let frames = if either("all_frames", "allFrames") == true { 0 } else { 1 };
            let read = |key: &str| -> String {
                part[key].as_array().into_iter().flatten().filter_map(Value::as_str)
                    .map(|f| f.trim_start_matches('/'))
                    .filter(|f| !f.split('/').any(|p| p == ".."))
                    .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
                    .collect::<Vec<_>>().join("\n;\n")
            };
            let js = read("js");
            if !js.is_empty() {
                let time = i32::from(either("run_at", "runAt") != "document_start");
                let place = (part["world"] != "MAIN").then_some(world.as_str());
                script(m, &js, frames, time, place, &allow, &block);
            }
            let css = read("css").replace("__MSG_@", &e.id);
            if !css.is_empty() {
                let owned: Vec<_> = allow.iter().map(|p| c(p)).collect();
                let mut yes: Vec<Str> = owned.iter().map(|s| s.as_ptr()).collect();
                yes.push(std::ptr::null());
                let sheet = webkit_user_style_sheet_new_for_world(c(&css).as_ptr(), frames, 0, c(&world).as_ptr(), yes.as_ptr() as P, NIL);
                webkit_user_content_manager_add_style_sheet(m, sheet);
            }
        }
    }
}
