// Extensions from the Chrome Web Store, as far as WebKitGTK allows: the scripts and styles that
// an extension puts into pages. Background pages, popups and the chrome.* calls do not run.
use super::*;
use serde_json::Value;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, process::Command, cell::RefCell, sync::Mutex};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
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
static DONE: Mutex<Option<Result<String, String>>> = Mutex::new(None);
thread_local! {
    static SCRIPTS: RefCell<HashMap<usize, Vec<P>>> = RefCell::default();
    static BUSY: Cell<bool> = const { Cell::new(false) };
}
pub struct Extension {
    pub id: String,
    pub name: String,
    pub on: bool,
}
fn folder() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/extensions")
}
fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}
fn manifest(dir: &Path) -> Option<Value> {
    serde_json::from_str(fs::read_to_string(dir.join("manifest.json")).ok()?.trim_start_matches('\u{feff}')).ok()
}
// A name such as __MSG_name__ is looked up in the extension's own language file.
fn name(m: &Value, dir: &Path) -> String {
    let raw = m["name"].as_str().unwrap_or("Extension");
    let Some(key) = raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else { return raw.into() };
    let locale = m["default_locale"].as_str().unwrap_or("en");
    fs::read_to_string(dir.join("_locales").join(locale).join("messages.json")).ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object()?.iter().find(|e| e.0.eq_ignore_ascii_case(key))?.1["message"].as_str().map(String::from))
        .unwrap_or_else(|| raw.into())
}
pub fn list() -> Vec<Extension> {
    let mut all: Vec<_> = fs::read_dir(folder()).into_iter().flatten().flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let m = manifest(&e.path()).filter(|_| valid(&id))?;
            Some(Extension { name: name(&m, &e.path()), on: !e.path().join(".off").exists(), id })
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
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
fn download(id: &str) -> Result<(), String> {
    let temp = folder().join(".new");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=140.0&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    let got = Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "120", "--max-filesize", "100000000", "-o"])
        .arg(temp.join("crx")).arg(url).status().is_ok_and(|s| s.success());
    let crx = got.then(|| fs::read(temp.join("crx")).ok()).flatten().ok_or("The extension could not be downloaded.")?;
    unpack(&crx, id, &temp).ok_or_else(|| "The extension could not be checked or unpacked.".into())
}
pub unsafe fn add(id: &str) {
    if !valid(id) || BUSY.replace(true) {
        return;
    }
    let id = id.to_string();
    std::thread::spawn(move || {
        let result = download(&id).map(|()| id);
        *DONE.lock().unwrap() = Some(result);
        unsafe { g_idle_add(arrived, NIL) };
    });
}
// Asks before anything is added, as on Windows.
unsafe extern "C" fn arrived(_: P) -> i32 {
    let Some(result) = DONE.lock().unwrap().take() else { return 0 };
    let temp = folder().join(".new");
    match result {
        Err(why) => ask::tell(&why),
        Ok(id) => {
            let files = temp.join("files");
            let m = manifest(&files).unwrap_or_default();
            let sites: Vec<&str> = m["content_scripts"].as_array().into_iter().flatten()
                .flat_map(|s| s["matches"].as_array().into_iter().flatten().filter_map(Value::as_str))
                .take(6).collect();
            let reach = if sites.is_empty() {
                "It has nothing that runs on Linux yet.".into()
            } else {
                format!("It can read and change pages on: {}\n\nPopups and background features do not run on Linux.", sites.join(", "))
            };
            if ask::ask(&format!("Add {}?\n\n{reach}", name(&m, &files)), "Add extension", "Cancel", ask::Kind::Plain) {
                let home = folder().join(id);
                let _ = fs::remove_dir_all(&home);
                if fs::rename(files, home).is_ok() {
                    shield::refresh();
                }
            }
        }
    }
    let _ = fs::remove_dir_all(temp);
    BUSY.set(false);
    0
}
pub unsafe fn toggle(id: &str) {
    let off = folder().join(id).join(".off");
    if fs::remove_file(&off).is_err() {
        let _ = fs::write(off, "");
    }
    shield::refresh();
}
pub unsafe fn remove(id: &str) {
    if valid(id) {
        let _ = fs::remove_dir_all(folder().join(id));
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
unsafe fn script(m: P, source: &str, frames: i32, time: i32, world: &str, allow: &[String], block: &[String]) {
    let owned: Vec<_> = allow.iter().map(|p| c(p)).collect();
    let owned_block: Vec<_> = block.iter().map(|p| c(p)).collect();
    let mut yes: Vec<Str> = owned.iter().map(|s| s.as_ptr()).collect();
    let mut no: Vec<Str> = owned_block.iter().map(|s| s.as_ptr()).collect();
    yes.push(std::ptr::null());
    no.push(std::ptr::null());
    let s = webkit_user_script_new_for_world(c(source).as_ptr(), frames, time, c(world).as_ptr(), yes.as_ptr() as P, no.as_ptr() as P);
    webkit_user_content_manager_add_script(m, s);
    SCRIPTS.with_borrow_mut(|all| all.entry(m as usize).or_default().push(s));
}
// Gives a view the scripts and styles of all extensions, in place of what it had.
pub unsafe fn apply(m: P) {
    webkit_user_content_manager_remove_all_style_sheets(m);
    for old in SCRIPTS.with_borrow_mut(|all| all.remove(&(m as usize))).unwrap_or_default() {
        webkit_user_content_manager_remove_script(m, old);
    }
    // As on Windows, extensions stay out of private windows.
    if private() {
        return;
    }
    let all = list();
    // The "Add to ViewZero" button of the store, the same script as on Windows.
    let known: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
    let source = format!("{}({})", include_str!("store_page.js").trim_end(), serde_json::json!(known));
    script(m, &source, 1, 1, "ViewZeroStore", &[STORE.into()], &[]);
    for e in all.iter().filter(|e| e.on) {
        let dir = folder().join(&e.id);
        let Some(found) = manifest(&dir) else { continue };
        let world = format!("vz-{}", e.id);
        for part in found["content_scripts"].as_array().into_iter().flatten() {
            let allow = patterns(&part["matches"]);
            // An empty list would mean every page.
            if allow.is_empty() {
                continue;
            }
            let block = patterns(&part["exclude_matches"]);
            let frames = if part["all_frames"].as_bool() == Some(true) { 0 } else { 1 };
            let read = |key: &str| -> String {
                part[key].as_array().into_iter().flatten().filter_map(Value::as_str)
                    .map(|f| f.trim_start_matches('/'))
                    .filter(|f| !f.split('/').any(|p| p == ".."))
                    .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
                    .collect::<Vec<_>>().join("\n;\n")
            };
            let js = read("js");
            if !js.is_empty() {
                let time = i32::from(part["run_at"].as_str() != Some("document_start"));
                script(m, &js, frames, time, &world, &allow, &block);
            }
            let css = read("css");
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
