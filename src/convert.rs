// Turns EasyList, EasyPrivacy and ViewZero's own rules into the JSON that WebKit compiles into a
// fast filter. Pop-ups, boxes and the count are not in here. The filter engine decides those.
use std::fmt::Write;

// What a rule without a type applies to: all but the page itself and new windows.
const KINDS: [(&str, &[&str]); 11] = [
    ("script", &["script"]),
    ("image", &["image"]),
    ("stylesheet", &["style-sheet"]),
    ("font", &["font"]),
    ("media", &["media"]),
    ("object", &["other"]),
    ("other", &["other", "svg-document"]),
    ("xmlhttprequest", &["fetch"]),
    ("ping", &["ping"]),
    ("websocket", &["websocket"]),
    ("subdocument", &["document"]),
];
#[derive(Default)]
struct Rule<'a> {
    exception: bool,
    important: bool,
    // The exception covers everything on a page, not one request.
    page: bool,
    third: Option<bool>,
    exact: bool,
    on: Vec<&'a str>,
    off: Vec<&'a str>,
    only: Vec<&'a str>,
    never: Vec<&'a str>,
}
// None for a rule that has no meaning here.
fn options<'a>(list: &'a str, exception: bool) -> Option<Rule<'a>> {
    let mut r = Rule { exception, ..Rule::default() };
    let mut asked = false;
    for option in list.split(',') {
        let (no, name) = option.strip_prefix('~').map_or((false, option), |n| (true, n));
        let (name, value) = name.split_once('=').unwrap_or((name, ""));
        let name = match name {
            "xhr" => "xmlhttprequest",
            "css" => "stylesheet",
            "frame" => "subdocument",
            "beacon" => "ping",
            n => n,
        };
        match name {
            "third-party" | "3p" => r.third = Some(!no),
            "first-party" | "1p" => r.third = Some(no),
            "match-case" => r.exact = true,
            "important" => r.important = true,
            "domain" | "from" => {
                for d in value.split('|').filter(|d| !d.is_empty()) {
                    match d.strip_prefix('~') {
                        Some(d) => r.never.push(d),
                        None => r.only.push(d),
                    }
                }
            }
            // These belong to the filter engine.
            "popup" | "generichide" | "ghide" | "elemhide" | "ehide" | "specifichide" | "genericblock" if !no => asked = true,
            "document" | "doc" if !no => {
                if exception {
                    r.page = true;
                } else {
                    asked = true;
                }
            }
            "popup" | "document" | "doc" | "all" => {}
            n if KINDS.iter().any(|k| k.0 == n) => {
                if no {
                    r.off.push(n);
                } else {
                    r.on.push(n);
                }
            }
            _ => return None,
        }
    }
    // Only for new windows, whole pages or boxes.
    if asked && r.on.is_empty() && !r.page {
        return None;
    }
    Some(r)
}
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '*' => out.push_str(".*"),
            // The end of a name: anything that cannot be part of one.
            '^' => out.push_str("[^a-z0-9_.%-]"),
            '.' | '+' | '?' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\' | '/' if c != '/' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
}
// WebKit knows a small part of regular expressions. Rules that need more are left out.
fn plain_regex(text: &str) -> Option<String> {
    let text = text.replace("\\/", "/").replace("\\d", "[0-9]").replace("\\w", "[a-z0-9_]").replace("\\-", "-");
    let odd = ["|", "{", "(?", "\\b", "\\s", "\\D", "\\W", "\\S"];
    (!odd.iter().any(|o| text.contains(o))).then_some(text)
}
// The patterns for one address. A separator at the end also stands for the end of the address.
fn patterns(text: &str) -> Option<Vec<String>> {
    if let Some(inner) = text.strip_prefix('/').and_then(|t| t.strip_suffix('/')).filter(|t| t.contains('\\') || t.contains('[')) {
        return Some(vec![plain_regex(inner)?]);
    }
    let mut out = String::new();
    let (mut text, mut host) = (text, false);
    if let Some(rest) = text.strip_prefix("||") {
        out.push_str("^[^:]+://+([^:/]+\\.)?");
        (text, host) = (rest, true);
    } else if let Some(rest) = text.strip_prefix('|') {
        out.push('^');
        text = rest;
    }
    let text = text.trim_start_matches('*').trim_end_matches('*');
    if text.is_empty() {
        return Some(vec![if out.is_empty() { ".*".into() } else { out }]);
    }
    if let Some(name) = text.strip_suffix('^') {
        escape(&mut out, name);
        // After a host there is always a slash or a port.
        if host && !name.contains(['/', '^', '*', '?']) {
            return Some(vec![out + "[/:]"]);
        }
        return Some(vec![format!("{out}[^a-z0-9_.%-]"), out + "$"]);
    }
    if let Some(name) = text.strip_suffix('|') {
        escape(&mut out, name);
        return Some(vec![out + "$"]);
    }
    escape(&mut out, text);
    Some(vec![out])
}
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}
fn listed(out: &mut String, name: &str, items: impl Iterator<Item = String>) {
    let items: Vec<String> = items.collect();
    let _ = write!(out, ",\"{name}\":[{}]", items.join(","));
}
// `extra` is what this one entry adds to the condition.
fn entry(r: &Rule, pattern: &str, kinds: Option<&[&str]>, extra: &str, out: &mut Vec<String>) {
    let mut s = format!("{{\"trigger\":{{\"url-filter\":{}", quoted(pattern));
    if r.exact {
        s.push_str(",\"url-filter-is-case-sensitive\":true");
    }
    if let Some(k) = kinds {
        listed(&mut s, "resource-type", k.iter().map(|k| quoted(k)));
    }
    match r.third {
        Some(true) => s.push_str(",\"load-type\":[\"third-party\"]"),
        Some(false) => s.push_str(",\"load-type\":[\"first-party\"]"),
        None => {}
    }
    // Only one of the two is possible. The sites that are named matter more.
    let site = |d: &&str| quoted(&format!("*{}", d.to_ascii_lowercase()));
    let known = |d: &&&str| d.is_ascii() && !d.ends_with(".*");
    if !r.only.is_empty() {
        let list: Vec<&str> = r.only.iter().filter(known).copied().collect();
        if list.is_empty() {
            return;
        }
        listed(&mut s, "if-domain", list.iter().map(site));
    } else if !r.never.is_empty() {
        let list: Vec<&str> = r.never.iter().filter(known).copied().collect();
        if !list.is_empty() {
            listed(&mut s, "unless-domain", list.iter().map(site));
        }
    }
    s.push_str(extra);
    let action = if r.exception { "ignore-previous-rules" } else { "block" };
    let _ = write!(s, "}},\"action\":{{\"type\":\"{action}\"}}}}");
    out.push(s);
}
fn convert(line: &str, blocks: &mut Vec<String>, strong: &mut Vec<String>, exceptions: &mut Vec<String>) {
    let line = line.trim();
    if line.is_empty() || line.starts_with(['!', '[']) || !line.is_ascii() || ["##", "#@#", "#?#", "#$#", "#@?#"].iter().any(|m| line.contains(m)) {
        return;
    }
    let (exception, body) = line.strip_prefix("@@").map_or((false, line), |b| (true, b));
    // The part behind the last "$" holds options, unless it is the end of a regular expression.
    let (address, list) = match body.rfind('$') {
        Some(i) if body[i + 1..].starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '~') && !body[i + 1..].contains('/') => (&body[..i], &body[i + 1..]),
        _ => (body, ""),
    };
    let rule = if list.is_empty() { Some(Rule { exception, ..Rule::default() }) } else { options(list, exception) };
    let Some(r) = rule else { return };
    let Some(patterns) = patterns(address) else { return };
    let out = if exception { exceptions } else if r.important { strong } else { blocks };
    if r.page {
        // A site where nothing is blocked.
        let host = address.trim_start_matches('|').trim_end_matches('^');
        if !host.is_empty() && !host.contains(['/', '*', '^']) {
            out.push(allow_site(host));
        }
        return;
    }
    let kinds: Option<Vec<&str>> = (!r.on.is_empty() || !r.off.is_empty()).then(|| {
        let named = KINDS.iter().filter(|k| if r.on.is_empty() { !r.off.contains(&k.0) } else { r.on.contains(&k.0) });
        let mut all: Vec<&str> = named.flat_map(|k| k.1.iter().copied()).collect();
        all.dedup();
        all
    });
    for p in &patterns {
        entry(&r, p, kinds.as_deref(), "", out);
    }
}
// Nothing is blocked on this site and its parts.
pub fn allow_site(host: &str) -> String {
    format!("{{\"trigger\":{{\"url-filter\":\".*\",\"if-domain\":[{}]}},\"action\":{{\"type\":\"ignore-previous-rules\"}}}}", quoted(&format!("*{host}")))
}
pub fn rules<'a>(lists: impl Iterator<Item = &'a str>) -> Vec<String> {
    let (mut blocks, mut strong, mut exceptions) = (vec![], vec![], vec![]);
    for list in lists {
        for line in list.lines() {
            convert(line, &mut blocks, &mut strong, &mut exceptions);
        }
    }
    // The page itself and new windows are never stopped here.
    let top = "{\"trigger\":{\"url-filter\":\".*\",\"resource-type\":[\"document\"],\"load-context\":[\"top-frame\"]},\"action\":{\"type\":\"ignore-previous-rules\"}}";
    let popup = "{\"trigger\":{\"url-filter\":\".*\",\"resource-type\":[\"popup\"]},\"action\":{\"type\":\"ignore-previous-rules\"}}";
    blocks.extend(exceptions);
    blocks.extend(strong);
    blocks.extend([top.into(), popup.into()]);
    blocks
}
#[cfg(test)]
mod tests {
    use super::*;
    fn one(line: &str) -> Vec<serde_json::Value> {
        let mut all: Vec<_> = rules([line].into_iter()).iter().map(|r| serde_json::from_str(r).unwrap()).collect();
        all.truncate(all.len() - 2);
        all
    }
    #[test]
    fn reads_rules() {
        let r = one("||t.co^$third-party,script,domain=a.com|b.org");
        assert_eq!(r[0]["trigger"]["url-filter"], r"^[^:]+://+([^:/]+\.)?t\.co[/:]");
        assert_eq!(r[0]["trigger"]["if-domain"][1], "*b.org");
        assert_eq!(r[0]["trigger"]["load-type"][0], "third-party");
        assert_eq!(r[0]["trigger"]["resource-type"][0], "script");
        let r = one("-ad-banner.");
        assert_eq!((r[0]["trigger"]["url-filter"].as_str(), r[0]["trigger"].get("resource-type")), (Some(r"-ad-banner\."), None));
        assert_eq!(one("||a.com/x^")[1]["trigger"]["url-filter"], r"^[^:]+://+([^:/]+\.)?a\.com/x$");
        assert_eq!(one("@@||a.com/x$image")[0]["action"]["type"], "ignore-previous-rules");
        assert_eq!(one("@@||a.com^$document")[0]["trigger"]["if-domain"][0], "*a.com");
        assert!(one("$popup,third-party,domain=a.com").is_empty());
        assert!(one("a.com##.ad").is_empty() && one("! note").is_empty() && one("||a.com^$csp=x").is_empty());
        assert_eq!(one(r"/\/[0-9]\/invoke\.js/$script")[0]["trigger"]["url-filter"], r"/[0-9]/invoke\.js");
        assert!(one(r"/a{3}\.js/").is_empty());
        let r = one("/ads/*$~script");
        assert_eq!(r[0]["trigger"]["url-filter"], "/ads/");
        assert!(!r[0]["trigger"]["resource-type"].as_array().unwrap().contains(&"script".into()));
    }
}
