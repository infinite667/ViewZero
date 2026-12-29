// The Vault page, laid out like the Settings page of the Windows version.
use super::*;
use std::path::PathBuf;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_overlay_add_overlay(o: P, w: P);
    fn gtk_widget_get_preferred_size(w: P, minimum: P, natural: P);
}
#[repr(C)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    None,
    Add,
    Edit(u64),
    Master,
    Backup,
}
struct State {
    page: P,
    body: P,
    note: P,
    inputs: Vec<P>,
    rows: Vec<(P, String)>,
    ids: Vec<u64>,
    form: Form,
    shown: Option<u64>,
    restore: Option<PathBuf>,
    // The page in front when the Vault was opened.
    here: Option<(P, String)>,
    listed: bool,
    section: usize,
    hero: [P; 2],
    // Holds the icon at the right of the header.
    icon: P,
    nav: Vec<P>,
}
thread_local! {
    pub static LAYER: Cell<P> = const { Cell::new(NIL) };
    static STATE: RefCell<State> = const { RefCell::new(State {
        page: NIL, body: NIL, note: NIL, inputs: vec![], rows: vec![], ids: vec![], form: Form::None,
        shown: None, restore: None, here: None, listed: false,
        section: VAULT, hero: [NIL; 2], icon: NIL, nav: vec![],
    }) };
}
const VAULT: usize = 8;
// The same box as on Windows: under the toolbar at the right edge. A small window shrinks it.
unsafe extern "C" fn position(layer: P, child: P, area: *mut Area, _: P) -> i32 {
    let page = STATE.with(|s| s.try_borrow().map_or(NIL, |s| s.page));
    if child != page || page.is_null() {
        return 0;
    }
    gtk_widget_get_preferred_size(child, NIL, NIL);
    let (w, h) = (gtk_widget_get_allocated_width(layer), gtk_widget_get_allocated_height(layer));
    let width = sc(920).min(w - sc(20)).max(1);
    let height = sc(600).min(h - sc(58)).max(1);
    *area = Area { x: w - width - sc(10), y: sc(48), width, height };
    1
}
#[path = "linux_pages.rs"]
mod pages;
pub use pages::{name_profile, flip_pref, flip_marks, apply_strict, pref, save_tabs, saved_tabs, visited};
const NAV: [(&str, &str); 14] = [
    ("Appearance", "M3 3h11v5M14 12v3H3V3M7 11l8-8 1.5 1.5-8 8-2 .5z"),
    ("Performance", "M2 2h14v14H2zM4 12l3-4 3 2 4-5"),
    ("Shields", "M9 2l6 2v5c0 4-3 6-6 7-3-1-6-3-6-7V4z"),
    ("Privacy", "M4 8h10v8H4zM6 8V5a3 3 0 0 1 6 0v3"),
    ("Downloads", "M9 2v10M5 8l4 4 4-4M3 16h12"),
    ("Torrents", "M6 2h6v10H6zM6 5h6M9 12v4M5 16h8"),
    ("History", "M3 9a6 6 0 1 0 2-4.5M3 2v3h3M9 6v4l3 1"),
    ("Bookmarks", "M9 2l2 5h5l-4 3.5L13.500 16 9 13l-4.500 3L6 10.500 2 7h5z"),
    ("Vault", "M11 10a4 4 0 1 0-3-1.3L2 14v2h3v-2h2v-2h1zM12.500 5.500h.1"),
    ("Translation", "M2 15L6 4l4 11M3.500 11h5M11 3h6M14 3v2c0 3-2 5-3 6M12 6c1 2 3 4 5 5"),
    ("Profiles", "M9 3a3.500 3.500 0 1 0 .1 0zM3 16c0-6 12-6 12 0"),
    ("Open tabs", "M2 2h14v14H2zM9 2v14M2 9h14"),
    ("Shortcuts", "M2 5h14v9H2zM5 8h1M8.500 8h1M12 8h1M5 11h8"),
    ("About", "M9 2a7 7 0 1 0 .1 0zM9 8v5M9 5v1"),
];
const CSS: &str = r#"#vaultpage { background-color:#14121b; border:1px solid #3d3654; border-radius:10px; padding:10px; }
#vaultpage box { background-color:transparent; }
#vaultpage #side { background-color:#201d29; border-radius:15px; padding:8px 6px; }
#vaultpage scrolledwindow, #vaultpage viewport { background-color:#14121b; border:none; }
#vaultpage #side scrolledwindow, #vaultpage #side viewport { background-color:transparent; }
#vaultpage #brand { font-size:18px; font-weight:700; }
#vaultpage #nav, #vaultpage #here { background:transparent; border:none; border-radius:8px; padding:2px 9px; font-size:14px; min-height:28px; }
#vaultpage #nav:hover { background-color:#433953; } #vaultpage #here { background-color:#393049; }
#vaultpage #done { background-color:#393049; border:none; font-weight:700; min-height:26px; }
#vaultpage #hero { background-image:linear-gradient(to right,#8153ef,#ac86ff); border-radius:15px; padding:14px 22px; min-height:58px; }
#vaultpage #hero #donate { background-image:none; background-color:#ffffff; border:none; border-radius:17px; min-height:34px; padding:0 18px; } #vaultpage #hero #donate label { color:#201d29; font-weight:700; font-size:13px; } #vaultpage #hero #donate:hover { background-color:#e6dcff; }
#vaultpage #hero #face { background:none; border:none; padding:0; border-radius:29px; } #vaultpage #hero #face:hover { background-color:rgba(255,255,255,0.35); }
#vaultpage #title { font-size:24px; font-weight:700; color:#ffffff; }
#vaultpage #caption { font-size:16px; font-weight:600; }
#vaultpage #info, #vaultpage #detail { color:#bab5c9; }
#vaultpage #label { color:#bab5c9; font-weight:700; }
#vaultpage #note { color:#ffb453; font-weight:600; }
#vaultpage entry { background-color:#1d1a26; border:1px solid #484057; border-radius:9px; min-height:32px; }
#vaultpage entry:focus { border-color:#af86ff; }
#vaultpage #main { background-color:#8052f0; border:none; font-weight:700; min-height:26px; }
#vaultpage #soft { background-color:#383246; border:none; font-weight:700; min-height:22px; }
#vaultpage #card { background-color:#24212f; border-radius:11px; padding:7px 12px; }
#vaultpage #site { font-size:14px; font-weight:600; }"#;

