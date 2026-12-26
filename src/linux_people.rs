// Profiles. Each has its own data and cache folders, so history, bookmarks, the Vault,
// sign-ins and settings are separate. The first profile keeps the folders used so far.
use super::*;
use std::{cell::Cell, fs::File, path::PathBuf, sync::OnceLock};

const ID: &str = "VIEWZERO_PROFILE";
// The data and cache folders before a profile changes them.
static ROOTS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
thread_local! {
    static LOCK: Cell<Option<&'static File>> = const { Cell::new(None) };
}
pub fn id() -> u32 {
    std::env::var(ID).ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}
fn root(name: &str, fallback: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback)
    })
}
fn folder(base: &std::path::Path, id: u32) -> PathBuf {
    base.join("viewzero/profiles").join(id.to_string())
}
// Must run before anything asks GLib for a folder. GLib remembers the first answer.
pub unsafe fn begin() {
    let (data, cache) = roots();
    let id = id();
    if id != 0 {
        let old = [std::env::var_os("XDG_DATA_HOME"), std::env::var_os("XDG_CACHE_HOME")];
        std::env::set_var("XDG_DATA_HOME", folder(data, id));
        std::env::set_var("XDG_CACHE_HOME", folder(cache, id));
        g_get_user_data_dir();
        g_get_user_cache_dir();
        // Programs started from here get the usual folders.
        for (name, value) in ["XDG_DATA_HOME", "XDG_CACHE_HOME"].into_iter().zip(old) {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }
    }
    // Held while this window is open, so the profile cannot be removed under it.
    let own = folder(data, id);
    if std::fs::create_dir_all(&own).is_ok() {
        if let Ok(file) = File::create(own.join("open.lock")) {
            let file: &'static File = Box::leak(Box::new(file));
            let _ = file.lock_shared();
            LOCK.set(Some(file));
        }
    }
}
// The folders that all profiles share.
pub fn roots() -> &'static (PathBuf, PathBuf) {
    ROOTS.get_or_init(|| (root("XDG_DATA_HOME", ".local/share"), root("XDG_CACHE_HOME", ".cache")))
}
fn list_file() -> Option<PathBuf> {
    Some(ROOTS.get()?.0.join("viewzero/profiles.txt"))
}
// The first profile is always listed, as number 0.
pub fn all() -> Vec<(u32, String)> {
    let text = list_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let mut list: Vec<(u32, String)> = text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, name)| Some((n.parse().ok()?, name.to_owned()))).collect();
    if !list.iter().any(|p| p.0 == 0) {
        list.insert(0, (0, "Default".into()));
    }
    list
}
fn write(list: &[(u32, String)]) -> bool {
    let Some(file) = list_file() else { return false };
    let text: String = list.iter().map(|(n, name)| format!("{n}\t{name}\n")).collect();
    file.parent().is_some_and(|f| std::fs::create_dir_all(f).is_ok()) && std::fs::write(file, text).is_ok()
}
pub fn open(id: u32) -> bool {
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env(ID, id.to_string()).spawn()).is_ok()
}
pub unsafe fn create() {
    let Some(name) = ask::name("Name the new profile", "") else { return };
    let mut list = all();
    let id = list.iter().map(|p| p.0).max().unwrap_or(0) + 1;
    list.push((id, name));
    if !write(&list) || !open(id) {
        extra::alert("The profile could not be created.");
    }
}
pub unsafe fn rename(id: u32) {
    let mut list = all();
    let Some(p) = list.iter_mut().find(|p| p.0 == id) else { return };
    let Some(name) = ask::name("Rename the profile", &p.1) else { return };
    p.1 = name;
    if !write(&list) {
        extra::alert("The name could not be saved.");
    }
}
pub unsafe fn remove(id: u32) {
    let Some((data, cache)) = ROOTS.get() else { return };
    if id == 0 || !ask::ask("Remove this profile?\n\nIts history, bookmarks, passwords and sign-ins are deleted.", "Remove", "Cancel", ask::Kind::Danger) {
        return;
    }
    let lock = File::create(folder(data, id).join("open.lock"));
    if lock.as_ref().is_ok_and(|f| f.try_lock().is_err()) {
        extra::alert("Close this profile's windows first.");
        return;
    }
    let mut list = all();
    list.retain(|p| p.0 != id);
    let _ = std::fs::remove_dir_all(folder(cache, id));
    let gone = std::fs::remove_dir_all(folder(data, id));
    if !write(&list) || gone.is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        extra::alert("The profile could not be removed completely.");
    }
}
