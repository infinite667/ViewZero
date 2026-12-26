// Finds saved pages for what the person types into the address bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visits: i32,
    pub bookmark: bool,
}

pub fn plain(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |p| p.1);
    let s = s.strip_prefix("www.").unwrap_or(s);
    match s.strip_suffix('/') {
        Some(host) if !host.contains('/') => host,
        _ => s,
    }
}
fn score(typed: &str, f: &Found) -> Option<i32> {
    let (addr, title) = (plain(&f.url).to_lowercase(), f.title.to_lowercase());
    if !typed.split_whitespace().all(|w| addr.contains(w) || title.contains(w)) {
        return None;
    }
    let host = addr.split('/').next().unwrap_or_default();
    let near = if addr.starts_with(typed) {
        100
    } else if host.split('.').any(|part| part.starts_with(typed)) {
        60
    } else if title.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(typed))
        || title.starts_with(typed)
    {
        40
    } else {
        0
    };
    let main = if addr.contains('/') { 0 } else { 15 };
    Some(near + main + 2 * f.visits.min(20) + 10 * f.bookmark as i32 - (addr.len() as i32 / 20).min(8))
}
// The best matches first. Of equal ones the latest wins.
pub fn best(typed: &str, all: Vec<Found>) -> Vec<Found> {
    let typed = plain(typed.trim()).to_lowercase();
    if typed.is_empty() {
        return vec![];
    }
    let mut rated: Vec<_> = all.into_iter().filter_map(|f| Some((score(&typed, &f)?, f))).collect();
    rated.sort_by_key(|r| -r.0);
    let mut out: Vec<Found> = vec![];
    for (_, f) in rated {
        if !out.iter().any(|o| plain(&o.url) == plain(&f.url)) {
            out.push(f);
        }
    }
    out
}
// The rest of the address that the person is most likely typing, and where it leads.
pub fn complete(typed: &str, best: &[Found]) -> Option<(String, String)> {
    let start = typed.to_lowercase();
    if start.is_empty() || start.contains(char::is_whitespace) || start.contains("://") {
        return None;
    }
    best.iter().find_map(|f| {
        let addr = plain(&f.url);
        // With "www." typed the address has to have it too.
        let full = if start.starts_with("www.") { f.url.split_once("://")?.1 } else { addr };
        if !full.to_lowercase().starts_with(&start) || !full.is_char_boundary(start.len()) {
            return None;
        }
        if start.contains('/') {
            return Some((full.trim_end_matches('/').get(start.len()..)?.into(), f.url.clone()));
        }
        let host = full.split(['/', '?', '#']).next()?;
        let parsed = url::Url::parse(&f.url).ok()?;
        let origin = format!("{}://{}/", parsed.scheme(), f.url.split_once("://")?.1.split(['/', '?', '#']).next()?);
        Some((host.get(start.len()..)?.into(), origin))
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn page(url: &str, title: &str, visits: i32) -> Found {
        Found { id: 1, url: url.into(), title: title.into(), visits, bookmark: false }
    }
    #[test]
    fn best_matches() {
        let all = vec![
            page("https://example.org/a-github-story", "News", 9),
            page("https://github.com/infinite667", "infinite667 (Murat Mehmeti)", 2),
            page("https://github.com/", "GitHub", 5),
            page("https://www.other.net/", "Other", 50),
        ];
        let found = best("gith", all.clone());
        let urls: Vec<_> = found.iter().map(|f| plain(&f.url)).collect();
        assert_eq!(urls, ["github.com", "github.com/infinite667", "example.org/a-github-story"]);
        assert_eq!(best("murat git", all.clone()).len(), 1);
        assert!(best(" ", all).is_empty());
    }
    #[test]
    fn completes_addresses() {
        let all = vec![
            page("https://github.com/infinite667", "", 1),
            page("https://www.example.com/x?y=1", "", 1),
        ];
        let done = |t: &str| complete(t, &best(t, all.clone()));
        assert_eq!(done("Gith"), Some(("ub.com".into(), "https://github.com/".into())));
        assert_eq!(done("exam"), Some(("ple.com".into(), "https://www.example.com/".into())));
        assert_eq!(done("github.com/inf").unwrap().0, "inite667");
        assert_eq!(done("infinite"), None);
        assert_eq!(done("git hub"), None);
    }
}
