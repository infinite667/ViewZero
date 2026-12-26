// The small panel under the Vault button: a saved login for the page in front, and the question
// after a sign-in. The words are those of passwords.rs on Windows.
use super::*;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_popdown(p: P);
    fn gtk_popover_set_modal(p: P, on: i32);
    fn gtk_label_set_ellipsize(l: P, how: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_date_time_new_from_unix_local(at: i64) -> P;
    fn g_date_time_format(d: P, format: Str) -> *mut c_char;
    fn g_date_time_unref(d: P);
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Page {
    #[default]
    None,
    SignIn,
    Logins,
    Save,
}
#[derive(Clone)]
struct Typed {
    view: usize,
    site: String,
    user: String,
    pass: Zeroizing<String>,
}
#[derive(Default)]
struct State {
    page: Page,
    note: String,
    fields: Vec<usize>,
    ids: Vec<u64>,
    waiting: Option<Typed>,
    // The form that was last offered a login, so that a closed panel stays closed.
    offered: Option<(usize, String, u64)>,
    quiet: Vec<(usize, String)>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static PANEL: Cell<P> = const { Cell::new(NIL) };
    static BODY: Cell<P> = const { Cell::new(NIL) };
    pub static BUTTON: Cell<P> = const { Cell::new(NIL) };
}
#[derive(Clone, Copy)]
enum Do {
    Unlock = 1,
    Save,
    Both,
    Later,
    Never,
    Manage,
    Strong,
}

// ---- What is saved
// The address without "www.", because both are the same site to the person.
fn plain(site: &str) -> String {
    site.replacen("://www.", "://", 1)
}
pub fn same(a: &str, b: &str) -> bool {
    plain(a) == plain(b)
}
pub fn matching(site: &str) -> Vec<Entry> {
    let mut list = unlocked().and_then(|v| v.list().ok()).unwrap_or_default();
    list.retain(|e| same(&e.site, site));
    list.sort_by_key(|e| std::cmp::Reverse(e.changed));
    list
}
// The sites with a saved login, so that a locked Vault can offer to open for them.
pub fn index() {
    let Some(list) = unlocked().and_then(|v| v.list().ok()) else { return };
    let mut sites: Vec<String> = list.iter().map(|e| plain(&e.site)).collect();
    sites.sort();
    sites.dedup();
    let text = sites.join("\n");
    if files::read("logins.txt") != text {
        files::write("logins.txt", &text);
    }
}
// Adds an entry, or replaces the password of the same person on the same site.
pub fn put(list: &mut Vec<Entry>, site: &str, user: &str, pass: &str, when: u64) -> bool {
    let mine = |e: &&mut Entry| same(&e.site, site) && e.user == user;
    // Someone can keep two passwords. The newer one is the one that changed.
    if let Some(e) = list.iter_mut().filter(mine).max_by_key(|e| e.changed) {
        if e.pass == pass {
            return false;
        }
        (e.pass, e.changed) = (pass.into(), when);
        return true;
    }
    add(list, site, user, pass, when);
    true
}
fn add(list: &mut Vec<Entry>, site: &str, user: &str, pass: &str, when: u64) {
    let id = list.iter().map(|e| e.id).max().unwrap_or(0) + 1;
    list.push(Entry { id, site: site.into(), user: user.into(), pass: pass.into(), changed: when });
}
fn already(t: &Typed) -> bool {
    matching(&t.site).iter().any(|e| e.pass == *t.pass && (e.user == t.user || t.user.is_empty()))
}
// A form for a new password often has no name in it. One saved account is a safe guess.
fn name_of(t: &Typed) -> String {
    match &matching(&t.site)[..] {
        [one] if t.user.is_empty() => one.user.clone(),
        _ => t.user.clone(),
    }
}
fn field(n: usize) -> Option<Zeroizing<String>> {
    let entry = STATE.with_borrow(|s| s.fields.get(n).copied())?;
    Some(unsafe { typed(entry as P) })
}
// The name in the question, which the person can correct.
fn name_now(t: &Typed) -> String {
    match field(0).filter(|_| unlocked().is_some()) {
        Some(name) => name.trim().to_owned(),
        None => name_of(t),
    }
}
fn differs(t: &Typed) -> bool {
    let name = name_of(t);
    matching(&t.site).iter().any(|e| e.user == name)
}
fn wanted() -> bool {
    page::pref("passwords", true) || path().exists()
}
fn waiting() -> Option<Typed> {
    STATE.with_borrow(|s| s.waiting.clone())
}
fn done() {
    STATE.with_borrow_mut(|s| s.waiting = None);
}

// ---- When it opens
pub unsafe fn offer(view: P, site: String, user: String, pass: Zeroizing<String>) {
    let t = Typed { view: view as usize, site, user, pass };
    let front = front().is_some_and(|f| f.0 == view);
    if private() || !page::pref("passwords", true) || !front || sites::choice(&t.site, "password") == Some(false) || already(&t) {
        return;
    }
    STATE.with_borrow_mut(|s| s.waiting = Some(t));
    show(Page::Save);
}
// After the Vault was opened or made on its own page while a password waits.
pub unsafe fn opened() {
    index();
    if let Some(t) = waiting() {
        if already(&t) {
            done();
        } else {
            page::close();
            show(Page::Save);
        }
    }
}
// Offers a saved login when the page in front asks for one.
unsafe extern "C" fn look(_: P) -> i32 {
    let front = front();
    let now = STATE.with_borrow(|s| s.page);
    // The question belongs to the page that was in front.
    if let (Page::Save, Some(t)) = (now, waiting()) {
        if front.as_ref().is_none_or(|f| f.0 as usize != t.view) {
            act(NIL, Do::Later as usize as P);
        }
        return 0;
    }
    let form = front.as_ref().and_then(|(view, site)| {
        let manager = webkit_web_view_get_user_content_manager(*view) as usize;
        let form = PAGES.with_borrow(|p| p.get(&manager).filter(|p| p.enter).and_then(|p| p.form.clone()));
        let kind = form.filter(|f| f.0 == *site && f.1 > 0)?.1;
        Some((*view as usize, site.clone(), kind))
    });
    let quiet = STATE.with_borrow_mut(|s| {
        if let Some((view, site)) = &front {
            s.quiet.retain(|q| q.0 != *view as usize || q.1 == *site);
        }
        front.as_ref().is_some_and(|f| s.quiet.iter().any(|q| q.0 == f.0 as usize))
    });
    let Some((view, site, kind)) = form.filter(|_| !quiet && wanted() && page::pref("recommend", true)) else {
        // The form went away, for example because the person signed in.
        if now == Page::SignIn {
            hide();
        }
        return 0;
    };
    let at = Some((view, string(webkit_web_view_get_uri(view as P)), kind));
    if STATE.with_borrow(|s| s.offered == at) || !matches!(now, Page::None | Page::SignIn) || !path().exists() || page::open() {
        return 0;
    }
    let saved = match unlocked() {
        Some(_) => !matching(&site).is_empty(),
        None => files::read("logins.txt").lines().any(|l| l == plain(&site)),
    };
    if saved {
        STATE.with_borrow_mut(|s| s.offered = at);
        show(Page::SignIn);
    }
    0
}
// Another page was loaded, so it may be offered a login again.
pub fn fresh() {
    STATE.with_borrow_mut(|s| s.offered = None);
}
pub unsafe fn recommend() {
    g_idle_add(look, NIL);
}
pub unsafe extern "C" fn pressed(_: P, _: P) {
    if STATE.with_borrow(|s| s.page) == Page::Logins {
        return hide();
    }
    show(Page::Logins);
}
unsafe extern "C" fn closed(_: P, _: P) {
    let page = STATE.with_borrow_mut(|s| {
        s.fields.clear();
        std::mem::take(&mut s.page)
    });
    if page == Page::Save {
        done();
    }
}
pub unsafe fn hide() {
    if !PANEL.get().is_null() && STATE.with_borrow(|s| s.page != Page::None) {
        gtk_popover_popdown(PANEL.get());
    }
}

// ---- What the buttons do
unsafe fn say(s: &str) {
    STATE.with_borrow_mut(|t| t.note = s.into());
    draw();
}
unsafe fn save(both: bool) {
    let (Some(t), Some(vault)) = (waiting(), unlocked()) else { return };
    let user = name_now(&t);
    let result = vault.change(|l| {
        if both {
            add(l, &t.site, &user, &t.pass, now());
        } else {
            put(l, &t.site, &user, &t.pass, now());
        }
    });
    match result {
        Ok(()) => {
            index();
            done();
            hide();
            toast("Password saved in ViewZero");
            dispatch(Event::Refresh);
        }
        Err(f) => say(explain(f)),
    }
}
unsafe extern "C" fn entered(_: P, _: P) {
    let open = unlocked().is_some();
    act(NIL, if open { Do::Save } else { Do::Unlock } as usize as P);
}
unsafe extern "C" fn later(code: P) -> i32 {
    let code = code as usize;
    let page = STATE.with_borrow(|s| s.page);
    if code >= 100 {
        let id = STATE.with_borrow(|s| s.ids.get(code - 100).copied());
        let list = unlocked().and_then(|v| v.list().ok()).unwrap_or_default();
        let (Some(e), Some((view, site))) = (list.iter().find(|e| Some(e.id) == id), front()) else { return 0 };
        if same(&e.site, &site) {
            hide();
            fill(view, &site, &e.user, &e.pass);
        }
        return 0;
    }
    const UNLOCK: usize = Do::Unlock as usize;
    const SAVE: usize = Do::Save as usize;
    const BOTH: usize = Do::Both as usize;
    const LATER: usize = Do::Later as usize;
    const NEVER: usize = Do::Never as usize;
    const MANAGE: usize = Do::Manage as usize;
    const STRONG: usize = Do::Strong as usize;
    match code {
        UNLOCK => {
            let Some(master) = field(0).filter(|m| !m.is_empty()) else { return 0 };
            match Vault::open(&path(), &master) {
                Ok(v) => keep(v),
                Err(f) => {
                    say(if f == Fault::Wrong { "That master password is not right." } else { explain(f) });
                    return 0;
                }
            };
            STATE.with_borrow_mut(|s| {
                s.fields.clear();
                s.note.clear();
            });
            index();
            dispatch(Event::Refresh);
            match (page, waiting()) {
                (Page::Save, Some(t)) if already(&t) => {
                    done();
                    hide();
                    toast("This password was already saved");
                }
                // Another password is saved, which only shows now. Ask before it changes.
                (Page::Save, Some(t)) if !differs(&t) => save(false),
                (Page::SignIn, _) if front().is_none_or(|f| matching(&f.1).is_empty()) => {
                    hide();
                    toast("Nothing is saved for this site");
                }
                _ => draw(),
            }
        }
        SAVE => save(false),
        BOTH => save(true),
        LATER => {
            if page == Page::SignIn {
                if let Some((view, site)) = front() {
                    STATE.with_borrow_mut(|s| s.quiet.push((view as usize, site)));
                }
            } else {
                done();
            }
            hide();
        }
        NEVER => {
            if !path().exists() {
                if page::pref("passwords", true) {
                    page::turn_off("passwords");
                }
            } else if let Some(t) = waiting() {
                sites::choose(&t.site, "password", Some(false));
            }
            done();
            hide();
        }
        MANAGE => {
            // The password still waits, for the case that the Vault is made now.
            let kept = waiting();
            hide();
            STATE.with_borrow_mut(|s| s.waiting = kept);
            page::go("Vault");
        }
        STRONG => {
            let Some((view, site)) = front() else { return 0 };
            hide();
            // The question after the form is sent saves it.
            let args = Zeroizing::new(serde_json::json!([site, store::suggest()]).to_string());
            let body = Zeroizing::new(format!("return window.vzNew ? window.vzNew(...{}) : false;", *args));
            evaluate(view, &body, ignore, NIL);
            gtk_widget_grab_focus(view);
        }
        _ => {}
    }
    0
}
// The panel is drawn again by most buttons, so they act after their own click has ended.
unsafe extern "C" fn act(_: P, code: P) {
    g_idle_add(later, code);
}

// ---- How it looks
unsafe fn line(into: P, s: &str, name: &str) -> P {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_label_set_ellipsize(l, 3);
    gtk_label_set_max_width_chars(l, 42);
    gtk_box_pack_start(into, l, 0, 0, 0);
    l
}
unsafe fn push(into: P, label: &str, main: bool, code: Do) {
    let b = gtk_button_new_with_label(c(label).as_ptr());
    gtk_widget_set_name(b, if main { c"main".as_ptr() } else { c"soft".as_ptr() });
    on(b, "clicked", act as P, code as usize);
    gtk_box_pack_start(into, b, 1, 1, 0);
}
unsafe fn entry(into: P, icon: &str, label: &str, code: Do) {
    let b = gtk_button_new();
    gtk_widget_set_name(b, c"item".as_ptr());
    let inside = gtk_box_new(0, 10);
    gtk_box_pack_start(inside, art::icon(icon), 0, 0, 0);
    line(inside, label, "text");
    gtk_container_add(b, inside);
    on(b, "clicked", act as P, code as usize);
    gtk_box_pack_start(into, b, 0, 0, 0);
}
unsafe fn input(into: P, label: &str, hidden: bool, value: &str) {
    line(into, label, "keys");
    let e = gtk_entry_new();
    gtk_entry_set_visibility(e, !hidden as i32);
    gtk_entry_set_text(e, c(value).as_ptr());
    on(e, "activate", entered as P, 0);
    gtk_box_pack_start(into, e, 0, 0, 2);
    STATE.with_borrow_mut(|s| s.fields.push(e as usize));
}
pub fn saved_on(at: u64) -> String {
    unsafe {
        let d = g_date_time_new_from_unix_local(at as i64);
        if d.is_null() {
            return String::new();
        }
        let s = g_date_time_format(d, c"Saved %Y-%m-%d at %H:%M".as_ptr());
        let text = string(s);
        g_free(s.cast());
        g_date_time_unref(d);
        text
    }
}
unsafe fn logins(into: P, list: &[Entry], most: usize) {
    for (i, e) in list.iter().take(most).enumerate() {
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"login".as_ptr());
        let inside = gtk_box_new(0, 8);
        let words = gtk_box_new(1, 1);
        line(words, if e.user.is_empty() { "No user name" } else { &e.user }, "strong");
        line(words, &saved_on(e.changed), "keys");
        gtk_box_pack_start(inside, words, 1, 1, 0);
        let fill = gtk_label_new(c"Fill in".as_ptr());
        gtk_widget_set_name(fill, c"accent".as_ptr());
        gtk_box_pack_end(inside, fill, 0, 0, 4);
        gtk_container_add(b, inside);
        on(b, "clicked", act as P, 100 + i);
        gtk_box_pack_start(into, b, 0, 0, 0);
        STATE.with_borrow_mut(|s| s.ids.push(e.id));
    }
}
unsafe fn head(into: P, title: &str, detail: &str) {
    let top = gtk_box_new(0, 10);
    let words = gtk_box_new(1, 1);
    line(words, title, "heading");
    line(words, detail, "keys");
    gtk_box_pack_start(top, words, 1, 1, 0);
    let close = gtk_button_new();
    gtk_widget_set_name(close, c"item".as_ptr());
    gtk_widget_set_valign(close, 1);
    gtk_container_add(close, art::icon("close"));
    on(close, "clicked", act as P, Do::Later as usize);
    gtk_box_pack_end(top, close, 0, 0, 0);
    gtk_box_pack_start(into, top, 0, 0, 0);
}
unsafe fn unlock_form(into: P, label: &str) {
    input(into, label, true, "");
}
unsafe fn draw() {
    let (page, note) = STATE.with_borrow_mut(|s| {
        s.fields.clear();
        s.ids.clear();
        (s.page, s.note.clone())
    });
    if !BODY.get().is_null() {
        gtk_widget_destroy(BODY.get());
    }
    let body = gtk_box_new(1, 8);
    BODY.set(body);
    gtk_widget_set_size_request(body, 330, -1);
    let site = front().map_or(String::new(), |f| f.1);
    let open = unlocked().is_some();
    let exists = path().exists();
    let noted = || {
        if !note.is_empty() {
            line(body, &note, "warn");
        }
    };
    match page {
        Page::None => {}
        Page::SignIn => {
            let list = matching(&site);
            let title = match (open, list.len()) {
                (false, _) => "Log in with a saved account?",
                (_, 0 | 1) => "Log in with this account?",
                _ => "Log in with one of these?",
            };
            head(body, title, sites::name(&site));
            if open {
                logins(body, &list, 3);
                if list.len() > 3 {
                    entry(body, "lock", "More in the Vault", Do::Manage);
                }
            } else {
                noted();
                unlock_form(body, "Master password");
                push(body, "Unlock", true, Do::Unlock);
            }
        }
        Page::Logins => {
            head(body, "Passwords", sites::name(&site));
            if !exists {
                line(body, "Save your passwords encrypted on this PC.", "text");
                push(body, "Set up", true, Do::Manage);
            } else if !open {
                noted();
                unlock_form(body, "Master password");
                push(body, "Unlock", true, Do::Unlock);
            } else {
                noted();
                let list = matching(&site);
                if list.is_empty() {
                    line(body, "Nothing is saved for this site yet.", "keys");
                }
                logins(body, &list, 5);
                let form = front().and_then(|(view, site)| {
                    let manager = webkit_web_view_get_user_content_manager(view) as usize;
                    PAGES.with_borrow(|p| p.get(&manager)?.form.clone()).filter(|f| f.0 == site)
                });
                if form.is_some_and(|f| f.1 == 2) {
                    entry(body, "key", "Suggest a strong password", Do::Strong);
                }
                entry(body, "gear", "Open the Vault", Do::Manage);
            }
        }
        Page::Save => {
            let Some(t) = waiting() else { return };
            let same = open && differs(&t);
            let site = sites::name(&t.site);
            let detail = if same {
                format!("{site}  ·  the saved one is different")
            } else if !matching(&t.site).is_empty() {
                format!("{site}  ·  your other logins stay")
            } else {
                site.to_owned()
            };
            head(body, if same { "Update this password?" } else { "Save this password?" }, &detail);
            noted();
            if !exists {
                line(body, "ViewZero can keep it encrypted on this PC.", "text");
                line(body, "First choose a master password.", "keys");
            } else if !open {
                unlock_form(body, "Unlock with your master password");
            } else {
                input(body, "User name", false, &name_of(&t));
                line(body, &format!("Password   {}", "•".repeat(t.pass.chars().count().min(24))), "keys");
            }
            let row = gtk_box_new(0, 8);
            gtk_box_set_homogeneous(row, 1);
            match (exists, open) {
                (false, _) => push(row, "Set up", true, Do::Manage),
                (_, false) => push(row, "Save", true, Do::Unlock),
                _ => push(row, if same { "Update" } else { "Save" }, true, Do::Save),
            }
            if same {
                push(row, "Keep both", false, Do::Both);
                push(row, "Not now", false, Do::Later);
            } else {
                push(row, "Not now", false, Do::Later);
                push(row, "Never", false, Do::Never);
            }
            gtk_box_pack_start(body, row, 0, 0, 2);
        }
    }
    gtk_container_add(PANEL.get(), body);
    gtk_widget_show_all(body);
}
unsafe fn show(page: Page) {
    if BUTTON.get().is_null() {
        return;
    }
    if PANEL.get().is_null() {
        let p = gtk_popover_new(BUTTON.get());
        gtk_widget_set_name(p, c"panel".as_ptr());
        on(p, "closed", closed as P, 0);
        PANEL.set(p);
    }
    STATE.with_borrow_mut(|s| {
        s.page = page;
        s.note.clear();
    });
    // What opens by itself must not take the keyboard from the page.
    gtk_popover_set_modal(PANEL.get(), (page == Page::Logins) as i32);
    draw();
    extra::show_panel(PANEL.get());
    let first = STATE.with_borrow(|s| s.fields.first().copied());
    if let (Page::Logins, Some(first)) = (page, first) {
        gtk_widget_grab_focus(first as P);
    }
}

