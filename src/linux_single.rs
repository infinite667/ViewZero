// A link from another app opens as a tab in the window that is already there, as on Windows.
// One normal window of each profile listens on a socket next to the profile's files.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_present(w: P);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
fn folder() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero")
}
// True when an open window has taken the address.
fn send(socket: &Path, url: &str) -> bool {
    let Ok(mut to) = UnixStream::connect(socket) else { return false };
    let _ = to.set_read_timeout(Some(Duration::from_secs(2)));
    let mut answer = [0; 2];
    writeln!(to, "{url}").is_ok() && to.read_exact(&mut answer).is_ok() && &answer == b"ok"
}
fn receive(listener: &UnixListener, open: impl Fn(String)) {
    for mut from in listener.incoming().flatten() {
        let _ = from.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if BufReader::new((&from).take(16384)).read_line(&mut line).is_err() {
            continue;
        }
        // A line cut short is not an address.
        let Some(url) = line.strip_suffix('\n').filter(|u| allowed(u)) else { continue };
        open(url.into());
        let _ = from.write_all(b"ok");
    }
}
// At the start. True when this process has nothing left to do.
pub fn handed_over() -> bool {
    !private() && requested().is_some_and(|url| send(&folder().join("open.sock"), &url))
}
unsafe extern "C" fn arrived(url: P) -> i32 {
    let url = *Box::from_raw(url.cast::<String>());
    dispatch(Event::Open(url));
    gtk_window_present(WIN.get());
    0
}
// Waits in the background. If the listening window closes, another one takes its place.
pub fn listen() {
    if private() {
        return;
    }
    let folder = folder();
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&folder);
        let Ok(lock) = std::fs::File::create(folder.join("links.lock")) else { return };
        if lock.lock().is_err() {
            return;
        }
        let socket = folder.join("open.sock");
        let _ = std::fs::remove_file(&socket);
        let Ok(listener) = UnixListener::bind(&socket) else { return };
        receive(&listener, |url| unsafe {
            g_idle_add(arrived, Box::into_raw(Box::new(url)).cast());
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_link_reaches_the_open_window() {
        let socket = std::env::temp_dir().join(format!("vz-open-{}", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        assert!(!send(&socket, "https://example.com/"));
        let listener = UnixListener::bind(&socket).unwrap();
        let (got, urls) = std::sync::mpsc::channel();
        std::thread::spawn(move || receive(&listener, move |u| got.send(u).unwrap()));
        assert!(send(&socket, "https://example.com/a?b=1"));
        assert_eq!(urls.recv().unwrap(), "https://example.com/a?b=1");
        assert!(!send(&socket, "javascript:alert(1)"));
        std::fs::remove_file(socket).unwrap();
    }
}
