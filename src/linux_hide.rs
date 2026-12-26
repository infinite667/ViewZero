// Hides the boxes that adverts leave behind, with the general rules of EasyList, and keeps that
// list up to date. Blocking of requests is not changed by the list.
use super::*;
use std::{collections::HashSet, path::PathBuf, sync::atomic::{AtomicBool, Ordering}, time::Duration};

const BUNDLED: &[u8] = include_bytes!("../assets/easylist.txt.gz");
const SOURCE: &str = "https://easylist.to/easylist/easylist.txt";
static BUSY: AtomicBool = AtomicBool::new(false);
thread_local! {
    static SHEET: Cell<P> = const { Cell::new(NIL) };
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_style_sheet_new(source: Str, frames: i32, level: i32, allow: P, block: P) -> P;
    fn webkit_user_content_manager_add_style_sheet(manager: P, sheet: P);
    fn webkit_user_content_manager_remove_all_style_sheets(manager: P);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
fn file() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/easylist.txt")
}
// The list that came with ViewZero, unpacked by the gzip of the system.
fn bundled() -> Option<String> {
    use std::{io::Write, process::{Command, Stdio}};
    let mut gzip = Command::new("gzip").arg("-dc").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let mut input = gzip.stdin.take()?;
    let feed = std::thread::spawn(move || input.write_all(BUNDLED));
    let out = gzip.wait_with_output().ok()?;
    feed.join().ok()?.ok()?;
    String::from_utf8(out.stdout).ok()
}
// One CSS rule for each selector, so that one the browser cannot read does not take others with it.
fn css(list: &str) -> String {
    let kept: HashSet<&str> = list.lines().filter_map(|l| l.split_once("#@#").map(|r| r.1)).collect();
    list.lines()
        .filter_map(|l| l.strip_prefix("##"))
        // Braces could end the rule early, and the last forms are not CSS.
        .filter(|s| !kept.contains(s) && !s.contains(['{', '}']) && !s.contains("/*") && !s.contains(":-abp-") && !s.contains("+js("))
        .map(|s| format!("{s}{{display:none!important}}\n"))
        .collect()
}
unsafe fn sheet() -> P {
    if SHEET.get().is_null() {
        let list = std::fs::read_to_string(file()).ok().or_else(bundled).unwrap_or_default();
        SHEET.set(webkit_user_style_sheet_new(c(&css(&list)).as_ptr(), 0, 0, NIL, NIL));
    }
    SHEET.get()
}
pub unsafe fn apply(manager: P) {
    webkit_user_content_manager_remove_all_style_sheets(manager);
    if blocking() && vault::page::pref("hide", true) {
        webkit_user_content_manager_add_style_sheet(manager, sheet());
    }
    crate::platform::ext::apply(manager);
}
pub unsafe fn refresh() {
    VIEWS.with_borrow(|views| {
        for &view in views {
            apply(webkit_web_view_get_user_content_manager(view));
        }
    });
}
pub fn status() -> String {
    if BUSY.load(Ordering::Relaxed) {
        return "Downloading now".into();
    }
    match std::fs::metadata(file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()) {
        Some(age) => format!("Downloaded {} days ago", age.as_secs() / 86400),
        None => "Bundled list".into(),
    }
}
// Downloads in the background. A file that does not look like the list is thrown away.
pub fn update(manual: bool) {
    let target = file();
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let part = target.with_extension("part");
        let ok = target.parent().is_some_and(|f| std::fs::create_dir_all(f).is_ok())
            && std::process::Command::new("curl")
                .args(["-fsSL", "--proto", "=https", "--max-time", "90", "--max-filesize", "20000000", "-o"])
                .arg(&part)
                .arg(SOURCE)
                .status()
                .is_ok_and(|s| s.success())
            && std::fs::read_to_string(&part).is_ok_and(|t| t.starts_with("[Adblock") && t.len() > 100_000)
            && std::fs::rename(&part, &target).is_ok();
        let _ = std::fs::remove_file(&part);
        BUSY.store(false, Ordering::Relaxed);
        // Back to the thread of the window. 0 is silent.
        let result: usize = if ok { 1 } else if manual { 2 } else { 0 };
        unsafe { g_idle_add(done, result as P) };
    });
}
unsafe extern "C" fn done(result: P) -> i32 {
    if result as usize == 1 {
        // Built again from the new file when next needed.
        SHEET.set(NIL);
        refresh();
        toast("Filter list updated");
    } else if result as usize == 2 {
        extra::alert("The filter list could not be downloaded.");
    }
    0
}
// Every four days, as on Windows.
pub fn check() {
    let fresh = std::fs::metadata(file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a < Duration::from_secs(4 * 86400));
    if vault::page::pref("lists", true) && !fresh {
        update(false);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn keeps_only_general_rules() {
        let list = "##.ad\n##.kept\nsite.com#@#.kept\nsite.com##.own\n##a{}b\n||x.com^";
        assert_eq!(super::css(list), ".ad{display:none!important}\n");
        assert!(super::bundled().is_some_and(|t| t.starts_with("[Adblock")));
    }
}
