// Decisions and wording that every system shares. No windows or web engine here.
use std::path::PathBuf;

// The warning page offers "Continue" and "Go back" when it sees this exact text.
pub const INSECURE: &str = "This site isn't secure\nViewZero opens HTTP sites over HTTPS to protect you, but this site doesn't support it.\nIf you continue, others on your network could read or change what you see and send.";

pub fn hostname(uri: &str) -> String {
    url::Url::parse(uri)
        .ok()
        .and_then(|u| u.host_str().map(|v| v.trim_end_matches('.').to_string()))
        .unwrap_or_default()
}
pub fn local(host: &str) -> bool {
    host.starts_with('[')
        || !host.contains('.')
        || host.parse::<std::net::Ipv4Addr>().is_ok()
        || [".localhost", ".local", ".test", ".home.arpa"]
            .iter()
            .any(|s| host.ends_with(s))
}
#[cfg(not(target_os = "macos"))]
pub fn origin(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let secure = u.scheme() == "https" || hostname(url) == "localhost";
    secure.then(|| u.origin().ascii_serialization())
}
// Never write over an earlier screenshot or recording.
pub fn unique(folder: PathBuf, stamp: &str, ending: &str) -> PathBuf {
    let mut path = folder.join(format!("ViewZero {stamp}.{ending}"));
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("ViewZero {stamp} ({n}).{ending}"));
        n += 1;
    }
    path
}

#[cfg(any(not(windows), test))]
pub use ports::*;
#[cfg(any(not(windows), test))]
mod ports {
    use super::*;
    use crate::browser::allowed;
    use std::collections::{HashMap, HashSet};

    pub const NOT_FOUND: &str = "This site can't be found\nCheck the address for typing mistakes, or check your internet connection.";
    pub const UNTRUSTED: &str = "This connection isn't private\nThe site could not prove its identity, so ViewZero did not open it.";
    pub const FAILED: &str = "This page couldn't be opened\nTry again. If it keeps happening, the site may have a problem.";

    #[derive(Debug, PartialEq)]
    pub enum Step {
        Load,
        // Cancel this address and open the secure one.
        Replace(String),
        Warn,
    }
    // HTTPS first, one entry for each tab.
    #[derive(Default)]
    pub struct Guard {
        accepted: HashSet<String>,
        pending: HashMap<u64, String>,
    }
    impl Guard {
        pub fn check(&mut self, id: u64, url: &str) -> Step {
            let host = hostname(url);
            let looped = self.pending.get(&id).is_some_and(|u| hostname(u) == host);
            let insecure = url
                .get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case("http://"));
            if !insecure {
                if !looped {
                    self.pending.remove(&id);
                }
                return Step::Load;
            }
            if local(&host) || self.accepted.contains(&host) {
                self.pending.remove(&id);
                return Step::Load;
            }
            // A secure page that sends the visitor back to HTTP would otherwise loop forever.
            if looped {
                self.pending.remove(&id);
                return Step::Warn;
            }
            let Ok(mut u) = url::Url::parse(url) else {
                return Step::Warn;
            };
            if u.set_scheme("https").is_err() {
                return Step::Warn;
            }
            self.pending.insert(id, url.into());
            Step::Replace(u.into())
        }
        // The HTTP address behind a failed secure attempt, if there was one.
        pub fn failed(&mut self, id: u64) -> Option<String> {
            self.pending.remove(&id)
        }
        pub fn accept(&mut self, url: &str) {
            self.accepted.insert(hostname(url));
        }
    }
    // Bookmarks are a plain text file with one address on each line.
    pub fn bookmarks(file: &std::path::Path) -> Vec<String> {
        std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .filter(|s| allowed(s))
            .map(String::from)
            .collect()
    }
    // Adds the page, or removes it when it is already there.
    pub fn bookmark(file: &std::path::Path, url: &str) -> std::io::Result<()> {
        let mut list = bookmarks(file);
        match list.iter().position(|s| s == url) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(url.into()),
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = file.with_extension("part");
        std::fs::write(&part, list.join("\n"))?;
        std::fs::rename(part, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secure_first() {
        let mut g = Guard::default();
        let site = "http://shop.example.com/a";
        assert_eq!(g.check(1, site), Step::Replace("https://shop.example.com/a".into()));
        assert_eq!(g.check(1, "https://shop.example.com/a"), Step::Load);
        // The secure page redirects back to HTTP.
        assert_eq!(g.check(1, site), Step::Warn);
        assert!(matches!(g.check(1, site), Step::Replace(_)));
        assert_eq!(g.failed(1).as_deref(), Some(site));
        assert_eq!(g.failed(1), None);
        g.accept(site);
        assert_eq!(g.check(1, site), Step::Load);
        assert_eq!(g.check(2, "http://localhost:3000/"), Step::Load);
        assert_eq!(g.check(2, "http://192.168.1.1/"), Step::Load);
    }
    #[test]
    fn bookmark_file() {
        let file = std::env::temp_dir().join(format!("viewzero-marks-{}/list.txt", std::process::id()));
        bookmark(&file, "https://a.example.com/").unwrap();
        bookmark(&file, "https://b.example.com/").unwrap();
        bookmark(&file, "https://a.example.com/").unwrap();
        assert_eq!(bookmarks(&file), ["https://b.example.com/"]);
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
    #[test]
    fn never_overwrites() {
        let folder = std::env::temp_dir().join(format!("viewzero-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = unique(folder.clone(), "a", "png");
        std::fs::write(&first, "x").unwrap();
        assert_ne!(unique(folder.clone(), "a", "png"), first);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