// ---- Locking with the screen
// The desktops announce it under names of their own, but with the same signal.
unsafe extern "C" fn screen(_: P, _: Str, _: Str, _: Str, _: Str, values: P, _: P) {
    let mut on: i32 = 0;
    g_variant_get(values, c"(b)".as_ptr(), &mut on as *mut i32);
    if on != 0 && !page::pref("vault_stay", false) {
        page::lock();
        hide();
    }
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(kind: i32, cancel: P, error: P) -> P;
    #[allow(clippy::type_complexity)]
    fn g_dbus_connection_signal_subscribe(c: P, sender: Str, interface: Str, member: Str, path: Str, arg: Str, flags: i32, f: unsafe extern "C" fn(P, Str, Str, Str, Str, P, P), data: P, free: P) -> u32;
    fn g_variant_get(v: P, format: Str, ...);
}
pub unsafe fn begin() {
    let bus = g_bus_get_sync(2, NIL, NIL);
    if bus.is_null() {
        return;
    }
    for name in [c"org.freedesktop.ScreenSaver", c"org.gnome.ScreenSaver", c"org.cinnamon.ScreenSaver", c"org.mate.ScreenSaver", c"org.xfce.ScreenSaver"] {
        g_dbus_connection_signal_subscribe(bus, std::ptr::null(), name.as_ptr(), c"ActiveChanged".as_ptr(), std::ptr::null(), std::ptr::null(), 0, screen, NIL, NIL);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_one_for_each_person() {
        let mut l = vec![];
        assert!(put(&mut l, "https://a.example", "me", "1", 1));
        assert!(!put(&mut l, "https://www.a.example", "me", "1", 2));
        assert!(put(&mut l, "https://a.example", "me", "2", 3));
        assert!(put(&mut l, "https://a.example", "you", "3", 4));
        // Both kept: a later change goes to the newer one.
        add(&mut l, "https://a.example", "me", "second", 5);
        assert!(put(&mut l, "https://a.example", "me", "third", 6));
        assert_eq!((l.len(), l[0].pass.as_str(), l[2].pass.as_str()), (3, "2", "third"));
    }
}
