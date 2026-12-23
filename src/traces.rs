// The web engine writes lists of its own about the pages that were open, as plain text. ViewZero
// has its own encrypted history, so the engine is told not to keep one, and what it writes
// anyway is deleted when its last window closes and again before the next start.
//
// The cache is encrypted then, see `safe.rs`. Cookies and the data that sites store have to stay,
// or every sign-in would be lost. "Clear browsing data" is for those.
use super::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Threading::*;
thread_local! {static ENGINE: Cell<HANDLE> = const { Cell::new(null_mut()) };}
// None of these is needed to open a page again.
const FILES: [&str; 9] = [
    "Visited Links",
    "Top Sites",
    "Shortcuts",
    "Favicons",
    "Network Action Predictor",
    "DIPS",
    "Preferences.bak",
    r"Network\Reporting and NEL",
    r"Network\Network Persistent State",
];
const FOLDERS: [&str; 3] = ["Sessions", "Site Characteristics Database", "Shared Dictionary"];
pub fn data(engine: &Path) -> PathBuf {
    engine.join("EBWebView").join("Default")
}
// Before the engine starts. Another window of this profile may have started it already.
pub fn prepare(engine: &Path) {
    let folder = data(engine);
    let _ = std::fs::create_dir_all(&folder);
    let me = profiles::me();
    let running = match me {
        profiles::Me::One(id) => profiles::opened(id),
        // Guests leave nothing behind anyway.
        profiles::Me::Guest => false,
    };
    if !running {
        clean(&folder);
    }
    settings(&folder);
}
// Returns false while the engine still uses its files.
fn clean(folder: &Path) -> bool {
    let gone = |f: &Path| match std::fs::remove_file(f) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    // The engine keeps this one open for as long as it runs.
    if !gone(&folder.join("History")) {
        return false;
    }
    gone(&folder.join("History-journal"));
    for name in FILES {
        gone(&folder.join(name));
        gone(&folder.join(format!("{name}-journal")));
        gone(&folder.join(format!("{name}-wal")));
    }
    for name in FOLDERS {
        let _ = std::fs::remove_dir_all(folder.join(name));
    }
    true
}
fn settings(folder: &Path) {
    let file = folder.join("Preferences");
    let mut all: Value = match std::fs::read(&file) {
        Ok(text) => match serde_json::from_slice(&text) {
            Ok(v) => v,
            // Never touch what this cannot read.
            Err(_) => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(_) => return,
    };
    // Both have to run.
    if !(no_welcome(&mut all) | forget(&mut all)) {
        return;
    }
    let new = folder.join("Preferences.viewzero");
    if std::fs::write(&new, all.to_string()).is_err() || std::fs::rename(&new, &file).is_err() {
        let _ = std::fs::remove_file(new);
    }
}
fn inside<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    Some(v.as_object_mut()?.entry(key).or_insert_with(|| json!({})))
}
// No history, and no list of the sites that were used most.
fn forget(all: &mut Value) -> bool {
    let mut changed = false;
    if let Some(h) = inside(all, "history").and_then(|h| h.as_object_mut()) {
        changed = h.insert("saving_disabled".into(), true.into()) != Some(true.into());
    }
    if let Some(lists) = all.pointer_mut("/profile/content_settings/exceptions").and_then(|v| v.as_object_mut()) {
        for name in ["site_engagement", "media_engagement", "trackers_data", "client_hints"] {
            changed |= lists.remove(name).is_some();
        }
    }
    changed
}
// The developer tools start with an advertising page of their maker.
fn no_welcome(all: &mut Value) -> bool {
    let Some(own) = inside(all, "devtools").and_then(|v| inside(v, "preferences")).and_then(|v| v.as_object_mut()) else {
        return false;
    };
    const SHOW: &str = "welcome.show-welcome-tab";
    if own.get(SHOW).is_some_and(|v| v == "false") {
        return false;
    }
    own.insert(SHOW.into(), "false".into());
    // Every value is text that holds JSON.
    let open = own.get("closeable-tabs").and_then(|v| serde_json::from_str(v.as_str()?).ok());
    let mut open: Value = open.unwrap_or_else(|| json!({}));
    open["welcome"] = false.into();
    own.insert("closeable-tabs".into(), open.to_string().into());
    own.insert("panel-selected-tab".into(), "\"elements\"".into());
    true
}
// Remembers the engine, to know later when it has ended.
pub fn watch(page: &ICoreWebView2) {
    let mut id = 0;
    if ENGINE.get().is_null() && unsafe { page.BrowserProcessId(&mut id) }.is_ok() {
        ENGINE.set(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) });
    }
}
// After the last window of a profile has closed. Nobody sees this short wait.
pub fn sweep() {
    let engine = ENGINE.replace(null_mut());
    if engine.is_null() {
        return;
    }
    let alone = || matches!(profiles::me(), profiles::Me::One(id) if !profiles::opened(id));
    unsafe {
        if alone() && WaitForSingleObject(engine, 6000) == WAIT_OBJECT_0 && alone() {
            let engine = profiles::folder().join("WebView2");
            let folder = data(&engine);
            if clean(&folder) {
                settings(&folder);
                safe::end(&engine, &folder);
            }
        }
        CloseHandle(engine);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_traces_and_keeps_the_rest() {
        let engine = std::env::temp_dir().join(format!("vz-traces-{}", std::process::id()));
        let d = data(&engine);
        std::fs::create_dir_all(d.join("Sessions")).unwrap();
        std::fs::create_dir_all(d.join("Network")).unwrap();
        for f in ["History", "Top Sites", "Sessions/Session_1", "Network/Cookies", "Web Data"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let old = json!({"keep": [1], "profile": {"content_settings": {"exceptions": {"site_engagement": {"https://a.example:443,*": 1}, "cookies": {}}}}});
        std::fs::write(d.join("Preferences"), old.to_string()).unwrap();
        // An open history means that the engine runs.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 3).open(d.join("History")).unwrap();
        assert!(!clean(&d) && d.join("Top Sites").exists());
        drop(held);
        assert!(clean(&d));
        settings(&d);
        assert!(!d.join("History").exists() && !d.join("Top Sites").exists() && !d.join("Sessions").exists());
        assert!(d.join("Network/Cookies").exists() && d.join("Web Data").exists());
        let new: Value = serde_json::from_slice(&std::fs::read(d.join("Preferences")).unwrap()).unwrap();
        assert_eq!((&new["history"]["saving_disabled"], &new["keep"][0]), (&json!(true), &json!(1)));
        assert_eq!(new["profile"]["content_settings"]["exceptions"], json!({"cookies": {}}));
        assert_eq!(new["devtools"]["preferences"]["welcome.show-welcome-tab"], "false");
        std::fs::remove_dir_all(engine).unwrap();
    }
    #[test]
    fn turns_the_welcome_page_off_once() {
        let mut new = json!({});
        assert!(no_welcome(&mut new) && !no_welcome(&mut new));
        let mut old = json!({"profile": {"n": 1}, "devtools": {"preferences": {"closeable-tabs": "{\"network\":true,\"welcome\":true}"}}});
        assert!(no_welcome(&mut old));
        let own = &old["devtools"]["preferences"];
        let tabs: Value = serde_json::from_str(own["closeable-tabs"].as_str().unwrap()).unwrap();
        assert_eq!(tabs, json!({"network": true, "welcome": false}));
        assert_eq!((&own["welcome.show-welcome-tab"], &old["profile"]["n"]), (&json!("false"), &json!(1)));
        assert!(!no_welcome(&mut json!([])) && !forget(&mut json!([])));
    }
}
