// The Profiles page in the settings.
use super::*;
use crate::platform::profiles::{self, Gone, Me};
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Open(Me),
    New,
    Edit(u32),
    Delete(u32),
    Color(usize),
    Save,
    Back,
    Ask(bool),
}
// Which profile the form is for. None makes a new one.
pub type Form = (Option<u32>, usize);
pub fn form() -> Option<Form> {
    UI.with_borrow(|s| s.person)
}
fn set(form: Option<Form>) {
    UI.with_borrow_mut(|s| (s.person, s.hover, s.scroll) = (form, None, 0));
    drop_fields();
    if let Some((id, _)) = form {
        let all = profiles::all();
        let name = match id {
            Some(id) => all.list.iter().find(|p| p.id == id).map_or(String::new(), |p| p.name.clone()),
            None => profiles::suggested(&all),
        };
        unsafe {
            add_field(&name, false, profiles::LONGEST);
            SetFocus(field(0));
            SendMessageW(field(0), 0xb1, 0, -1);
        }
    } else {
        unsafe { SetFocus(current()) };
    }
    refresh();
}
pub fn act(a: Act) {
    // Guests may open a profile, but not change one.
    if guest() && !matches!(a, Act::Open(_)) {
        return;
    }
    match a {
        Act::Open(me) => {
            hide();
            if !profiles::open(me, &[]) {
                api::alert("The new window could not be opened.");
            }
        }
        Act::New => {
            let all = profiles::all();
            if all.list.len() < profiles::MOST {
                set(Some((None, profiles::free_color(&all))));
            } else {
                api::alert("There is no room for another profile.\n\nDelete one that you no longer need.");
            }
        }
        Act::Edit(id) => {
            if let Some(p) = profiles::all().list.iter().find(|p| p.id == id) {
                set(Some((Some(id), p.color)));
            }
        }
        Act::Color(c) => UI.with_borrow_mut(|s| {
            if let Some(p) = &mut s.person {
                p.1 = c;
            }
        }),
        Act::Save => {
            let Some((id, color)) = form() else { return };
            let name = field_text(0);
            let done = match id {
                Some(id) => {
                    profiles::edit(id, &name, color);
                    true
                }
                None => profiles::create(&name, color).is_some(),
            };
            if !done {
                api::alert("The profile could not be saved on this PC.");
            }
            set(None);
            super::layout();
        }
        Act::Back => set(None),
        Act::Ask(on) => profiles::ask(on),
        Act::Delete(id) => {
            let Some(p) = profiles::all().list.into_iter().find(|p| p.id == id) else { return };
            if profiles::opened(id) {
                api::alert(&format!("Close the windows of {} first.\n\nA profile that is open cannot be deleted.", p.name));
                return;
            }
            let text = format!(
                "Delete the profile {}?\n\nIts history, bookmarks, Vault, extensions and sign-ins are deleted from this PC. This cannot be undone.",
                p.name
            );
            if api::ask(&text, "Delete", "Cancel", api::Kind::Danger) {
                match profiles::remove(id) {
                    Gone::Yes => {}
                    Gone::Open => api::alert("The profile was opened in the meantime, so it was not deleted."),
                    Gone::Busy => api::alert("The profile is still closing.\n\nTry again in a few seconds."),
                }
                super::layout();
            }
        }
    }
}
impl Draw<'_> {
    pub unsafe fn people(&mut self) {
        let (x, w) = (self.x, self.w);
        let all = profiles::all();
        if let Some((id, color)) = self.s.person {
            self.caption(if id.is_some() { "Change this profile" } else { "New profile" });
            let half = w.min(420);
            text(self.dc, rect(x + 4, self.y, w, 22), "Name", 13, 600, MUTED, false);
            self.place(0, rect(x, self.y + 23, half, 36));
            self.y += 72;
            text(self.dc, rect(x + 4, self.y, w, 22), "Color", 13, 600, MUTED, false);
            self.y += 26;
            for (i, theme) in THEMES.iter().enumerate() {
                let r = rect(x + i as i32 * 34, self.y, 26, 26);
                self.hit(r, Click::Person(Act::Color(i)));
                self.g.panel(r, 13, theme.1);
                if i == color {
                    self.g.glyph(r, 0xe73e, 12, 0x15131c);
                }
            }
            self.y += 42;
            if id.is_none() {
                self.info("It starts empty, with its own history, bookmarks, Vault, extensions and settings.");
            }
            let label = if id.is_some() { "Save" } else { "Create" };
            self.button(rect(x, self.y, 150, 36), label, Click::Person(Act::Save), true);
            self.button(rect(x + 160, self.y, 120, 36), "Cancel", Click::Person(Act::Back), false);
            self.y += 48;
            return;
        }
        for p in &all.list {
            let y = self.y;
            self.y += 72;
            if y + 66 < 0 || y >= self.h {
                continue;
            }
            let here = Me::One(p.id) == profiles::me();
            self.g.panel(rect(x, y, w, 66), 12, CARD);
            picker::face(&self.g, self.dc, x + 13, y + 11, 44, p);
            let mut right = x + w - 12;
            let mut buttons = vec![];
            if p.id != 0 && !here && !guest() {
                buttons.push(("Delete", 70, Act::Delete(p.id)));
            }
            if !guest() {
                buttons.push(("Edit", 58, Act::Edit(p.id)));
            }
            if !here {
                buttons.push(("Open", 64, Act::Open(Me::One(p.id))));
            }
            for (label, wide, act) in buttons {
                right -= wide;
                self.button(rect(right, y + 16, wide, 34), label, Click::Person(act), label == "Open");
                right -= 7;
            }
            let room = right - x - 74;
            text(self.dc, rect(x + 70, y + 9, room, 26), &p.name, 15, 600, WHITE, false);
            let about = match (here, p.id) {
                (true, _) => "This window",
                (_, 0) => "The first profile",
                _ => "On this PC",
            };
            text(self.dc, rect(x + 70, y + 34, room, 22), about, 13, 400, MUTED, false);
        }
        if !guest() {
            self.option("Another profile", "For work, school or someone else on this PC.", "Create new", Click::Person(Act::New), true);
        }
        self.option("Guest mode", "A window that starts empty and keeps nothing.", "Open", Click::Person(Act::Open(Me::Guest)), false);
        if !guest() && all.list.len() > 1 {
            self.option(
                "Ask at the start",
                "Off opens the profile that you used last.",
                if all.ask { "On" } else { "Off" },
                Click::Person(Act::Ask(!all.ask)),
                all.ask,
            );
        }
        self.info("Each profile has its own history, bookmarks, Vault, sign-ins, extensions and settings.");
        self.info("They are stored only on this PC. No account and no online service is involved.");
    }
}
