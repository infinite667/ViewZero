// The order of tabs, pinned tabs and tab groups. Pinned tabs always come first, and the tabs
// of a group always stay together.
use super::*;
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: u8,
    pub folded: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    // One place to the right, or to the left. The key names the tab.
    Step(u64, bool),
    Pin(u64),
    Mute(u64),
    Reload(u64),
    Copy(u64),
    Close(u64),
    Others(u64),
    Right(u64),
    // Group 0 makes a new one.
    Join(u64, u32),
    Leave(u64),
    Fold(u32),
    Name(u32, String),
    Color(u32, u8),
    Add(u32),
    Ungroup(u32),
    CloseGroup(u32),
}
// What the next start opens again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub tabs: Vec<(String, String, bool, u32)>,
    pub groups: Vec<Group>,
    pub at: usize,
}
impl Browser {
    pub fn place(&self, key: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.key == key)
    }
    pub fn folded(&self, i: usize) -> bool {
        let g = self.tabs[i].group;
        g != 0 && self.groups.iter().any(|x| x.id == g && x.folded)
    }
    // Restores the two rules above and keeps the same tab in front.
    pub(super) fn arrange(&mut self) {
        let front = self.tabs.get(self.at).map(|t| t.key);
        let old = std::mem::take(&mut self.tabs);
        // A group takes the place of its first tab.
        let mut order: Vec<(usize, Tab)> = vec![];
        for (i, mut t) in old.into_iter().enumerate() {
            if t.pinned {
                t.group = 0;
            }
            let at = if t.group == 0 {
                i
            } else {
                order.iter().find(|o| o.1.group == t.group).map_or(i, |o| o.0)
            };
            order.push((at, t));
        }
        // Stable, so tabs with the same place keep their order.
        order.sort_by_key(|(at, t)| (!t.pinned, *at));
        self.tabs = order.into_iter().map(|o| o.1).collect();
        if let Some(i) = front.and_then(|k| self.place(k)) {
            self.at = i;
        }
        let tabs = &self.tabs;
        self.groups.retain(|g| tabs.iter().any(|t| t.group == g.id));
    }
    fn span(&self, g: u32) -> (usize, usize) {
        let first = self.tabs.iter().position(|t| t.group == g).unwrap_or(0);
        (first, self.tabs.iter().filter(|t| t.group == g).count())
    }
    fn step(&mut self, i: usize, right: bool) {
        let g = self.tabs[i].group;
        let next = if right { Some(i + 1).filter(|n| *n < self.tabs.len()) } else { i.checked_sub(1) };
        let other = next.map(|n| (n, self.tabs[n].group, self.tabs[n].pinned));
        // Past the last or first tab of its own group, a tab leaves the group.
        if g != 0 && other.is_none_or(|o| o.1 != g) {
            self.tabs[i].group = 0;
            return;
        }
        let Some((n, h, pinned)) = other else { return };
        if pinned != self.tabs[i].pinned {
            return;
        }
        if h == g {
            let front = self.tabs[self.at].key;
            self.tabs.swap(i, n);
            self.at = self.place(front).unwrap_or(self.at);
        } else if self.folded(n) {
            let front = self.tabs[self.at].key;
            let (first, count) = self.span(h);
            let tab = self.tabs.remove(i);
            self.tabs.insert(if right { first - 1 + count } else { first }, tab);
            self.at = self.place(front).unwrap_or(self.at);
        } else {
            self.tabs[i].group = h;
        }
    }
    // Leaves a group that is about to fold.
    fn leave(&mut self, g: u32) {
        if self.current().group != g {
            return;
        }
        let near = (0..self.tabs.len())
            .filter(|i| self.tabs[*i].group != g && !self.folded(*i))
            .min_by_key(|i| i.abs_diff(self.at));
        let i = near.unwrap_or_else(|| {
            self.tabs.push(Tab::blank());
            self.tabs.len() - 1
        });
        self.activate(i);
    }
    fn drop_all(&mut self, out: impl Fn(usize, &Tab) -> bool) {
        let keys: Vec<u64> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| out(*i, t))
            .map(|(_, t)| t.key)
            .collect();
        for k in keys {
            if let Some(i) = self.place(k) {
                self.close(i);
            }
        }
    }
    // Returns false when nothing is left to show.
    pub(super) fn arranged(&mut self, what: Do) -> bool {
        use Do::*;
        let key = match what {
            Step(k, _) | Pin(k) | Mute(k) | Reload(k) | Copy(k) | Close(k) | Others(k) | Right(k)
            | Join(k, _) | Leave(k) => k,
            _ => 0,
        };
        let i = self.place(key).unwrap_or(0);
        if key != 0 && self.tabs.get(i).is_none_or(|t| t.key != key) {
            return true;
        }
        match what {
            Step(_, right) => self.step(i, right),
            Pin(_) => {
                self.tabs[i].pinned ^= true;
                let pinned = self.tabs[i].pinned;
                let front = self.tabs[self.at].key;
                let tab = self.tabs.remove(i);
                // Next to the other pinned tabs, on either side of the border.
                let at = self.tabs.iter().filter(|t| t.pinned).count();
                self.tabs.insert(at, tab);
                self.at = self.place(front).unwrap_or(0);
                if pinned {
                    self.tabs[at].group = 0;
                }
            }
            Mute(_) => {
                self.tabs[i].muted ^= true;
                if let Some(v) = &self.tabs[i].view {
                    v.sound(self.tabs[i].muted);
                }
            }
            Reload(_) => {
                let t = &self.tabs[i];
                match &t.view {
                    Some(v) if t.error.is_some() => v.navigate(&t.url),
                    Some(v) => v.command(Command::Reload),
                    None => self.activate(i),
                }
            }
            Copy(_) => {
                let mut tab = Tab::blank();
                tab.url = self.tabs[i].url.clone();
                tab.group = self.tabs[i].group;
                self.tabs.insert(i + 1, tab);
                if self.at > i {
                    self.at += 1;
                }
                self.arrange();
                self.activate((i + 1).min(self.tabs.len() - 1));
            }
            Close(_) => self.close(i),
            Others(_) => {
                self.activate(i);
                self.drop_all(|_, t| t.key != key && !t.pinned);
            }
            Right(_) => {
                if self.at > i {
                    self.activate(i);
                }
                self.drop_all(|n, t| n > i && !t.pinned);
            }
            Join(_, g) => {
                let g = if g != 0 {
                    g
                } else {
                    let id = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                    self.groups.push(Group {
                        id,
                        name: String::new(),
                        // The next colour after the last one, without grey.
                        color: self.groups.last().map_or(1, |g| g.color % 7 + 1),
                        folded: false,
                    });
                    id
                };
                self.tabs[i].pinned = false;
                self.tabs[i].group = g;
                // Behind the tabs that are in it already.
                let front = self.tabs[self.at].key;
                let tab = self.tabs.remove(i);
                let at = self.tabs.iter().rposition(|t| t.group == g).map_or(i, |n| n + 1);
                self.tabs.insert(at, tab);
                self.at = self.place(front).unwrap_or(0);
                if self.current().group == g {
                    self.unfold();
                }
            }
            Leave(_) => {
                let (first, count) = self.span(self.tabs[i].group);
                let front = self.tabs[self.at].key;
                let mut tab = self.tabs.remove(i);
                tab.group = 0;
                self.tabs.insert(first + count - 1, tab);
                self.at = self.place(front).unwrap_or(0);
            }
            Fold(g) => {
                let folded = self.groups.iter().any(|x| x.id == g && x.folded);
                if !folded {
                    self.leave(g);
                }
                if let Some(x) = self.groups.iter_mut().find(|x| x.id == g) {
                    x.folded = !folded;
                }
            }
            Name(g, name) => {
                if let Some(x) = self.groups.iter_mut().find(|x| x.id == g) {
                    x.name = name.chars().filter(|c| !c.is_control()).take(40).collect();
                }
            }
            Color(g, c) => {
                if let Some(x) = self.groups.iter_mut().find(|x| x.id == g) {
                    x.color = c;
                }
            }
            Add(g) => {
                let (first, count) = self.span(g);
                if count == 0 {
                    return true;
                }
                let mut tab = Tab::blank();
                tab.group = g;
                self.tabs.insert(first + count, tab);
                if self.at >= first + count {
                    self.at += 1;
                }
                self.activate(first + count);
            }
            Ungroup(g) => self.tabs.iter_mut().filter(|t| t.group == g).for_each(|t| t.group = 0),
            CloseGroup(g) => {
                if self.tabs.iter().all(|t| t.group == g) {
                    self.tabs.push(Tab::blank());
                }
                self.leave(g);
                self.drop_all(|_, t| t.group == g);
            }
        }
        if self.tabs.is_empty() {
            return false;
        }
        self.arrange();
        true
    }
    // The tab in front is never hidden.
    pub(super) fn unfold(&mut self) {
        let g = self.current().group;
        if let Some(x) = self.groups.iter_mut().find(|x| x.id == g && g != 0) {
            x.folded = false;
        }
    }
    // The next visible tab, around the end.
    pub(super) fn beside(&self, right: bool) -> usize {
        let n = self.tabs.len();
        let mut i = self.at;
        for _ in 0..n {
            i = if right { i + 1 } else { i + n - 1 } % n;
            if !self.folded(i) {
                break;
            }
        }
        i
    }
    pub(super) fn save(&self) -> Session {
        let kept: Vec<&Tab> = self.tabs.iter().filter(|t| !t.url.is_empty()).collect();
        Session {
            at: kept.iter().position(|t| t.key == self.current().key).unwrap_or(0),
            tabs: kept.iter().map(|t| (t.url.clone(), t.title.clone(), t.pinned, t.group)).collect(),
            groups: self.groups.iter().filter(|g| kept.iter().any(|t| t.group == g.id)).cloned().collect(),
        }
    }
    pub(super) fn load(&mut self, s: Session) {
        self.groups = s.groups;
        let known: Vec<u32> = self.groups.iter().map(|g| g.id).collect();
        self.tabs = s
            .tabs
            .into_iter()
            .map(|(url, title, pinned, group)| Tab {
                url,
                title,
                pinned,
                group: if known.contains(&group) { group } else { 0 },
                ..Tab::blank()
            })
            .collect();
        self.at = s.at.min(self.tabs.len() - 1);
        self.arrange();
        self.unfold();
        self.activate(self.at);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    // "a b* 1:c 1:d": the star is a pinned tab, the number a group.
    fn make(names: &str) -> Browser {
        let mut b = Browser::new();
        b.tabs.clear();
        for n in names.split(' ') {
            let (group, name) = n.split_once(':').map_or((0, n), |(g, n)| (g.parse().unwrap(), n));
            let mut t = Tab::blank();
            t.title = name.trim_end_matches('*').into();
            t.pinned = name.ends_with('*');
            t.group = group;
            if group != 0 && !b.groups.iter().any(|g| g.id == group) {
                b.groups.push(Group { id: group, name: String::new(), color: 1, folded: false });
            }
            b.tabs.push(t);
        }
        b
    }
    fn show(b: &Browser) -> String {
        let name = |t: &Tab| {
            let g = if t.group == 0 { String::new() } else { format!("{}:", t.group) };
            format!("{g}{}{}", t.title, if t.pinned { "*" } else { "" })
        };
        b.tabs.iter().map(name).collect::<Vec<_>>().join(" ")
    }
    fn key(b: &Browser, name: &str) -> u64 {
        b.tabs.iter().find(|t| t.title == name).unwrap().key
    }
    #[test]
    fn keeps_groups_together() {
        let mut b = make("a 1:b c 1:d e*");
        b.at = 2;
        b.arrange();
        assert_eq!(show(&b), "e* a 1:b 1:d c");
        assert_eq!(b.current().title, "c");
    }
    #[test]
    fn moving_enters_and_leaves_groups() {
        let mut b = make("a 1:b 1:c d");
        let a = key(&b, "a");
        let mut seen = vec![];
        for right in [true, true, true, true, true, true, false] {
            b.arranged(Do::Step(a, right));
            seen.push(show(&b));
        }
        assert_eq!(
            seen,
            [
                "1:a 1:b 1:c d", "1:b 1:a 1:c d", "1:b 1:c 1:a d", "1:b 1:c a d", "1:b 1:c d a",
                "1:b 1:c d a", "1:b 1:c a d",
            ]
        );
        assert_eq!(b.current().title, "a");
        // A folded group is passed as a whole.
        b.arranged(Do::Fold(1));
        b.arranged(Do::Step(a, false));
        assert_eq!(show(&b), "a 1:b 1:c d");
        b.arranged(Do::Step(a, true));
        assert_eq!(show(&b), "1:b 1:c a d");
    }
    #[test]
    fn groups_fold_and_close() {
        let mut b = make("1:a 1:b c");
        b.arranged(Do::Fold(1));
        assert_eq!((b.current().title.as_str(), b.beside(true), b.folded(0)), ("c", 2, true));
        b.arranged(Do::Join(key(&b, "c"), 0));
        assert_eq!((show(&b).as_str(), b.groups.len()), ("1:a 1:b 2:c", 2));
        b.arranged(Do::Name(2, "Work\n".into()));
        assert_eq!(b.groups[1].name, "Work");
        // The group with the front tab opens, and an empty group goes.
        b.arranged(Do::Join(key(&b, "c"), 1));
        assert_eq!((show(&b).as_str(), b.groups.len(), b.groups[0].folded), ("1:a 1:b 1:c", 1, false));
        b.arranged(Do::Leave(key(&b, "a")));
        assert_eq!(show(&b), "1:b 1:c a");
        b.arranged(Do::CloseGroup(1));
        assert_eq!((show(&b).as_str(), b.groups.len()), ("a", 0));
        b.arranged(Do::Join(key(&b, "a"), 0));
        // Closing everything leaves a new tab.
        b.arranged(Do::CloseGroup(1));
        assert_eq!((b.tabs.len(), b.current().url.is_empty()), (1, true));
    }
    #[test]
    fn pins_and_closes() {
        let mut b = make("a b c d");
        b.arranged(Do::Pin(key(&b, "c")));
        assert_eq!(show(&b), "c* a b d");
        b.arranged(Do::Step(key(&b, "c"), true));
        assert_eq!(show(&b), "c* a b d");
        b.arranged(Do::Right(key(&b, "a")));
        assert_eq!(show(&b), "c* a");
        b.arranged(Do::Pin(key(&b, "c")));
        assert_eq!(show(&b), "c a");
        b.arranged(Do::Others(key(&b, "a")));
        assert_eq!(show(&b), "a");
    }
    #[test]
    fn a_session_returns() {
        let mut b = make("p* 1:a 1:b c");
        for t in &mut b.tabs {
            t.url = format!("https://{}.example/", t.title);
        }
        b.groups[0].name = "Read".into();
        b.at = 3;
        let saved = b.save();
        let mut again = Browser::new();
        // Nothing may start an engine in this test.
        again.groups = saved.groups.clone();
        assert_eq!((saved.at, saved.tabs.len(), saved.groups[0].name.as_str()), (3, 4, "Read"));
        assert_eq!(saved.tabs[1], ("https://a.example/".into(), "a".into(), false, 1));
    }
}
