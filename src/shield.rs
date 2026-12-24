#[cfg(any(not(windows), test))]
use std::sync::OnceLock;
#[cfg(any(not(windows), test))]
pub fn webkit_rules() -> String {
    let mut list=domains().iter().map(|d|format!(r#"{{"trigger":{{"url-filter":"^https?://([^/]*\\.)?{}[:/]","resource-type":["image","style-sheet","script","font","media","raw","svg-document","popup"]}},"action":{{"type":"block"}}}}"#,d.replace('.',r"\\."))).collect::<Vec<_>>();
    list.extend(outside().map(|d|format!(r#"{{"trigger":{{"url-filter":"^https?://([^/]*\\.)?{}[:/]","load-type":["third-party"]}},"action":{{"type":"block"}}}}"#,d.replace('.',r"\\."))));
    list.extend(parts().map(|d| format!(r#"{{"trigger":{{"url-filter":"^https?://([^/]*\\.)?{}[:/]","load-type":["third-party"],"resource-type":["image","script","raw"]}},"action":{{"type":"block"}}}}"#, d.replace('.', r"\\."))));
    // The choice of cookies must keep working, also where it is served by a company from the list.
    list.push(r#"{"trigger":{"url-filter":"^https?://cmp\\.inmobi\\.com[:/]"},"action":{"type":"ignore-previous-rules"}}"#.into());
    list.push(r#"{"trigger":{"url-filter":"^https?://[^/]+/","load-type":["third-party"],"resource-type":["document"],"if-domain":["*doubleclick.net","*googlesyndication.com"]},"action":{"type":"block"}}"#.into());
    format!("[{}]", list.join(","))
}
#[cfg(any(not(windows), test))]
pub fn domains() -> &'static [&'static str] {
    static LIST: OnceLock<Vec<&str>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../assets/blocked.txt")
            .lines()
            .filter(|s| !s.is_empty())
            .collect()
    })
}
// The plain host rules of the shared list. They apply to requests from other sites only.
#[cfg(any(not(windows), test))]
fn outside() -> impl Iterator<Item = &'static str> {
    include_str!("../assets/extra.txt")
        .lines()
        .filter_map(|l| l.strip_prefix("||")?.strip_suffix("^$third-party"))
}
// The ones that stop what a page loads, but not a link to the company's own site.
#[cfg(any(not(windows), test))]
fn parts() -> impl Iterator<Item = &'static str> {
    include_str!("../assets/extra.txt")
        .lines()
        .filter_map(|l| l.strip_prefix("||")?.strip_suffix("^$third-party,script,xmlhttprequest,image,subdocument,ping"))
}
#[cfg(windows)]
pub use crate::rules::hostname;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_order() {
        assert!(domains().windows(2).all(|w| w[0] < w[1]));
    }
    #[test]
    fn webkit_list() {
        let list: Vec<serde_json::Value> = serde_json::from_str(&webkit_rules()).unwrap();
        assert_eq!(list.len(), domains().len() + outside().count() + parts().count() + 2);
        assert!(list.iter().any(|r| r["trigger"]["url-filter"]
            == r"^https?://([^/]*\.)?ads\.tiktok\.com[:/]"
            && r["trigger"]["load-type"][0] == "third-party"));
    }
    #[test]
    fn outside_rules() {
        assert!(outside().count() > 80 && parts().count() > 55);
        assert!(outside().chain(parts()).all(|d| d.contains('.')
            && d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')));
    }
}
