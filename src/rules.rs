// Decisions and wording that every system shares. No windows or web engine here.
use std::{path::PathBuf, time::Duration};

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
// The part of a host that one owner registers. Without a full list of suffixes this treats
// "shop.co.uk" correctly and joins a few unrelated sites, which only blocks less.
fn owner(host: &str) -> &str {
    let mut dots = host.rmatch_indices('.').map(|(i, _)| i);
    let (Some(last), Some(second)) = (dots.next(), dots.next()) else {
        return host;
    };
    let short = last - second <= 4 && host.len() - last == 3;
    if short {
        dots.next().map_or(host, |i| &host[i + 1..])
    } else {
        &host[second + 1..]
    }
}
// An ad trick: the click opens a new tab, and the page left behind turns into an advert.
// `opened` is the time since this page opened its last tab. `shown` is the time since the
// person came back to it, or nothing while it is hidden. Hidden pages are asleep, so the trick
// often plays out just after the return.
pub fn tab_under(
    opened: Option<Duration>,
    shown: Option<Duration>,
    clicked: bool,
    from: &str,
    to: &str,
) -> bool {
    let (from, to) = (hostname(from), hostname(to));
    let back = shown.is_none_or(|t| t < Duration::from_secs(2));
    opened.is_some_and(|t| t.as_secs() < 5 || t.as_secs() < 600 && back && !clicked)
        && !from.is_empty()
        && !to.is_empty()
        && owner(&from) != owner(&to)
}
// Windows where people sign in or pay. Pages inside other pages open these for good reasons.
#[cfg(any(windows, target_os = "linux", test))]
const SIGN_IN: [&str; 9] = [
    "accounts.google.com",
    "appleid.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "github.com",
    "www.facebook.com",
    "discord.com",
    "www.paypal.com",
    "id.twitch.tv",
];
// A new window that belongs neither to the page nor to the frame that asks for it.
#[cfg(any(windows, target_os = "linux", test))]
pub fn stranger(page: &str, frame: &str, to: &str) -> bool {
    let (page, frame, to) = (hostname(page), hostname(frame), hostname(to));
    !page.is_empty()
        && !frame.is_empty()
        && !to.is_empty()
        && owner(&to) != owner(&page)
        && owner(&to) != owner(&frame)
        && !SIGN_IN.contains(&to.as_str())
}
// The link under the mouse leads to the site that is about to open.
#[cfg(any(windows, target_os = "linux", test))]
pub fn same_site(a: &str, b: &str) -> bool {
    let (a, b) = (hostname(a), hostname(b));
    !a.is_empty() && owner(&a) == owner(&b)
}
// The person's last click, as Linux reports it. Windows asks its web engine instead.
#[cfg(any(target_os = "linux", test))]
pub struct Click {
    pub top: bool,
    // An empty frame has no address of its own.
    pub empty: bool,
    pub frame: String,
    // It was on something that can be clicked.
    pub useful: bool,
    pub link: String,
}
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq)]
pub enum NewTab {
    Open,
    // An empty tab after a doubtful click. Its first address decides.
    Watch,
    Block,
}
// The same decision as on Windows. Without a recent click nothing is known, so the tab opens.
#[cfg(any(target_os = "linux", test))]
pub fn new_tab(page: &str, click: Option<&Click>, to: &str) -> NewTab {
    let Some(click) = click else { return NewTab::Open };
    let mine = if click.top { click.useful } else { !click.empty && same_site(&click.frame, page) };
    if mine {
        return NewTab::Open;
    }
    if to.is_empty() || to == "about:blank" {
        return NewTab::Watch;
    }
    let frame = if click.empty { page } else { &click.frame };
    if !stranger(page, frame, to) || same_site(&click.link, to) {
        NewTab::Open
    } else {
        NewTab::Block
    }
}
// An ad trick: a click opens a copy of the page it was made on, and the link is never followed.
#[cfg(any(windows, target_os = "linux", test))]
pub fn copy_of(from: &str, to: &str) -> bool {
    let page = |s: &str| s.split('#').next().unwrap_or_default().trim_end_matches('/').to_owned();
    !page(from).is_empty() && page(from) == page(to)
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
    use std::{
        collections::{HashMap, HashSet},
        time::Instant,
    };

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
    // Remembers which pages just opened a tab, by the address of their view.
    #[derive(Default)]
    pub struct Openers(HashMap<usize, Opener>);
    struct Opener {
        at: Instant,
        page: String,
        // Nothing while the page is hidden.
        shown: Option<Instant>,
    }
    impl Openers {
        pub fn opened(&mut self, view: usize, page: String) {
            let now = Instant::now();
            let shown = Some(now);
            self.0.insert(view, Opener { at: now, page, shown });
        }
        pub fn show(&mut self, view: usize, on: bool) {
            if let Some(o) = self.0.get_mut(&view) {
                if on != o.shown.is_some() {
                    o.shown = on.then(Instant::now);
                }
            }
        }
        // The person chose the next address, or the view is gone.
        pub fn clear(&mut self, view: usize) {
            self.0.remove(&view);
        }
        pub fn advert(&self, view: usize, clicked: bool, to: &str) -> bool {
            self.0.get(&view).is_some_and(|o| {
                let shown = o.shown.map(|t| t.elapsed());
                tab_under(Some(o.at.elapsed()), shown, clicked, &o.page, to)
            })
        }
    }
    // Bookmarks are text with one address on each line.
    #[cfg(any(target_os = "macos", test))]
    pub fn bookmarks(file: &std::path::Path) -> Vec<String> {
        marks(&std::fs::read_to_string(file).unwrap_or_default())
    }
    pub fn marks(text: &str) -> Vec<String> {
        text.lines()
            .filter(|s| allowed(s))
            .map(String::from)
            .collect()
    }
    // Adds the page, or removes it when it is already there.
    pub fn marked(text: &str, url: &str) -> String {
        let mut list = marks(text);
        match list.iter().position(|s| s == url) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(url.into()),
        }
        list.join("\n")
    }
    #[cfg(any(target_os = "macos", test))]
    pub fn bookmark(file: &std::path::Path, url: &str) -> std::io::Result<()> {
        let text = marked(&std::fs::read_to_string(file).unwrap_or_default(), url);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = file.with_extension("part");
        std::fs::write(&part, text)?;
        std::fs::rename(part, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_of_a_page() {
        assert!(copy_of("https://a.b/list/1/", "https://a.b/list/1#x"));
        assert!(!copy_of("https://a.b/list/1", "https://a.b/list/2"));
        assert!(!copy_of("", ""));
    }
    #[test]
    fn borrowed_clicks() {
        let page = "https://movies.site.eu/watch";
        let click = |top, useful, frame: &str, link: &str| Click { top, empty: false, frame: frame.into(), useful, link: link.into() };
        let ad = "https://ads.advert.cfd/x";
        let player = click(false, true, "https://player.stream.to/tv/1", "");
        assert_eq!(new_tab(page, Some(&player), ad), NewTab::Block);
        assert_eq!(new_tab(page, Some(&player), "about:blank"), NewTab::Watch);
        assert_eq!(new_tab(page, Some(&player), "https://accounts.google.com/o/oauth2"), NewTab::Open);
        assert_eq!(new_tab(page, Some(&player), "https://www.stream.to/help"), NewTab::Open);
        let linked = click(false, true, "https://player.stream.to/tv/1", "https://shop.other.com/item");
        assert_eq!(new_tab(page, Some(&linked), "https://shop.other.com/item"), NewTab::Open);
        assert_eq!(new_tab(page, Some(&click(true, false, page, "")), ad), NewTab::Block);
        assert_eq!(new_tab(page, Some(&click(true, true, page, "")), ad), NewTab::Open);
        assert_eq!(new_tab(page, None, ad), NewTab::Open);
    }
    #[test]
    fn embedded_player() {
        let (page, player) = ("https://movies.site.eu/player?id=1", "https://player.stream.to/tv/1");
        assert!(stranger(page, player, "https://ads.advert.cfd/x"));
        assert!(!stranger(page, player, "https://www.stream.to/"));
        assert!(!stranger(page, player, "https://www.site.eu/next"));
        assert!(!stranger(page, player, "https://accounts.google.com/o/oauth2"));
        assert!(!stranger(page, "", "https://ads.advert.cfd/x"));
        assert!(same_site("https://t.example.com/a", "https://example.com/b"));
        assert!(!same_site("", ""));
    }
    #[test]
    fn page_left_behind() {
        let site = "https://1337x.to/search/a/1/";
        let ad = "https://ads.example.com/x";
        let now = Some(Duration::from_secs(1));
        let later = Some(Duration::from_secs(12));
        assert!(tab_under(now, later, true, site, ad));
        assert!(tab_under(later, None, false, site, ad));
        // The page wakes up when the person returns, and tries it then.
        assert!(tab_under(later, now, false, site, ad));
        // A click on a link after returning works.
        assert!(!tab_under(later, now, true, site, ad));
        assert!(!tab_under(later, later, false, site, ad));
        assert!(!tab_under(None, None, false, site, ad));
        assert!(!tab_under(now, None, false, site, "https://www.1337x.to/torrent/1/"));
        assert!(!tab_under(now, None, false, "https://a.shop.co.uk/", "https://pay.shop.co.uk/"));
        assert!(tab_under(now, None, false, "https://a.shop.co.uk/", "https://ad.co.uk/"));
        assert!(!tab_under(Some(Duration::from_secs(700)), None, false, site, ad));
    }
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
