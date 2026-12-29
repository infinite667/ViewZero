// Links that open another app, such as mail. ViewZero always asks first, as on Windows.
use super::*;
#[link(name = "gio-2.0")]
extern "C" {
    fn g_app_info_get_default_for_uri_scheme(scheme: Str) -> P;
    fn g_app_info_get_display_name(app: P) -> Str;
    fn g_app_info_launch_default_for_uri(uri: Str, context: P, error: P) -> i32;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
// The same list as in outside.rs: pages have no business with these.
const NEVER: [&str; 43] = [
    "about", "afp", "blob", "chrome", "chrome-extension", "data", "devtools", "disk", "disks", "edge",
    "extension", "file", "filesystem", "hcp", "http", "https", "ie.http", "javascript", "ldap", "magnet",
    "mhtml", "mk", "ms-cxh", "ms-cxh-full", "ms-help", "ms-its", "ms-msdt", "ms-officecmd", "nntp", "res",
    "search", "search-ms", "shell", "vbscript", "view-source", "viewzero", "viewzero-add", "viewzero-save",
    "vnd.ms.radio", "ws", "wss", "ftp", "its",
];
fn scheme(url: &str) -> Option<String> {
    let s = url.split_once(':')?.0;
    let good = s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    (good && s.len() > 1).then(|| s.to_ascii_lowercase())
}
// Whether this is a link that another app may get.
pub fn link(url: &str) -> bool {
    url.len() <= 8000
        && !url.chars().any(char::is_control)
        && scheme(url).is_some_and(|s| !NEVER.contains(&s.as_str()))
}
thread_local! {
    // One question at a time, so a page cannot pile them up.
    static ASKING: Cell<bool> = const { Cell::new(false) };
}
// Asked a moment later, after the engine is done with the link.
pub unsafe fn offer(url: String) {
    if !ASKING.replace(true) {
        g_idle_add(ask, Box::into_raw(Box::new(url)).cast());
    }
}
unsafe extern "C" fn ask(data: P) -> i32 {
    let url = Box::from_raw(data as *mut String);
    let kind = scheme(&url).unwrap_or_default();
    let app = g_app_info_get_default_for_uri_scheme(c(&kind).as_ptr());
    if app.is_null() {
        ask::tell(&format!("No app on this PC can open \"{kind}\" links."));
    } else {
        let name: String = string(g_app_info_get_display_name(app)).chars().filter(|c| !c.is_control()).take(60).collect();
        g_object_unref(app);
        let text = format!("Open {name}?\n\nThis page wants to open a \"{kind}\" link. Only agree if you expected this.");
        if ask::ask(&text, "Open", "Cancel", Kind::Careful) {
            g_app_info_launch_default_for_uri(c(&url).as_ptr(), NIL, NIL);
        }
    }
    ASKING.set(false);
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_links_for_other_apps() {
        assert!(link("mailto:a@example.com"));
        assert!(!link("https://example.com"));
        assert!(!link("file:///etc/passwd"));
        assert!(!link("javascript:alert(1)"));
    }
}
