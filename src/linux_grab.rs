// What grab.rs needs from Linux, and the way from the page to it and back to the window.
use super::*;
use std::{
    ffi::OsStr,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
#[link(name = "gstreamer-1.0")]
extern "C" {
    fn gst_init_check(argc: P, argv: P, error: P) -> i32;
    fn gst_object_unref(p: P);
    fn gst_parse_launch(s: Str, error: *mut *mut extra::GError) -> P;
    fn gst_bin_get_by_name(bin: P, name: Str) -> P;
    fn gst_element_set_state(p: P, state: i32) -> i32;
    fn gst_element_get_bus(p: P) -> P;
    fn gst_bus_timed_pop_filtered(bus: P, wait: u64, kinds: u32) -> P;
    fn gst_mini_object_unref(p: P);
    fn gst_message_get_structure(m: P) -> P;
    fn gst_util_set_object_arg(o: P, name: Str, value: Str);
}
extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}
pub const QJS: (&str, &str) = ("qjs-linux-x86_64", "a3ccc5e977de30b9441a9100fa07479f2e307330d9df6cd62dec0ea7e14393cb");
// Every Linux that can play a video in ViewZero reads this one.
pub const SOUND: &str = "ba[ext=webm]/ba[ext=m4a]/ba";

// The small file needs the Python of the computer. Where that is too old, the large one brings its own.
pub fn ytdlp() -> &'static str {
    static NAME: OnceLock<&str> = OnceLock::new();
    NAME.get_or_init(|| {
        let new = Command::new("python3").args(["-c", "import sys, ssl; sys.exit(sys.version_info < (3, 11))"]).stderr(Stdio::null()).status();
        if new.is_ok_and(|s| s.success()) { "yt-dlp" } else { "yt-dlp_linux" }
    })
}
pub fn home() -> PathBuf {
    persons::roots().0.join("viewzero/tools")
}
pub fn downloads() -> Option<PathBuf> {
    let folder = downloads::folder();
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}
pub fn runnable(file: &Path) {
    let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o700));
}
pub fn program(file: &Path) -> Command {
    if file.file_name() == Some(OsStr::new("yt-dlp")) {
        let mut c = Command::new("python3");
        c.arg("-I").arg(file);
        return c;
    }
    Command::new(file)
}
pub fn spawn(c: &mut Command) -> std::io::Result<Child> {
    c.process_group(0).spawn()
}
pub fn get(host: &str, route: &str, most: usize) -> Option<Vec<u8>> {
    let mut c = Command::new("curl");
    c.args(["--silent", "--fail", "--location", "--proto", "=https", "--connect-timeout", "15", "--max-time", "600"]);
    c.args(["--max-filesize", &most.to_string(), "--user-agent", "ViewZero", &format!("https://{host}{route}")]);
    c.output().ok().filter(|o| o.status.success() && o.stdout.len() <= most).map(|o| o.stdout)
}
pub fn sha256(data: &[u8]) -> Option<String> {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    child.stdin.take()?.write_all(data).ok()?;
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    child.wait().ok()?;
    out.get(..64).map(String::from)
}
static WAITING: AtomicBool = AtomicBool::new(false);
pub fn teller() -> Box<dyn Fn() + Send + Sync> {
    Box::new(|| {
        if !WAITING.swap(true, Ordering::AcqRel) {
            unsafe { g_idle_add(news, NIL) };
        }
    })
}
// yt-dlp starts more programs. They all end together.
#[derive(Clone)]
pub struct Group(i32);
impl Group {
    pub fn of(child: &Child) -> Self {
        Self(child.id() as i32)
    }
    pub fn end(&self) {
        unsafe { kill(-self.0, 9) };
    }
}
pub fn to_mp3(from: &Path, to: &Path, rate: u32) -> Option<()> {
    unsafe {
        gst_init_check(NIL, NIL, NIL);
        let text = format!(
            "filesrc name=from ! decodebin ! audioconvert ! audioresample ! audio/x-raw,channels=2 ! lamemp3enc target=bitrate cbr=true bitrate={rate} ! filesink name=to"
        );
        let line = gst_parse_launch(c(&text).as_ptr(), std::ptr::null_mut());
        if line.is_null() {
            return None;
        }
        for (name, file) in [(c"from", from), (c"to", to)] {
            let part = gst_bin_get_by_name(line, name.as_ptr());
            if part.is_null() {
                gst_object_unref(line);
                return None;
            }
            gst_util_set_object_arg(part, c"location".as_ptr(), c(&file.to_string_lossy()).as_ptr());
            gst_object_unref(part);
        }
        let bus = gst_element_get_bus(line);
        // 4: playing. 1: the end, 2: an error.
        gst_element_set_state(line, 4);
        let ended = gst_bus_timed_pop_filtered(bus, 3_600_000_000_000, 3);
        let good = !ended.is_null() && gst_message_get_structure(ended).is_null();
        gst_element_set_state(line, 1);
        gst_object_unref(bus);
        gst_object_unref(line);
        if !ended.is_null() {
            gst_mini_object_unref(ended);
        }
        if !good {
            return None;
        }
    }
    std::fs::metadata(to).is_ok_and(|m| m.len() > 0).then_some(())
}

// ---- The page and the window
pub fn wanted() -> bool {
    super::vault::page::pref("youtube", true)
}
pub fn page(url: &str) {
    if crate::grab::here(url) && wanted() {
        crate::grab::prepare();
    }
}
pub unsafe fn order(order: &str, page: &str) {
    if let Some(wish) = crate::grab::wish(order, page).filter(|_| wanted()) {
        crate::grab::start(wish);
        g_idle_add(show, NIL);
    }
}
unsafe extern "C" fn show(_: P) -> i32 {
    downloads::show();
    0
}
unsafe extern "C" fn news(_: P) -> i32 {
    WAITING.store(false, Ordering::Release);
    let (files, said) = crate::grab::news();
    for file in files {
        downloads::keep(file);
    }
    for text in said {
        toast(&text);
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_sums() {
        assert!(sha256(b"MZ").unwrap().starts_with("9b8db510ef42"));
    }
}
