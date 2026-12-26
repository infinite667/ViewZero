// Files on this PC. The person opens them from the file manager or by typing their place. A website
// can never lead here: the engines refuse that, and ViewZero takes such an address only from the
// person or from another file.
use url::Url;
// What the engines can show. Anything else would only be copied to Downloads.
const KINDS: [&str; 40] = [
    "html", "htm", "xhtml", "xht", "shtml", "mhtml", "mht", "svg", "xml", "pdf", "txt", "text", "log", "json", "css", "js", "mjs",
    "png", "jpg", "jpeg", "jfif", "gif", "webp", "avif", "bmp", "ico", "apng", "mp4", "m4v", "webm", "ogv", "mp3", "m4a", "aac",
    "wav", "ogg", "oga", "opus", "flac", "md",
];
fn kind(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}
fn known(name: &str) -> bool {
    KINDS.contains(&kind(name).as_str())
}
// The address of a file, as the engines write it.
pub fn local(s: &str) -> bool {
    super::clean(s)
        && s.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:"))
        && Url::parse(s).is_ok_and(|u| u.scheme() == "file" && u.username().is_empty() && known(u.path()))
}
// What can stand in a tab: a web address or a file.
pub fn opens(s: &str) -> bool {
    super::allowed(s) || local(s)
}
// From "C:\page.html", "/home/me/page.html" or "file:///…" to the address of that file.
pub fn address(typed: &str) -> Option<String> {
    let s = typed.trim().trim_matches('"');
    let drive = cfg!(windows) && s.len() > 3 && s.as_bytes()[0].is_ascii_alphabetic() && matches!(s.as_bytes()[1..3], [b':', b'\\' | b'/']);
    let url = if drive || cfg!(not(windows)) && s.starts_with('/') {
        Url::from_file_path(s).ok()?.to_string()
    } else if s.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:")) {
        Url::parse(s).ok()?.to_string()
    } else {
        return None;
    };
    local(&url).then_some(url)
}
// What another app or a file manager asks for at the start: an address or a file. Err names a file
// that no browser can show.
pub fn wanted(args: impl Iterator<Item = String>) -> Option<Result<String, String>> {
    for a in args.filter(|a| !a.starts_with("--")) {
        if opens(&a) {
            return Some(Ok(a));
        }
        // A page and its part, such as page.html#top, comes as an address and not as a file.
        let Ok(path) = std::path::absolute(&a) else { continue };
        if !path.is_file() {
            continue;
        }
        let url = Url::from_file_path(&path).ok().map(String::from).filter(|u| local(u));
        return Some(url.ok_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned()));
    }
    None
}
// The name of the file behind an address.
pub fn name(url: &str) -> String {
    let path = Url::parse(url).ok().and_then(|u| u.to_file_path().ok());
    path.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "File".into())
}
pub fn refusal(name: &str) -> String {
    let kind = kind(name);
    let what = if kind.is_empty() || kind.len() > 8 { "this kind of file".into() } else { format!("{} files", kind.to_uppercase()) };
    format!("ViewZero cannot show {what}.\n\nIt opens web pages, PDF files, pictures, text, music and videos.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_files_that_can_be_shown() {
        for good in ["file:///C:/a%20b/page.html", "FILE:///x/y.PDF", "file:///x/y.html?a=1#b", "file://server/share/y.png"] {
            assert!(local(good), "{good}");
        }
        for bad in ["file:///etc/passwd", "file:///C:/x.exe", "file:///C:/x.html\u{202e}", "https://a.example/x.html", "x.html", "file:///x.html.docx", "view-source:file:///x.html", ""] {
            assert!(!local(bad), "{bad}");
        }
        assert!(!super::super::allowed("file:///C:/a.html"));
        assert!(opens("https://a.example/") && opens("file:///C:/a.html") && !opens("javascript:1"));
    }
    #[test]
    fn typed_places() {
        #[cfg(windows)]
        for (typed, url) in [
            (r"C:\Users\x\a b.html", "file:///C:/Users/x/a%20b.html"),
            ("\"C:\\x\\100% ü.pdf\"", "file:///C:/x/100%25%20%C3%BC.pdf"),
            ("d:/x.svg", "file:///D:/x.svg"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(url));
        }
        #[cfg(not(windows))]
        assert_eq!(address("/home/x/a b.html").as_deref(), Some("file:///home/x/a%20b.html"));
        assert_eq!(address("file:///C:/x.html").as_deref(), Some("file:///C:/x.html"));
        for other in ["C:", r"C:\x.exe", "news", "a.html", "https://a.example/x.html", r"\\server\share\x.html"] {
            assert_eq!(address(other), None, "{other}");
        }
    }
    #[test]
    fn what_was_asked_for() {
        let dir = std::env::temp_dir().join(format!("viewzero-local-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (page, other) = (dir.join("my page #1.html"), dir.join("list.docx"));
        std::fs::write(&page, "x").unwrap();
        std::fs::write(&other, "x").unwrap();
        let ask = |a: &[&str]| wanted(a.iter().map(|s| s.to_string()));
        let url = ask(&["--open", &page.to_string_lossy()]).unwrap().unwrap();
        assert!(url.starts_with("file:///") && url.ends_with("/my%20page%20%231.html"), "{url}");
        assert_eq!(ask(&[&page.to_string_lossy()]).unwrap().unwrap(), url);
        assert_eq!(name(&url), "my page #1.html");
        assert_eq!(ask(&["--open", "https://a.example/"]), Some(Ok("https://a.example/".into())));
        assert_eq!(ask(&[&other.to_string_lossy()]), Some(Err("list.docx".into())));
        assert!(refusal("list.docx").contains("DOCX files"));
        assert_eq!(ask(&["--private", "--profile=2", "missing.html"]), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