pub fn showing(name: &str) -> bool {
    STATE.with_borrow(|s| !s.page.is_null() && NAV[s.section].0 == name)
}
pub fn open() -> bool {
    STATE.with_borrow(|s| !s.page.is_null())
}
pub unsafe fn close() {
    let page = STATE.with_borrow_mut(|s| {
        (s.form, s.shown, s.restore, s.here) = (Form::None, None, None, None);
        s.inputs.clear();
        s.rows.clear();
        s.nav.clear();
        s.section = VAULT;
        std::mem::replace(&mut s.page, NIL)
    });
    if !page.is_null() {
        gtk_widget_destroy(page);
        extra::redraw();
    }
}
unsafe fn named(w: P, name: &str) -> P {
    gtk_widget_set_name(w, c(name).as_ptr());
    w
}
unsafe fn words(into: P, name: &str, s: &str) -> P {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_label_set_line_wrap(l, 1);
    gtk_box_pack_start(into, l, 0, 0, 0);
    l
}
unsafe fn picture(path: &str, size: u32, colour: &str) -> P {
    art::image(size, size, &format!(r#"<path transform="scale({})" d="{path}" fill="none" stroke="{colour}" stroke-width="1.2"/>"#, size as f32 / 18.0))
}
unsafe fn press(into: P, label: &str, name: &str, width: i32, code: usize) -> P {
    let b = gtk_button_new_with_label(c(label).as_ptr());
    gtk_widget_set_name(b, c(name).as_ptr());
    gtk_widget_set_size_request(b, width, -1);
    gtk_widget_set_valign(b, 3);
    on(b, "clicked", act as P, code);
    gtk_box_pack_start(into, b, 0, 0, 0);
    b
}
unsafe fn row(into: P) -> P {
    let r = gtk_box_new(0, 10);
    gtk_box_pack_start(into, r, 0, 0, 3);
    r
}
unsafe fn input(into: P, label: &str, hidden: bool, value: &str) -> P {
    words(into, "label", label);
    let line = row(into);
    let e = gtk_entry_new();
    gtk_entry_set_visibility(e, !hidden as i32);
    gtk_entry_set_text(e, c(value).as_ptr());
    gtk_widget_set_size_request(e, 420, -1);
    on(e, "activate", entered as P, 0);
    gtk_box_pack_start(line, e, 0, 0, 0);
    STATE.with_borrow_mut(|s| s.inputs.push(e));
    e
}
unsafe fn say(s: &str) {
    let note = STATE.with_borrow(|s| s.note);
    if !note.is_null() {
        gtk_label_set_text(note, c(s).as_ptr());
    }
}

pub unsafe extern "C" fn toggle(_: P, _: P) {
    if open() {
        close();
        return;
    }
    let style = gtk_css_provider_new();
    let css = format!("{CSS} #vaultpage #theme {{ background-color:#24212f; border:2px solid #393445; border-radius:11px; padding:7px 4px; }} #vaultpage #chosen {{ background-color:#24212f; border:2px solid #af86ff; border-radius:11px; padding:7px 4px; }} #vaultpage #theme box, #vaultpage #chosen box {{ background-color:transparent; }}");
    gtk_css_provider_load_from_data(style, c(&super::panels::themed(&css)).as_ptr(), -1, NIL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), style, 602);
    g_object_unref(style);
    let page = named(gtk_box_new(0, 18), "vaultpage");
    // The toolbar stays usable, and the page behind stays in view.
    thread_local!(static PLACED: Cell<bool> = const { Cell::new(false) });
    if !PLACED.replace(true) {
        on(LAYER.get(), "get-child-position", position as P, 0);
    }

    let side = named(gtk_box_new(1, 1), "side");
    gtk_widget_set_size_request(side, 180, -1);
    let brand = row(side);
    gtk_box_pack_start(brand, art::mark(), 0, 0, 8);
    words(brand, "brand", "ViewZero");
    // The list scrolls in a low window, so that Done stays in view.
    let list = gtk_box_new(1, 1);
    for (i, (title, shape)) in NAV.iter().enumerate() {
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"nav".as_ptr());
        STATE.with_borrow_mut(|s| s.nav.push(b));
        let line = gtk_box_new(0, 14);
        gtk_box_pack_start(line, picture(shape, 16, "#bab5c9"), 0, 0, 0);
        words(line, "navtext", title);
        gtk_container_add(b, line);
        on(b, "clicked", section as P, i);
        gtk_box_pack_start(list, b, 0, 0, 0);
    }
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_container_add(scroll, list);
    gtk_box_pack_start(side, scroll, 1, 1, 4);
    press(side, "Done   ·   Esc", "done", -1, 1);
    gtk_box_pack_start(page, side, 0, 0, 0);

    let right = gtk_box_new(1, 8);
    let hero = named(gtk_box_new(0, 0), "hero");
    let heading = gtk_box_new(1, 4);
    let title = words(heading, "title", "Vault");
    let text = words(heading, "herotext", "");
    STATE.with_borrow_mut(|s| s.hero = [title, text]);
    gtk_box_pack_start(hero, heading, 1, 1, 0);
    let icon = gtk_box_new(0, 0);
    STATE.with_borrow_mut(|s| s.icon = icon);
    gtk_box_pack_end(hero, icon, 0, 0, 14);
    gtk_box_pack_start(right, hero, 0, 0, 0);
    let body = gtk_box_new(1, 6);
    gtk_container_set_border_width(body, 7);
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_container_add(scroll, body);
    gtk_box_pack_start(right, scroll, 1, 1, 0);
    gtk_box_pack_start(page, right, 1, 1, 0);

    let here = front();
    STATE.with_borrow_mut(|s| (s.page, s.body, s.here) = (page, body, here));
    gtk_overlay_add_overlay(LAYER.get(), page);
    crate::platform::round_corners(page);
    gtk_widget_show_all(page);
    draw();
}
unsafe extern "C" fn section(_: P, n: P) {
    let n = n as usize;
    STATE.with_borrow_mut(|s| (s.section, s.form, s.shown, s.restore) = (n, Form::None, None, None));
    draw();
}
// Opens the settings on one page, from a shortcut or the menu.
pub unsafe fn go(name: &str) {
    let Some(n) = NAV.iter().position(|(title, _)| *title == name) else { return };
    if !open() {
        toggle(NIL, NIL);
    }
    section(NIL, n as P);
}
unsafe fn about(body: P) {
    words(body, "caption", "\nHow they are protected");
    for line in [
        "AES-256-GCM encrypts them. 256-bit keys also hold against quantum computers.",
        "Argon2id makes each guess of the master password cost 256 MB and about a second.",
        "A secret in a second file, readable only by your Linux user, is needed to open the Vault.",
        "A program that controls this PC or your user account could still read them.",
    ] {
        words(body, "info", line);
    }
}
unsafe fn draw() {
    let body = STATE.with_borrow_mut(|s| {
        s.inputs.clear();
        s.rows.clear();
        s.ids.clear();
        s.note = NIL;
        s.listed = false;
        s.body
    });
    if body.is_null() {
        return;
    }
    gtk_container_foreach(body, remove, NIL);
    let (at, hero, nav) = STATE.with_borrow(|s| (s.section, s.hero, s.nav.clone()));
    for (i, &b) in nav.iter().enumerate() {
        gtk_widget_set_name(b, if i == at { c"here".as_ptr() } else { c"nav".as_ptr() });
    }
    gtk_label_set_text(hero[0], c(NAV[at].0).as_ptr());
    gtk_label_set_text(hero[1], c(pages::about_page(NAV[at].0)).as_ptr());
    let icon = STATE.with_borrow(|s| s.icon);
    gtk_container_foreach(icon, remove, NIL);
    if NAV[at].0 == "About" {
        pages::donate(icon);
    } else {
        // The soft circles behind the icon, as on Windows.
        let circles: String = (0..7).map(|i| format!(r##"<rect x="{}" y="0" width="{}" height="68" rx="34" fill="#fff" fill-opacity="0.035"/>"##, i * 10, 132 - i * 10)).collect();
        let mark = format!(r##"<path transform="translate(70 16) scale(2)" d="{}" fill="none" stroke="#f8f7ff" stroke-width="1.2"/>"##, NAV[at].1);
        gtk_box_pack_start(icon, art::image(132, 68, &(circles + &mark)), 0, 0, 0);
    }
    gtk_widget_show_all(icon);
    if at != VAULT {
        pages::draw(NAV[at].0, body);
        gtk_widget_show_all(body);
        return;
    }
    let (form, restore) = STATE.with_borrow(|s| (s.form, s.restore.clone()));
    let note = |body| {
        let l = words(body, "note", "");
        STATE.with_borrow_mut(|s| s.note = l);
    };
    let open = unlocked();
    if private() {
        words(body, "info", "Private windows can fill in passwords but never save them.");
    }
    if restore.is_some() {
        words(body, "caption", "Backup chosen");
        words(body, "info", "Unlock it with its master password.");
        note(body);
        input(body, "Master password", true, "");
        let line = row(body);
        press(line, "Unlock", "main", 200, 3);
        press(line, "Cancel", "soft", 200, 11);
    } else if !path().exists() {
        words(body, "caption", "Choose a master password");
        words(body, "info", "It opens all saved passwords. ViewZero never stores or sends it.");
        words(body, "info", "If you forget it, nobody can recover your passwords. Write it down in a safe place.");
        note(body);
        input(body, "Master password, at least 10 characters", true, "");
        input(body, "The same again", true, "");
        let line = row(body);
        press(line, "Create", "main", 200, 2);
        press(line, "Restore a backup", "soft", 200, 4);
        about(body);
    } else if let Some(v) = open {
        let list = match v.list() {
            Ok(list) => list,
            Err(f) => {
                OPEN.set(None);
                words(body, "note", explain(f));
                return;
            }
        };
        STATE.with_borrow_mut(|s| s.listed = true);
        let line = row(body);
        press(line, "Add", if form == Form::Add { "main" } else { "soft" }, 66, 5);
        press(line, "Import", "soft", 78, 15);
        press(line, "Back up", if form == Form::Backup { "main" } else { "soft" }, 86, 6);
        press(line, "Master password", if form == Form::Master { "main" } else { "soft" }, 146, 7);
        press(line, "Lock", "soft", 66, 8);
        note(body);
        match form {
            Form::None => {}
            Form::Add | Form::Edit(_) => {
                let here = STATE.with_borrow(|s| s.here.as_ref().map(|h| h.1.clone()));
                let old = list.iter().find(|e| form == Form::Edit(e.id));
                input(body, "Site", false, old.map_or(here.as_deref().unwrap_or(""), |e| &e.site));
                input(body, "User name", false, old.map_or("", |e| &e.user));
                let pass = input(body, "Password", true, old.map_or("", |e| &e.pass));
                let make = press(row(body), "Make a strong password", "soft", 200, 14);
                on(make, "clicked", generate as P, pass as usize);
            }
            Form::Master => {
                input(body, "Master password you have now", true, "");
                input(body, "New master password, at least 10 characters", true, "");
                input(body, "The new one again", true, "");
            }
            Form::Backup => {
                words(body, "info", "The backup is encrypted. It opens on any PC with the master password.");
                input(body, "Master password", true, "");
            }
        }
        if form != Form::None {
            let line = row(body);
            press(line, if form == Form::Backup { "Choose where" } else { "Save" }, "main", 150, 9);
            press(line, "Cancel", "soft", 120, 11);
        } else {
            let here = STATE.with_borrow(|s| s.here.as_ref().map(|h| h.1.clone()));
            let mine = |e: &Entry| here.as_ref().is_some_and(|h| logins::same(h, &e.site));
            pages::toggle(body, "Suggest saved logins", "Shows a small prompt on a page where you can sign in.", pref("recommend", true), 16);
            pages::toggle(body, "Offer to save passwords", "Asks after you sign in to a site. Never in private windows.", pref("passwords", true), 17);
            pages::toggle(body, "Stay unlocked", "Off locks after 10 minutes without use, and when the screen locks.", pref("vault_stay", false), 18);
            let mut order: Vec<&Entry> = list.iter().collect();
            order.sort_by_key(|e| (!mine(e), e.site.clone(), e.user.clone()));
            if order.is_empty() {
                words(body, "info", "No passwords here yet. Import takes the CSV file that other browsers export.");
            } else {
                let filter = gtk_entry_new();
                gtk_entry_set_placeholder_text(filter, c"Type to filter this list…".as_ptr());
                on(filter, "changed", filtered as P, 0);
                gtk_box_pack_start(body, filter, 0, 0, 3);
                STATE.with_borrow_mut(|s| s.inputs.push(filter));
            }
            let shown = STATE.with_borrow(|s| s.shown);
            for (i, e) in order.iter().enumerate() {
                let card = named(gtk_box_new(0, 6), "card");
                let words_box = gtk_box_new(1, 2);
                words(words_box, "site", e.site.trim_start_matches("https://"));
                let secret = if shown == Some(e.id) { e.pass.as_str() } else { "••••••••" };
                let detail = Zeroizing::new(if e.user.is_empty() { secret.to_owned() } else { format!("{}   ·   {secret}", e.user) });
                let l = words(words_box, "detail", &detail);
                gtk_label_set_max_width_chars(l, 40);
                gtk_box_pack_start(card, words_box, 1, 1, 0);
                let code = |what: usize| 100 + i * 10 + what;
                if mine(e) {
                    press(card, "Fill in", "main", 66, code(0));
                }
                press(card, if shown == Some(e.id) { "Hide" } else { "Show" }, "soft", 60, code(1));
                press(card, "Copy", "soft", 60, code(2));
                press(card, "Edit", "soft", 54, code(3));
                press(card, "×", "soft", 34, code(4));
                gtk_box_pack_start(body, card, 0, 0, 0);
                STATE.with_borrow_mut(|s| {
                    s.rows.push((card, format!("{} {}", e.site, e.user).to_lowercase()));
                    s.ids.push(e.id);
                });
            }
        }
        about(body);
    } else {
        words(body, "caption", "Your passwords are locked");
        note(body);
        input(body, "Master password", true, "");
        press(row(body), "Unlock", "main", 200, 3);
        about(body);
    }
    gtk_widget_show_all(body);
    let first = STATE.with_borrow(|s| s.inputs.first().copied());
    if let Some(first) = first {
        gtk_widget_grab_focus(first);
    }
}
unsafe extern "C" fn filtered(entry: P, _: P) {
    let query = string(gtk_entry_get_text(entry)).to_lowercase();
    STATE.with_borrow(|s| {
        for (card, about) in &s.rows {
            gtk_widget_set_visible(*card, about.contains(&query) as i32);
        }
    });
}
// Enter does what the highlighted button does.
unsafe extern "C" fn entered(_: P, _: P) {
    let (form, restore, at) = STATE.with_borrow(|s| (s.form, s.restore.is_some(), s.section));
    if at != VAULT {
        return;
    }
    let code = if restore {
        3
    } else if !path().exists() {
        2
    } else if unlocked().is_none() {
        3
    } else if form != Form::None {
        9
    } else {
        return;
    };
    act(NIL, code as P);
}
fn values() -> Vec<Zeroizing<String>> {
    let inputs = STATE.with_borrow(|s| s.inputs.clone());
    inputs.into_iter().map(|e| unsafe { typed(e) }).collect()
}
unsafe fn show_form(form: Form) {
    STATE.with_borrow_mut(|s| (s.form, s.shown) = (form, None));
    draw();
}
unsafe extern "C" fn act(_: P, code: P) {
    let code = code as usize;
    let form = STATE.with_borrow(|s| s.form);
    match code {
        1 => close(),
        // Create
        2 => {
            let v = values();
            if v.len() < 2 {
                return;
            }
            if v[0].chars().count() < MINIMUM {
                say("Use at least 10 characters. A few random words work well.");
            } else if v[0] != v[1] {
                say("The two entries are not the same.");
            } else {
                match Vault::create(&path(), &v[0]) {
                    Ok(vault) => {
                        keep(vault);
                        draw();
                        logins::opened();
                    }
                    Err(f) => say(explain(f)),
                }
            }
        }
        // Unlock, or restore the chosen backup
        3 => {
            let v = values();
            let Some(master) = v.first() else { return };
            let restore = STATE.with_borrow(|s| s.restore.clone());
            let result = match &restore {
                Some(file) => Vault::restore(file, &path(), master),
                None => Vault::open(&path(), master),
            };
            match result {
                Ok(vault) => {
                    keep(vault);
                    STATE.with_borrow_mut(|s| s.restore = None);
                    draw();
                    logins::opened();
                }
                Err(f) => say(explain(f)),
            }
        }
        4 => {
            if let Some(file) = choose_file(false, c"Choose a Vault backup") {
                STATE.with_borrow_mut(|s| s.restore = Some(file));
                draw();
            }
        }
        5 => show_form(if form == Form::Add { Form::None } else { Form::Add }),
        6 => show_form(if form == Form::Backup { Form::None } else { Form::Backup }),
        7 => show_form(if form == Form::Master { Form::None } else { Form::Master }),
        8 => lock(),
        15 => import_file(),
        16 => flip_here("recommend", true),
        17 => flip_here("passwords", true),
        18 => flip_here("vault_stay", false),
        9 => save(form),
        11 => {
            STATE.with_borrow_mut(|s| s.restore = None);
            show_form(Form::None);
        }
        n if n >= 100 => saved(n),
        _ => {}
    }
}
unsafe fn save(form: Form) {
    let v = values();
    let Some(vault) = unlocked() else { return draw() };
    let result = match form {
        Form::Add | Form::Edit(_) if v.len() == 3 => {
            let text = v[0].trim();
            let address = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
            let Some(site) = crate::rules::origin(&address).filter(|_| !text.is_empty()) else {
                return say("Enter the address of the site, such as example.com. It must use https.");
            };
            if v[2].is_empty() {
                return say("Enter a password.");
            }
            match form {
                Form::Edit(id) => vault.change(|l| {
                    if let Some(e) = l.iter_mut().find(|e| e.id == id) {
                        (e.site, e.user, e.pass, e.changed) = (site, v[1].to_string(), v[2].to_string(), now());
                    }
                }),
                _ => vault.change(|l| {
                    logins::put(l, &site, &v[1], &v[2], now());
                }),
            }
        }
        Form::Master if v.len() == 3 => {
            if v[1].chars().count() < MINIMUM {
                return say("Use at least 10 characters for the new one.");
            }
            if v[1] != v[2] {
                return say("The two new entries are not the same.");
            }
            match vault.new_master(&v[0], &v[1]) {
                Ok(new) => {
                    keep(new);
                    show_form(Form::None);
                    return say("The master password is changed.");
                }
                Err(f) => Err(f),
            }
        }
        Form::Backup if v.len() == 1 => {
            let Some(file) = choose_file(true, c"Save a backup of the Vault") else { return };
            match vault.backup(&v[0], &file) {
                Ok(()) => {
                    show_form(Form::None);
                    return say("Backup saved. It opens with your master password.");
                }
                Err(f) => Err(f),
            }
        }
        _ => return,
    };
    match result {
        Ok(()) => {
            logins::index();
            show_form(Form::None);
        }
        Err(f) => say(explain(f)),
    }
}
pub unsafe fn lock() {
    OPEN.set(None);
    if STATE.with_borrow(|s| !s.page.is_null() && s.section == VAULT) {
        show_form(Form::None);
    }
}
unsafe fn flip_here(key: &str, start: bool) {
    pages::write_flag(key, start);
    draw();
}
// Turns a switch off that is on without a choice.
pub unsafe fn turn_off(key: &str) {
    pages::write_flag(key, true);
}
unsafe fn import_file() {
    let Some(file) = choose_file(false, c"Passwords from another browser, a CSV file") else { return };
    let bytes = Zeroizing::new(std::fs::read(&file).unwrap_or_default());
    let text = Zeroizing::new(String::from_utf8_lossy(&bytes).into_owned());
    let found = crate::exports::table(&text, crate::rules::origin);
    let Some(vault) = unlocked() else { return draw() };
    let mut added = 0;
    let result = if found.is_empty() { Ok(()) } else { vault.change(|l| added = found.iter().filter(|e| logins::put(l, &e.site, &e.user, &e.pass, now())).count()) };
    logins::index();
    draw();
    say(&match result {
        Err(f) => explain(f).into(),
        _ if found.is_empty() => "No passwords were found in that file.".into(),
        _ => format!("{added} passwords added. Delete the file now, because anyone can read it."),
    });
}
// The buttons on one saved login.
unsafe fn saved(code: usize) {
    let (i, what) = ((code - 100) / 10, (code - 100) % 10);
    let id = STATE.with_borrow(|s| s.ids.get(i).copied());
    let Some(vault) = unlocked() else { return draw() };
    let list = vault.list().unwrap_or_default();
    let Some(e) = list.iter().find(|e| Some(e.id) == id) else { return draw() };
    match what {
        0 => {
            let here = STATE.with_borrow(|s| s.here.clone());
            if let Some((view, site)) = here.filter(|h| logins::same(&h.1, &e.site)) {
                close();
                fill(view, &site, &e.user, &e.pass);
            }
        }
        1 => {
            STATE.with_borrow_mut(|s| s.shown = if s.shown == Some(e.id) { None } else { Some(e.id) });
            draw();
        }
        2 => {
            copy(&e.pass);
            say("Copied. It leaves the clipboard after 30 seconds.");
        }
        3 => show_form(Form::Edit(e.id)),
        _ => {
            let who = if e.user.is_empty() { "this account" } else { &e.user };
            if ask::ask(&format!("Delete the password of {who} for {}?\n\nThis cannot be undone.", e.site), "Delete", "Cancel", Kind::Danger) {
                let id = e.id;
                match vault.change(|l| l.retain(|e| e.id != id)) {
                    Ok(()) => {
                        logins::index();
                        draw();
                    }
                    Err(f) => say(explain(f)),
                }
            }
        }
    }
}
// Takes the list off the screen when the Vault locks itself.
pub unsafe extern "C" fn watch_idle(_: P) -> i32 {
    let listed = STATE.with_borrow(|s| !s.page.is_null() && s.listed);
    let expired = !pref("vault_stay", false) && OPEN.with_borrow(|o| o.as_ref().is_none_or(|(_, used)| used.elapsed().as_secs() > IDLE));
    if listed && expired {
        OPEN.set(None);
        show_form(Form::None);
    }
    1
}
// Draws a page again when it is the one on screen.
pub unsafe fn redraw(name: &str) {
    if showing(name) {
        draw();
    }
}
pub unsafe fn manage_site() {
    pages::manage();
}
