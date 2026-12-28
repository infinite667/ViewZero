// What the filter lists say about an address, a new window or a box on a page. Windows and Linux
// share this. Each keeps the engine and downloads the lists in its own way.
use adblock::{request::Request, Engine, FilterSet};
pub const MAX: usize = 6 * 1024 * 1024;
pub fn blocks(engine: &Engine, uri: &str, origin: &str, kind: &str, method: &str) -> bool {
    Request::new(uri, origin, kind, method).is_ok_and(|r| engine.check_network_request(&r).should_block())
}
// A new window is unwanted when a pop-up rule names it, or when its whole host is blocked.
pub fn popup(engine: &Engine, uri: &str, origin: &str) -> bool {
    let root = url::Url::parse(uri).ok().and_then(|u| u.join("/").ok());
    blocks(engine, uri, origin, "popup", "GET")
        || root.is_some_and(|u| blocks(engine, u.as_str(), origin, "other", "GET"))
}
pub fn selectors(engine: &Engine, uri: &str, classes: &[String], ids: &[String]) -> Vec<String> {
    let res = engine.url_cosmetic_resources(uri);
    let mut out = if res.generichide {
        vec![]
    } else {
        engine.hidden_class_id_selectors(classes, ids, &res.exceptions)
    };
    out.extend(res.hide_selectors);
    out.retain(|s| {
        s.len() <= 384
            && !s.contains(['{', '}', '@', ';', '\\', '\n', '\r'])
            && !s.to_ascii_lowercase().contains("url(")
    });
    out.truncate(350);
    out
}
// The version of a downloaded list, or nothing when it does not look like that list.
pub fn version(text: &str, title: &str) -> Option<String> {
    if !(300_000..=MAX).contains(&text.len())
        || !text.starts_with("[Adblock Plus ")
        || text.contains('\0')
        || text.lines().any(|l| l.len() > 32768)
    {
        return None;
    }
    if !text
        .lines()
        .take(10)
        .any(|l| l.strip_prefix("! Title: ") == Some(title))
    {
        return None;
    }
    let v = text
        .lines()
        .take(10)
        .find_map(|l| l.strip_prefix("! Version: "))?;
    (v.len() == 12
        && v.bytes().all(|b| b.is_ascii_digit())
        && text.lines().take(10_000).count() == 10_000)
        .then(|| v.into())
}
// EasyList, EasyPrivacy and ViewZero's own rules. Nothing when a short test fails.
pub fn build(a: String, b: String) -> Option<Engine> {
    crate::suffixes::ready();
    let mut set = FilterSet::new(false);
    set.add_filter_list(a, Default::default());
    set.add_filter_list(b, Default::default());
    set.add_filter_list(include_str!("../assets/extra.txt").into(), Default::default());
    let engine = Engine::new_with_filter_set(set);
    let right = [
        ("https://ads.doubleclick.net/pagead/ad.js", true),
        ("https://www.google-analytics.com/analytics.js", true),
        ("https://www.example.org/main.js", false),
    ]
    .iter()
    .all(|(url, block)| blocks(&engine, url, "https://www.example.org/", "script", "GET") == *block);
    right.then_some(engine)
}
