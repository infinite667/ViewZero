// What Windows and Linux both need to know about an extension: its version and what it may do.
use serde_json::Value;
// The store names each extension with 32 letters from a to p.
pub fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}
pub fn numbers(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}
// Chrome allows one to four numbers with dots. The maker of an extension writes this text, and it
// becomes the name of a folder.
pub fn proper(version: &str) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() <= 4 && parts.iter().all(|p| (1..=9).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}
// What the extension may do, in words.
pub fn asks(m: &Value) -> Vec<&str> {
    let mut all: Vec<&str> = vec![];
    for list in ["permissions", "host_permissions"] {
        all.extend(m[list].as_array().into_iter().flatten().filter_map(Value::as_str));
    }
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        all.extend(script["matches"].as_array().into_iter().flatten().filter_map(Value::as_str));
    }
    all
}
// What a newer version can do that the old one could not.
pub fn gained(old: &Value, new: &Value) -> Vec<String> {
    let host = |p: &str| p.split_once("://").map(|(_, r)| r.split('/').next().unwrap_or("").to_owned());
    let had = asks(old);
    let hosts: Vec<_> = had.iter().filter_map(|p| host(p)).collect();
    let all = had.contains(&"<all_urls>") || hosts.iter().any(|h| h == "*");
    let more: Vec<_> = asks(new)
        .into_iter()
        .filter(|p| match host(p) {
            Some(h) => !all && !hosts.contains(&h),
            None if *p == "<all_urls>" => !all,
            None => !had.contains(p),
        })
        .collect();
    let mut out = access(&serde_json::json!({ "permissions": more }));
    out.retain(|s| s != HARMLESS);
    out
}
const HARMLESS: &str = "Nothing that needs a warning";
pub fn access(m: &Value) -> Vec<String> {
    let all = asks(m);
    let mut out = vec![];
    let mut sites: Vec<&str> = all
        .iter()
        .filter_map(|p| p.split_once("://").map(|(_, r)| r.split('/').next().unwrap_or("")))
        .collect();
    sites.sort_unstable();
    sites.dedup();
    if all.contains(&"<all_urls>") || sites.contains(&"*") {
        out.push("Read and change everything on all websites".to_string());
    } else if sites.len() == 1 {
        out.push(format!("Read and change everything on {}", sites[0].trim_start_matches("*.")));
    } else if !sites.is_empty() {
        out.push(format!("Read and change everything on {} websites", sites.len()));
    }
    for (key, words) in [
        ("debugger", "Control the browser"),
        ("nativeMessaging", "Work with other programs on this PC"),
        ("history", "See and change your browsing history"),
        ("tabs", "See the addresses of your open tabs"),
        ("webNavigation", "See which pages you visit"),
        ("cookies", "Read cookies, which keep you signed in"),
        ("clipboardRead", "Read what you copy"),
        ("bookmarks", "See and change bookmarks"),
        ("downloads", "Manage downloads"),
        ("proxy", "Change how you connect to the internet"),
        ("privacy", "Change privacy settings"),
        ("management", "Manage other extensions"),
        ("geolocation", "Know your location"),
        ("declarativeNetRequest", "Block content on pages"),
    ] {
        if all.contains(&key) {
            out.push(words.into());
        }
    }
    if out.is_empty() {
        out.push(HARMLESS.into());
    }
    out
}
pub fn offers(answer: &str, old: &[(String, Vec<u32>)]) -> Option<Vec<String>> {
    if !answer.contains("<gupdate") {
        return None;
    }
    let value = |s: &str, name: &str| {
        Some(s.split_once(&format!(" {name}=\""))?.1.split_once('"')?.0.to_owned())
    };
    let apps = answer.split("<app ").skip(1).filter_map(|app| {
        let id = value(&format!(" {app}"), "appid")?;
        let version = numbers(&value(app.split_once("<updatecheck")?.1, "version")?);
        old.iter().any(|(i, v)| *i == id && *v < version).then_some(id)
    });
    Some(apps.collect())
}
// The extension that a page of the Chrome Web Store is about.
pub fn offered(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || u.host_str() != Some("chromewebstore.google.com") {
        return None;
    }
    let mut parts = u.path_segments()?;
    if parts.next() != Some("detail") {
        return None;
    }
    parts.find(|p| valid(p)).map(str::to_owned)
}
pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_store_pages() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        let page = format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en");
        assert_eq!(offered(&page).as_deref(), Some(id));
        for bad in [
            format!("https://chromewebstore.google.com.evil.example/detail/x/{id}"),
            format!("http://chromewebstore.google.com/detail/x/{id}"),
            format!("https://chromewebstore.google.com/search/{id}"),
            "https://chromewebstore.google.com/detail/x/short".into(),
        ] {
            assert_eq!(offered(&bad), None, "{bad}");
        }
    }
    #[test]
    fn finds_newer_versions() {
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        let old = vec![(a.clone(), vec![1, 9]), (b.clone(), vec![2, 0])];
        let app = |id: &str, check: &str| format!("<app appid=\"{id}\" status=\"ok\"><updatecheck {check}/></app>");
        let one = app(&a, "codebase=\"https://x\" status=\"ok\" version=\"1.10\"");
        let answer = format!("<?xml version=\"1.0\"?><gupdate>{one}{}</gupdate>", app(&b, "status=\"noupdate\""));
        assert_eq!(offers(&answer, &old), Some(vec![a]));
        assert_eq!(offers("<html>", &old), None);
    }
    #[test]
    fn explains_access() {
        let m = serde_json::json!({"permissions": ["storage", "tabs"], "host_permissions": ["*://*/*"]});
        assert_eq!(access(&m), ["Read and change everything on all websites", "See the addresses of your open tabs"]);
        let m = serde_json::json!({"content_scripts": [{"matches": ["https://*.a.com/*"]}]});
        assert_eq!(access(&m), ["Read and change everything on a.com"]);
        assert_eq!(access(&serde_json::json!({})), ["Nothing that needs a warning"]);
        let site = |s: &str| serde_json::json!({"permissions": ["storage"], "host_permissions": [s]});
        let (one, two, all) = (site("https://a.com/*"), site("https://b.com/x/*"), site("*://*/*"));
        assert!(gained(&all, &one).is_empty() && gained(&one, &one).is_empty());
        assert_eq!(gained(&one, &two), ["Read and change everything on b.com"]);
        assert_eq!(gained(&one, &all), ["Read and change everything on all websites"]);
        // All parts of a site are more than the one address.
        assert_eq!(gained(&one, &m), ["Read and change everything on a.com"]);
        assert!(gained(&m, &m).is_empty());
        assert_eq!(gained(&one, &serde_json::json!({"permissions": ["cookies"]})), ["Read cookies, which keep you signed in"]);
    }
}
