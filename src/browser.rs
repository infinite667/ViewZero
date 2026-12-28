use crate::platform::{self, View};
use std::{cell::RefCell, collections::VecDeque};
use url::Url;
#[cfg(any(windows, target_os = "linux"))]
#[path = "groups.rs"]
mod groups;
#[cfg(any(windows, target_os = "linux"))]
pub use groups::{Do, Group, Session};
#[cfg(not(any(windows, target_os = "linux")))]
pub struct Group;
#[path = "local.rs"]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub mod local;
pub use local::opens;

pub fn private() -> bool {
    static MODE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let asked = *MODE.get_or_init(|| std::env::args_os().skip(1).any(|a| a == "--private"));
    #[cfg(windows)]
    let asked = asked || platform::guest();
    asked
}
pub const LINKS: [(&str, &str); 5] = [
    ("Gmail", "https://mail.google.com/"),
    ("GitHub", "https://github.com/"),
    ("YouTube", "https://www.youtube.com/"),
    ("Reddit", "https://www.reddit.com/"),
    ("Wikipedia", "https://www.wikipedia.org/"),
];

pub fn clean(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 8192
        && !s.chars().any(|c| {
            c.is_control() || matches!(c,'\\'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}

fn web_prefix(s: &str) -> bool {
    ["https://", "http://"]
        .iter()
        .any(|p| s.get(..p.len()).is_some_and(|v| v.eq_ignore_ascii_case(p)))
}
pub fn allowed(s: &str) -> bool {
    clean(s)
        && web_prefix(s)
        && Url::parse(s)
            .is_ok_and(|u| u.host().is_some() && u.username().is_empty() && u.password().is_none())
}

pub fn resolve(input: &str) -> Option<String> {
    #[cfg(not(target_os = "macos"))]
    if let Some(file) = local::address(input) {
        return Some(file);
    }
    let s = input.trim();
    if !clean(s) {
        return None;
    }
    let first = s.split(['/', '?', '#']).next()?;
    let lower = first.to_ascii_lowercase();
    let scheme = lower.split_once(':').map(|(p, _)| p);
    let operator = matches!(
        scheme,
        Some(
            "site"
                | "filetype"
                | "intitle"
                | "inurl"
                | "before"
                | "after"
                | "related"
                | "intext"
                | "define"
        )
    );
    let explicit = web_prefix(s);
    let url = if explicit {
        s.to_owned()
    } else if s.starts_with(['/', '~'])
        || matches!(
            scheme,
            Some(
                "javascript"
                    | "data"
                    | "vbscript"
                    | "file"
                    | "mailto"
                    | "blob"
                    | "about"
                    | "http"
                    | "https"
            )
        )
        || s.contains("://") && !s.contains(char::is_whitespace)
        || !first.contains(char::is_whitespace) && !operator && first.contains('@')
    {
        return None;
    } else if !operator
        && !first.contains(char::is_whitespace)
        && ((first.contains('.') && !first.starts_with('.') && !first.ends_with('.'))
            || first.starts_with('[')
            || lower.split(':').next() == Some("localhost"))
    {
        format!("https://{s}")
    } else if !operator
        && !s.contains(char::is_whitespace)
        && scheme.is_some_and(|p| p.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
    {
        return None;
    } else {
        #[cfg(windows)]
        let base = platform::provider();
        #[cfg(not(windows))]
        let base = "https://www.google.com/search";
        let mut u = Url::parse(base).ok()?;
        u.query_pairs_mut().append_pair("q", s);
        u.into()
    };
    let canonical = Url::parse(&url).ok()?.to_string();
    (allowed(&url) && allowed(&canonical)).then_some(canonical)
}
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum Command {
    #[cfg(windows)]
    Utility(u32),
    New,
    Reopen,
    WindowMode(bool),
    Close,
    CloseAt(usize),
    Next,
    Previous,
    Back,
    Forward,
    Reload,
    Home,
    Focus,
    Release,
    Select(usize),
    Link(usize),
}
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum Event {
    Cmd(Command),
    Open(String),
    Input(String),
    Ready(u64, View),
    Failed(u64),
    Source(u64, String),
    Popup(platform::Popup),
    Title(u64, String),
    Crashed(u64),
    // ViewZero draws its own error page. None means a new attempt has begun.
    Broken(u64, Option<(&'static str, String)>),
    // Leave a warning and return to the page that is still open behind it.
    Restore(u64, String),
    #[cfg(windows)]
    ViewSource(String),
    CloseId(u64),
    #[cfg(any(windows, target_os = "linux"))]
    Tabs(Do),
    // A page began or stopped to play sound.
    #[cfg(any(windows, target_os = "linux"))]
    Playing(u64, bool),
    Sweep(std::time::Duration),
    // Draw again, because a title or bookmark changed.
    #[cfg(not(windows))]
    Refresh,
    Start,
}
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub struct Tab {
    pub url: String,
    pub view: Option<View>,
    pub generation: u64,
    pub error: Option<&'static str>,
    pub title: String,
    // A popup is navigated by the page that opened it, not by its address.
    popup: bool,
    hidden: Option<std::time::Instant>,
    // Stays the same while the tab moves and its page is unloaded.
    pub key: u64,
    opener: u64,
    pub pinned: bool,
    pub muted: bool,
    pub playing: bool,
    pub group: u32,
}
impl Tab {
    fn blank() -> Self {
        static KEYS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            key: KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            opener: 0,
            pinned: false,
            muted: false,
            playing: false,
            group: 0,
            url: String::new(),
            view: None,
            generation: 0,
            error: None,
            title: String::new(),
            popup: false,
            hidden: None,
        }
    }
    // Windows writes the name of a tab in its own way.
    #[cfg(any(not(windows), test))]
    pub fn label(&self) -> String {
        if self.url.is_empty() {
            return "New tab".into();
        }
        format!("{}{}", if self.generation == 0 { "○ " } else { "" }, self.name())
    }
    pub fn name(&self) -> String {
        if self.url.is_empty() {
            return "New tab".into();
        }
        if self.title.is_empty() && local::local(&self.url) {
            return local::name(&self.url);
        }
        let host = Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(String::from))
            .unwrap_or_default();
        let name = if self.title.is_empty() {
            host.trim_start_matches("www.")
        } else {
            &self.title
        };
        if name.is_empty() { "New window" } else { name }.into()
    }
}
pub struct Browser {
    pub tabs: Vec<Tab>,
    pub at: usize,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub groups: Vec<Group>,
    serial: u64,
    closed: Vec<String>,
}
impl Browser {
    fn new() -> Self {
        Self {
            tabs: vec![Tab::blank()],
            at: 0,
            groups: vec![],
            serial: 0,
            closed: vec![],
        }
    }
    pub fn current(&self) -> &Tab {
        &self.tabs[self.at]
    }
    fn activate(&mut self, at: usize) {
        if at >= self.tabs.len() {
            return;
        }
        if self.at != at {
            if let Some(v) = &self.current().view {
                v.visible(false);
            }
            self.tabs[self.at].hidden = Some(std::time::Instant::now());
            self.at = at;
        }
        #[cfg(any(windows, target_os = "linux"))]
        self.unfold();
        let tab = &mut self.tabs[at];
        tab.hidden = None;
        if let Some(v) = &tab.view {
            v.visible(true);
            if tab.error.is_some() {
                v.show(false);
            }
        } else if !tab.url.is_empty() && tab.generation == 0 {
            self.serial += 1;
            tab.generation = self.serial;
            tab.error = None;
            platform::create(self.serial);
        }
    }
    fn close(&mut self, n: usize) {
        let tab = self.tabs.remove(n);
        let front = n == self.at;
        if opens(&tab.url) {
            self.closed.push(tab.url.clone());
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if n < self.at {
            self.at -= 1;
        }
        if self.tabs.is_empty() {
            platform::quit();
            return;
        }
        self.at = self.at.min(self.tabs.len() - 1);
        // Back to the page that opened this one.
        if front && tab.opener != 0 {
            if let Some(i) = self.tabs.iter().position(|t| t.key == tab.opener) {
                self.at = i;
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            if front && self.folded(self.at) {
                self.at = self.beside(true);
            }
            self.arrange();
        }
        self.activate(self.at);
    }
    fn input(&mut self, s: &str) {
        let Some(url) = resolve(s) else {
            platform::invalid();
            return;
        };
        let t = &mut self.tabs[self.at];
        if t.view.is_none() {
            t.error = None;
        }
        if let Some(v) = &t.view {
            // Source notifications, not uncommitted input, own the displayed location.
            v.navigate(&url);
        } else {
            t.url = url;
            self.activate(self.at);
        }
    }
    fn handle(&mut self, event: Event) {
        use Command::*;
        let mut focus = false;
        let mut update = true;
        match event {
            Event::Start => {
                focus = true;
                #[cfg(target_os = "linux")]
                {
                    let saved = platform::requested().map_or_else(platform::restore, |u| Session {
                        tabs: vec![(u, String::new(), false, 0)],
                        ..Session::default()
                    });
                    if !saved.tabs.is_empty() {
                        self.load(saved);
                        focus = false;
                    }
                }
                #[cfg(windows)]
                {
                    let saved = platform::requested().map_or_else(platform::restore, |u| Session {
                        tabs: vec![(u, String::new(), false, 0)],
                        ..Session::default()
                    });
                    if !saved.tabs.is_empty() {
                        self.load(saved);
                        focus = false;
                    }
                }
            }
            Event::Open(s) => {
                if !opens(&s) {
                    return;
                }
                self.tabs.push(Tab::blank());
                self.activate(self.tabs.len() - 1);
                self.input(&s);
            }
            Event::Input(s) => self.input(&s),
            Event::Cmd(cmd) => match cmd {
                #[cfg(windows)]
                Utility(key) => {
                    platform::utility(key);
                    return;
                }
                WindowMode(incognito) => {
                    #[cfg(windows)]
                    let started = platform::another_window(incognito);
                    #[cfg(not(windows))]
                    let started = std::env::current_exe()
                        .and_then(|exe| {
                            std::process::Command::new(exe)
                                .arg(if incognito { "--private" } else { "--new" })
                                .spawn()
                        })
                        .is_ok();
                    if !started {
                        platform::invalid();
                    }
                    return;
                }
                Focus => {
                    platform::focus();
                    return;
                }
                New => {
                    self.tabs.push(Tab::blank());
                    self.activate(self.tabs.len() - 1);
                    focus = true;
                }
                Close | CloseAt(_) => {
                    let n = if let CloseAt(n) = cmd { n } else { self.at };
                    if n >= self.tabs.len() {
                        return;
                    }
                    self.close(n);
                    if self.tabs.is_empty() {
                        return;
                    }
                }
                Reopen => {
                    let Some(url) = self.closed.pop() else { return };
                    self.tabs.push(Tab::blank());
                    self.activate(self.tabs.len() - 1);
                    self.input(&url);
                }
                Home => {
                    let old = &self.tabs[self.at];
                    self.tabs[self.at] = Tab {
                        key: old.key,
                        pinned: old.pinned,
                        group: old.group,
                        ..Tab::blank()
                    };
                    focus = true;
                }
                Select(n) => self.activate(n),
                #[cfg(any(windows, target_os = "linux"))]
                Next | Previous => self.activate(self.beside(matches!(cmd, Next))),
                #[cfg(not(any(windows, target_os = "linux")))]
                Next => self.activate((self.at + 1) % self.tabs.len()),
                #[cfg(not(any(windows, target_os = "linux")))]
                Previous => self.activate((self.at + self.tabs.len() - 1) % self.tabs.len()),
                Link(i) => {
                    if let Some((_, url)) = LINKS.get(i) {
                        self.input(url)
                    }
                }
                Release => {
                    for (i, t) in self.tabs.iter_mut().enumerate() {
                        if i != self.at {
                            t.generation = 0;
                            t.view = None;
                            t.error = None;
                            t.playing = false;
                        }
                    }
                    update = false;
                }
                Back | Forward | Reload => {
                    let t = self.current();
                    if let Some(v) = &t.view {
                        if matches!(cmd, Reload) && t.error.is_some() {
                            v.navigate(&t.url);
                        } else {
                            v.command(cmd);
                        }
                    } else if matches!(cmd, Reload) {
                        self.activate(self.at);
                    }
                }
            },
            Event::Ready(id, v) => {
                let Some((i, t)) = self
                    .tabs
                    .iter_mut()
                    .enumerate()
                    .find(|(_, t)| t.generation == id)
                else {
                    return;
                };
                v.visible(i == self.at);
                if !std::mem::take(&mut t.popup) {
                    v.navigate(&t.url);
                } else if cfg!(windows) {
                    // Until its site answers, this is a blank page that its opener can write into.
                    t.url = "about:blank".into();
                }
                #[cfg(any(windows, target_os = "linux"))]
                if t.muted {
                    v.sound(true);
                }
                t.view = Some(v);
                update = i == self.at;
            }
            Event::Failed(id) => {
                let Some((i, t)) = self
                    .tabs
                    .iter_mut()
                    .enumerate()
                    .find(|(_, t)| t.generation == id)
                else {
                    return;
                };
                t.generation = 0;
                t.view = None;
                t.error =
                    Some("ViewZero couldn't start this page\nTry again. If it keeps happening, run ViewZero Setup again.");
                update = i == self.at;
            }
            Event::Source(id, url) => {
                let Some((i, t)) = self
                    .tabs
                    .iter_mut()
                    .enumerate()
                    .find(|(_, t)| t.generation == id)
                else {
                    return;
                };
                let mut url = url;
                if !opens(&url) {
                    if url.starts_with("view-source:") || t.view.is_none() || t.error.is_some() || t.url.is_empty() {
                        return;
                    }
                    // Another page can write into a blank page that it opened. The address of
                    // the page before must not stay above that.
                    url = "about:blank".into();
                    t.title.clear();
                }
                // WebKitGTK reports the previous page again after a load was stopped.
                // The warning must keep naming the address it is about.
                #[cfg(target_os = "linux")]
                if t.error.is_some() {
                    return;
                }
                t.url = url;
                update = i == self.at;
            }
            #[cfg(not(windows))]
            Event::Refresh => update = false,
            Event::Popup(p) => {
                self.serial += 1;
                let id = self.serial;
                let mut tab = Tab {
                    url: p.url.clone(),
                    generation: id,
                    popup: true,
                    ..Tab::blank()
                };
                #[cfg(any(windows, target_os = "linux"))]
                {
                    // Beside the page that opened it, behind the others from that page.
                    let from = self.tabs.iter().position(|t| t.generation == p.opener).unwrap_or(self.at);
                    let page = &self.tabs[from];
                    (tab.opener, tab.group) = (page.key, page.group);
                    let mut at = from + 1;
                    while self.tabs.get(at).is_some_and(|t| t.pinned || t.opener == tab.opener) {
                        at += 1;
                    }
                    tab.hidden = Some(std::time::Instant::now());
                    self.tabs.insert(at, tab);
                    if at <= self.at {
                        self.at += 1;
                    }
                    let key = self.tabs[at].key;
                    self.arrange();
                    if p.behind {
                        update = false;
                    } else {
                        self.activate(self.place(key).unwrap_or(self.at));
                    }
                }
                #[cfg(not(any(windows, target_os = "linux")))]
                {
                    tab.opener = 0;
                    self.tabs.push(tab);
                    self.activate(self.tabs.len() - 1);
                }
                platform::popup(id, p);
                platform::create(id);
            }
            Event::Title(id, title) => {
                let Some(t) = self.tabs.iter_mut().find(|t| t.generation == id) else {
                    return;
                };
                t.title = title
                    .chars()
                    .filter(|c| {
                        !c.is_control()
                            && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                    })
                    .take(120)
                    .collect();
                update = false;
            }
            Event::Crashed(id) => {
                let Some(i) = self.tabs.iter().position(|t| t.generation == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                t.generation = 0;
                t.view = None;
                t.error = Some("This page stopped working\nSomething in the page crashed. Your other tabs are fine.");
                update = i == self.at;
            }
            Event::Broken(id, error) => {
                let Some(i) = self.tabs.iter().position(|t| t.generation == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                let text = error.as_ref().map(|e| e.0);
                if t.error == text {
                    return;
                }
                t.error = text;
                update = false;
                // Name the address that failed, not the page that was open before it.
                if let Some((_, url)) = error {
                    if opens(&url) && t.url != url {
                        t.url = url;
                        t.title.clear();
                        update = i == self.at;
                    }
                }
                if i == self.at {
                    if let Some(v) = &t.view {
                        v.show(text.is_none());
                    }
                }
            }
            Event::Restore(id, url) => {
                let Some(t) = self.tabs.iter_mut().find(|t| t.generation == id) else {
                    return;
                };
                t.error = None;
                t.url = url;
                if let Some(v) = &t.view {
                    v.show(true);
                }
            }
            #[cfg(windows)]
            Event::ViewSource(url) => {
                self.tabs.push(Tab {
                    url: format!("view-source:{url}"),
                    title: "Page source".into(),
                    ..Tab::blank()
                });
                self.activate(self.tabs.len() - 1);
            }
            Event::CloseId(id) => {
                let Some(i) = self.tabs.iter().position(|t| t.generation == id) else {
                    return;
                };
                self.close(i);
                if self.tabs.is_empty() {
                    return;
                }
            }
            #[cfg(any(windows, target_os = "linux"))]
            Event::Tabs(what) => {
                let front = self.current().key;
                let add = matches!(what, Do::Add(_));
                if !self.arranged(what) {
                    return;
                }
                // Typed text in the address bar stays while tabs only move.
                update = self.current().key != front;
                focus = add;
            }
            #[cfg(any(windows, target_os = "linux"))]
            Event::Playing(id, on) => {
                let Some(t) = self.tabs.iter_mut().find(|t| t.generation == id) else {
                    return;
                };
                t.playing = on;
                update = false;
            }
            Event::Sweep(limit) => {
                let mut changed = false;
                for (i, t) in self.tabs.iter_mut().enumerate() {
                    if i != self.at
                        && t.hidden.is_some_and(|h| h.elapsed() >= limit)
                        && t.view.as_ref().is_some_and(View::idle)
                    {
                        t.generation = 0;
                        t.view = None;
                        changed = true;
                    }
                }
                if !changed {
                    return;
                }
                update = false;
            }
        }
        if !self.tabs.is_empty() {
            platform::render(self, update);
            if focus {
                platform::focus();
            }
        }
    }
}

// Native widgets may synchronously notify during an update. Drain those events
// after the outer update and reject late callbacks from closed or unloaded tabs.
thread_local! {
    static STATE: RefCell<Browser> = RefCell::new(Browser::new());
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}
pub fn dispatch(event: Event) {
    EVENTS.with_borrow_mut(|q| q.push_back(event));
    STATE.with(|s| {
        if let Ok(mut b) = s.try_borrow_mut() {
            while let Some(e) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
                if !b.tabs.is_empty() {
                    b.handle(e)
                }
            }
        }
    });
}
#[cfg(windows)]
pub fn sound() {
    STATE.with(|s| {
        if let Ok(b) = s.try_borrow() {
            b.tabs.iter().filter_map(|t| Some((t.view.as_ref()?, t.muted))).for_each(|(v, m)| v.sound(m));
        }
    });
}
pub fn command(cmd: Command) {
    dispatch(Event::Cmd(cmd));
}
#[cfg(windows)]
pub fn session() -> Session {
    STATE.with_borrow(Browser::save)
}
pub fn forget_closed() {
    STATE.with_borrow_mut(|b| b.closed.clear());
}
pub fn shutdown() {
    STATE.with_borrow_mut(|b| b.tabs.clear());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_domains() {
        assert_eq!(
            resolve(" Example.COM:8443/path ").as_deref(),
            Some("https://example.com:8443/path")
        );
        assert_eq!(
            resolve("localhost:4000").unwrap(),
            "https://localhost:4000/"
        );
        assert_eq!(resolve("bücher.de").unwrap(), "https://xn--bcher-kva.de/");
    }
    #[test]
    fn search() {
        assert_eq!(
            resolve("rust & C++").unwrap(),
            "https://www.google.com/search?q=rust+%26+C%2B%2B"
        );
    }
    #[test]
    fn addresses_and_operators() {
        assert_eq!(
            resolve("http://127.0.0.1:8080").unwrap(),
            "http://127.0.0.1:8080/"
        );
        assert!(allowed("HTTP://example.org/"));
        for query in [
            "site:rust-lang.org cargo",
            "how to use 3.14",
            "café ☕",
            "2+2",
            "what is https://example.org",
            "define:browser",
        ] {
            let url = Url::parse(&resolve(query).unwrap()).unwrap();
            assert_eq!(url.host_str(), Some("www.google.com"));
            assert_eq!(url.query_pairs().next().unwrap().1, query);
        }
    }
    #[test]
    fn reject_unsafe() {
        for s in [
            "ftp://example.org",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "https://example.org@evil.org",
            "user@example.com",
            "C:\\file",
            "https://foo\nbar",
            "https://foo\u{202e}bar",
            "about:blank",
            "//example.com",
            "",
            "https://",
        ] {
            assert!(resolve(s).is_none(), "{s}");
            assert!(!allowed(s), "{s}");
        }
    }
    #[test]
    fn titles_and_reopening() {
        let mut b = Browser::new();
        b.tabs.push(Tab::blank());
        b.tabs[0].generation = 3;
        b.tabs[0].url = "https://www.example.com/a".into();
        assert_eq!(b.tabs[0].label(), "example.com");
        b.tabs[0].title = "A page".into();
        assert_eq!(b.tabs[0].label(), "A page");
        b.close(0);
        assert_eq!(b.closed, ["https://www.example.com/a"]);
        assert_eq!((b.tabs.len(), b.at), (1, 0));
    }
    #[test]
    fn tab_lifetime() {
        let mut b = Browser::new();
        b.tabs.push(Tab::blank());
        b.tabs[0].generation = 8;
        b.tabs[0].url = "https://example.com/".into();
        b.activate(1);
        assert_eq!(b.at, 1);
        assert_eq!(b.tabs[0].label(), "example.com");
        b.tabs[0].generation = 0;
        b.handle(Event::Source(8, "https://late.example/".into()));
        assert_eq!(b.tabs[0].url, "https://example.com/");
    }
}
