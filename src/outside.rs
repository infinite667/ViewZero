// Links that open another app, such as the Microsoft Store. ViewZero always asks first, and then
// hands the link to Windows itself, so the web engine never opens anything.
use super::*;
use std::collections::HashSet;
use windows_sys::Win32::{
    System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ},
    UI::Shell::{AssocQueryStringW, ShellExecuteW},
};
pub const ASK: u32 = WM_APP + 23;
const LONGEST: usize = 8000;
// Pages have no business with these: they run code, read files, belong to a browser, or are known
// from attacks on Windows. Magnet links have their own question.
const NEVER: [&str; 43] = [
    "about", "afp", "blob", "chrome", "chrome-extension", "data", "devtools", "disk", "disks", "edge",
    "extension", "file", "filesystem", "hcp", "http", "https", "ie.http", "javascript", "ldap", "magnet",
    "mhtml", "mk", "ms-cxh", "ms-cxh-full", "ms-help", "ms-its", "ms-msdt", "ms-officecmd", "nntp", "res",
    "search", "search-ms", "shell", "vbscript", "view-source", "viewzero", "viewzero-add", "viewzero-save",
    "vnd.ms.radio", "ws", "wss", "ftp", "its",
];
struct Wish {
    web: ICoreWebView2,
    url: String,
    from: String,
    clicked: bool,
}
thread_local! {
    static WISH: RefCell<Option<Wish>> = const { RefCell::new(None) };
    // Sites that got a "no" without a click. They need a click to ask again.
    static REFUSED: RefCell<HashSet<String>> = RefCell::default();
}
fn scheme(url: &str) -> Option<String> {
    let s = url.split_once(':')?.0;
    let good = s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    (good && s.len() > 1).then(|| s.to_ascii_lowercase())
}
// Whether this is a link that another app may get.
pub fn link(url: &str) -> bool {
    url.len() <= LONGEST
        && !url.chars().any(char::is_control)
        && scheme(url).is_some_and(|s| !NEVER.contains(&s.as_str()))
}
// The app receives the link on a command line, so nothing in it may end the argument.
fn tidy(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%|".contains(c) {
            out.push(c);
        } else {
            let mut b = [0; 4];
            for b in c.encode_utf8(&mut b).bytes() {
                out += &format!("%{b:02X}");
            }
        }
    }
    out
}
// What Windows knows about the app for a kind of link or file. 2: the program. 4: its name.
pub fn known(kind: &str, what: i32) -> Option<String> {
    let mut buf = [0u16; 520];
    let mut n = buf.len() as u32;
    // 0x40: do not fall back to the "unknown file type" entry.
    let code = unsafe {
        AssocQueryStringW(0x40, what, wide(kind).as_ptr(), null(), buf.as_mut_ptr(), &mut n)
    };
    (code == 0 && n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}
// Only what an app registered as a kind of link. Other names in that place are file types.
fn registered(scheme: &str) -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            wide(scheme).as_ptr(),
            windows::core::w!("URL Protocol").0,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
fn name(scheme: &str) -> String {
    known(scheme, 4)
        .map(|n| n.chars().filter(|c| !c.is_control()).take(60).collect::<String>())
        .filter(|n| !n.trim().is_empty() && !n.starts_with('@'))
        .unwrap_or_else(|| format!("the app for \"{scheme}\" links"))
}
// A page wants to open a link. "from" is the site that asks, which can be a frame in the page.
pub fn offer(web: &ICoreWebView2, url: &str, from: &str, clicked: bool) {
    // One question at a time, so a page cannot pile them up.
    if !link(url) || WISH.with_borrow(|w| w.is_some()) {
        return;
    }
    WISH.replace(Some(Wish { web: web.clone(), url: url.into(), from: from.into(), clicked }));
    unsafe {
        PostMessageW(hwnd(), ASK, 0, 0);
    }
}
pub fn ask() {
    let Some(w) = WISH.with_borrow(|w| {
        w.as_ref().map(|w| (w.web.clone(), w.url.clone(), w.from.clone(), w.clicked))
    }) else {
        return;
    };
    decide(w);
    WISH.take();
}
fn decide((web, url, from, clicked): (ICoreWebView2, String, String, bool)) {
    // A page in the background never gets to ask.
    if actions::page().as_ref() != Some(&web) {
        return;
    }
    let site = permit::site(&from).or_else(|| permit::site(&actions::address())).unwrap_or_default();
    if !clicked && REFUSED.with_borrow(|r| r.contains(&site)) {
        return;
    }
    let scheme = scheme(&url).unwrap_or_default();
    if !registered(&scheme) {
        if clicked {
            actions::alert(&format!("No app for this link\n\nNo app on this PC opens \"{scheme}\" links."));
        }
        return;
    }
    let host = site.split_once("://").map_or("This page", |s| s.1);
    let app = name(&scheme);
    if !question::site(
        &format!("Open {app}?\n\n{host} wants to open a link in this app. Only agree if you expected this."),
        "Open",
        "Cancel",
        actions::Kind::Careful,
    ) {
        if !clicked {
            REFUSED.with_borrow_mut(|r| r.insert(site));
        }
        return;
    }
    let done = unsafe {
        ShellExecuteW(hwnd(), null(), wide(&tidy(&url)).as_ptr(), null(), null(), SW_SHOWNORMAL)
    };
    if done as isize <= 32 {
        actions::alert("The other app could not be opened.");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_links_of_other_apps() {
        for good in ["ms-windows-store://pdp/?productid=9n8g7tscl18r", "claude://login?code=a", "mailto:a@b.c", "Slack://x"] {
            assert!(link(good), "{good}");
        }
        for bad in [
            "https://a.b", "HTTP://a.b", "javascript:alert(1)", "File:///c:/x", "search-ms:query=x", "ms-msdt:/id", "magnet:?xt=urn:btih:a",
            "C:\\Windows\\x.exe", "\\\\server\\x", "no scheme", ":x", "1a:x", "a b:x", "claude://a\nb", "viewzero-add:x", "",
        ] {
            assert!(!link(bad), "{bad}");
        }
        assert!(!link(&format!("claude://{}", "a".repeat(LONGEST))));
    }
    #[test]
    fn nothing_ends_the_argument() {
        assert_eq!(tidy("claude://a?b=\" --run \\x&c=%20|é"), "claude://a?b=%22%20--run%20%5Cx&c=%20|%C3%A9");
    }
    #[test]
    fn a_file_type_is_not_a_link() {
        assert!(registered("ms-settings"));
        assert!(!registered("exefile"));
        assert!(!registered("viewzero-nothing"));
    }
}
