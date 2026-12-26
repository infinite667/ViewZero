// Profiles. Each has its own data and cache folders, so history, bookmarks, the Vault,
// sign-ins and settings are separate. The first profile keeps the folders used so far.
use super::*;
use std::{cell::Cell, fs::File, path::PathBuf, sync::OnceLock};

const ID: &str = "VIEWZERO_PROFILE";
// The data and cache folders before a profile changes them.
static ROOTS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
thread_local! {
    static LOCK: Cell<Option<&'static File>> = const { Cell::new(None) };
}
pub fn id() -> u32 {
    std::env::var(ID).ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}
fn root(name: &str, fallback: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback)
    })
}
fn folder(base: &std::path::Path, id: u32) -> PathBuf {
    base.join("viewzero/profiles").join(id.to_string())
}
// Must run before anything asks GLib for a folder. GLib remembers the first answer.
pub unsafe fn begin() {
    let (data, cache) = roots();
    let id = id();
    if id != 0 {
        let old = [std::env::var_os("XDG_DATA_HOME"), std::env::var_os("XDG_CACHE_HOME")];
        std::env::set_var("XDG_DATA_HOME", folder(data, id));
        std::env::set_var("XDG_CACHE_HOME", folder(cache, id));
        g_get_user_data_dir();
        g_get_user_cache_dir();
        // Programs started from here get the usual folders.
        for (name, value) in ["XDG_DATA_HOME", "XDG_CACHE_HOME"].into_iter().zip(old) {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }
    }
    // Held while this window is open, so the profile cannot be removed under it.
    let own = folder(data, id);
    if std::fs::create_dir_all(&own).is_ok() {
        if let Ok(file) = File::create(own.join("open.lock")) {
            let file: &'static File = Box::leak(Box::new(file));
            let _ = file.lock_shared();
            LOCK.set(Some(file));
        }
    }
}
// The folders that all profiles share.
pub fn roots() -> &'static (PathBuf, PathBuf) {
    ROOTS.get_or_init(|| (root("XDG_DATA_HOME", ".local/share"), root("XDG_CACHE_HOME", ".cache")))
}
fn list_file() -> PathBuf {
    roots().0.join("viewzero/profiles.txt")
}
pub const MOST: usize = 24;
const LONGEST: usize = 30;
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    // 0 is the first one. It can get another name, but it always stays.
    pub id: u32,
    pub name: String,
    // One of the accent colours.
    pub color: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct All {
    pub list: Vec<Profile>,
    // Show the start window when there are several.
    pub ask: bool,
    pub last: u32,
}
fn tidy(name: &str) -> String {
    let plain = |c: &char| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    name.chars().filter(plain).take(LONGEST).collect::<String>().trim().into()
}
// `folders` are the numbers of the profiles that have data, so that none can get lost.
fn read(text: &str, folders: &[u32]) -> All {
    let mut all = All { list: vec![], ask: true, last: 0 };
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(first), Some(value)) = (parts.next(), parts.next()) else { continue };
        match (first, first.parse()) {
            ("ask", _) => all.ask = value != "off",
            ("last", _) => all.last = value.parse().unwrap_or(0),
            (_, Ok(id)) if !all.list.iter().any(|p| p.id == id) => {
                let name = Some(tidy(value)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Profile {id}"));
                let color = parts.next().and_then(|c| c.parse().ok()).unwrap_or(id as usize % 12).min(11);
                all.list.push(Profile { id, name, color });
            }
            _ => {}
        }
    }
    if !all.list.iter().any(|p| p.id == 0) {
        all.list.insert(0, Profile { id: 0, name: "Default".into(), color: 0 });
    }
    for id in folders {
        if !all.list.iter().any(|p| p.id == *id) {
            all.list.push(Profile { id: *id, name: format!("Profile {id}"), color: *id as usize % 12 });
        }
    }
    if !all.list.iter().any(|p| p.id == all.last) {
        all.last = 0;
    }
    all
}
fn written(all: &All) -> String {
    let list: String = all.list.iter().map(|p| format!("{}\t{}\t{}\n", p.id, p.name, p.color)).collect();
    format!("{list}ask\t{}\nlast\t{}\n", if all.ask { "on" } else { "off" }, all.last)
}
pub fn all() -> All {
    let mut folders: Vec<u32> = std::fs::read_dir(roots().0.join("viewzero/profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter(|id| *id != 0)
        .collect();
    folders.sort();
    read(&std::fs::read_to_string(list_file()).unwrap_or_default(), &folders)
}
fn change<T>(work: impl FnOnce(&mut All) -> T) -> Option<T> {
    let file = list_file();
    std::fs::create_dir_all(file.parent()?).ok()?;
    // One window at a time.
    let turn = File::create(file.with_extension("lock")).ok()?;
    turn.lock().ok()?;
    let mut all = all();
    let out = work(&mut all);
    let new = file.with_extension("new");
    std::fs::write(&new, written(&all)).and_then(|_| std::fs::rename(&new, &file)).ok()?;
    Some(out)
}
pub fn current() -> Option<Profile> {
    all().list.into_iter().find(|p| p.id == id())
}
// A name that is free, for the empty field.
pub fn suggested(all: &All) -> String {
    (1..).map(|n| format!("Profile {n}")).find(|n| all.list.iter().all(|p| p.name != *n)).unwrap()
}
// A colour that no other profile has, while there is one.
pub fn free_color(all: &All) -> usize {
    (0..12).find(|c| all.list.iter().all(|p| p.color != *c)).unwrap_or(all.list.len() % 12)
}
pub fn create(name: &str, color: usize) -> Option<u32> {
    let id = change(|all| {
        if all.list.len() >= MOST {
            return None;
        }
        let id = all.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        std::fs::create_dir_all(folder(&roots().0, id)).ok()?;
        let name = Some(tidy(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| suggested(all));
        all.list.push(Profile { id, name, color });
        Some(id)
    })
    .flatten();
    unsafe { refresh() };
    id
}
pub fn edit(id: u32, name: &str, color: usize) -> bool {
    let done = change(|all| {
        if let Some(p) = all.list.iter_mut().find(|p| p.id == id) {
            let name = tidy(name);
            if !name.is_empty() {
                p.name = name;
            }
            p.color = color;
        }
    });
    unsafe { refresh() };
    done.is_some()
}
pub fn ask_at_start(on: bool) {
    change(|all| all.ask = on);
}
pub fn open(id: u32) -> bool {
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--new").env(ID, id.to_string()).spawn()).is_ok()
}
fn opened(id: u32) -> bool {
    let lock = File::open(folder(&roots().0, id).join("open.lock"));
    lock.is_ok_and(|f| f.try_lock().is_err())
}
pub unsafe fn remove(id: u32) {
    let Some(p) = all().list.into_iter().find(|p| p.id == id && id != 0) else { return };
    if opened(id) {
        return extra::alert(&format!("Close the windows of {} first.\n\nA profile that is open cannot be deleted.", p.name));
    }
    let text = format!("Delete the profile {}?\n\nIts history, bookmarks, Vault, extensions and sign-ins are deleted from this PC. This cannot be undone.", p.name);
    if !ask::ask(&text, "Delete", "Cancel", ask::Kind::Danger) {
        return;
    }
    if opened(id) {
        return extra::alert("The profile was opened in the meantime, so it was not deleted.");
    }
    let (data, cache) = roots();
    let _ = std::fs::remove_dir_all(folder(cache, id));
    let gone = std::fs::remove_dir_all(folder(data, id));
    let listed = change(|all| all.list.retain(|p| p.id != id));
    if listed.is_none() || gone.is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        extra::alert("The profile could not be removed completely.");
    }
    refresh();
}

// ---- The label beside the buttons
thread_local! {
    static CHIP: Cell<P> = const { Cell::new(NIL) };
}
fn chip() -> Option<(String, usize)> {
    if private() {
        return Some(("Private".into(), 0));
    }
    // With only one profile there is nothing to tell apart.
    let all = all();
    let one = all.list.iter().find(|p| p.id == id()).filter(|_| all.list.len() > 1);
    one.map(|p| (p.name.clone(), p.color))
}
pub unsafe fn refresh() {
    let label = CHIP.get();
    if label.is_null() {
        return;
    }
    if let Some((name, color)) = chip() {
        gtk_label_set_text(label, c(&name).as_ptr());
        gtk_widget_set_name(label, c(&format!("person{color}")).as_ptr());
        gtk_widget_set_visible(label, 1);
    } else {
        gtk_widget_set_visible(label, 0);
    }
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_header_bar_pack_end(b: P, c: P);
    fn gtk_widget_set_no_show_all(w: P, on: i32);
    fn gtk_label_set_ellipsize(l: P, how: i32);
    fn gtk_widget_set_visible(w: P, on: i32);
    fn gtk_window_set_position(w: P, position: i32);
    fn gtk_window_set_resizable(w: P, on: i32);
    fn gtk_scrolled_window_new(h: P, v: P) -> P;
    fn gtk_label_set_max_width_chars(l: P, n: i32);
}
pub unsafe fn label(bar: P) {
    let l = gtk_label_new(c("").as_ptr());
    gtk_label_set_ellipsize(l, 3);
    gtk_label_set_max_width_chars(l, 16);
    gtk_widget_set_valign(l, 3);
    gtk_widget_set_no_show_all(l, 1);
    CHIP.set(l);
    gtk_header_bar_pack_end(bar, l);
    let css: String = panels::THEMES.iter().enumerate().map(|(i, t)| format!("#titlebar label#person{i} {{ background-color:rgb({},{},{}); color:#ffffff; border-radius:9px; padding:3px 11px; font-weight:600; }} ", t.2 >> 16, t.2 >> 8 & 255, t.2 & 255)).collect();
    style(&css);
    refresh();
}
unsafe fn style(css: &str) {
    let style = gtk_css_provider_new();
    gtk_css_provider_load_from_data(style, c(css).as_ptr(), -1, NIL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), style, 603);
    g_object_unref(style);
}
// A round picture with the first letter of the name.
pub unsafe fn face(p: &Profile, size: u32) -> P {
    let (_, light, deep) = panels::THEMES[p.color];
    let part = |n: u32| format!("rgb({},{},{})", n >> 16, n >> 8 & 255, n & 255);
    let letter = p.name.chars().next().map_or(String::new(), |c| c.to_uppercase().collect());
    let letter = letter.replace('&', "&amp;").replace('<', "&lt;");
    let half = size / 2;
    art::image(size, size, &format!(
        r##"<defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><circle cx="{half}" cy="{half}" r="{half}" fill="url(#g)"/><text x="{half}" y="{}" text-anchor="middle" font-family="Noto Sans, sans-serif" font-weight="bold" font-size="{half}" fill="#ffffff">{letter}</text>"##,
        part(light), part(deep), half as f32 * 1.36
    ))
}

// ---- The window at the start that asks which profile to open
thread_local! {
    // The number of the profile, a guest window, or nothing.
    static CHOSEN: Cell<Option<i64>> = const { Cell::new(None) };
    static START: Cell<P> = const { Cell::new(NIL) };
}
const GUEST: usize = usize::MAX >> 1;
const NEW: usize = GUEST - 1;
const PICKER: &str = r#"#start { background-color:#14121b; border:1px solid #484057; }
#start box, #start scrolledwindow, #start viewport { background-color:transparent; border:none; }
#start #big { font-size:23px; font-weight:700; color:#f7f5ff; } #start #small { color:#bab5c9; font-size:13px; }
#start #face { background-image:none; background-color:#24212f; border:2px solid #24212f; border-radius:14px; padding:14px 8px; box-shadow:none; }
#start #face:hover { background-color:#302a3f; } #start #face:focus { border-color:#af86ff; }
#start #name { font-size:14px; font-weight:600; color:#f7f5ff; }
#start #soft { background-image:none; background-color:#353043; border:2px solid transparent; border-radius:10px; font-weight:600; color:#f7f5ff; box-shadow:none; padding:6px 16px; } #start #soft:focus { border-color:#af86ff; } #start #soft:hover { background-color:#514561; }
* { font-family:"Open Sans","Noto Sans",sans-serif; }"#;
unsafe extern "C" fn picked(_: P, n: P) {
    CHOSEN.set(Some(n as i64));
    gtk_widget_destroy(START.get());
}
unsafe extern "C" fn shut(_: P, _: P) {
    gtk_main_quit();
}
unsafe extern "C" fn pressed(win: P, event: P, _: P) -> i32 {
    let mut key = 0;
    gdk_event_get_keyval(event, &mut key);
    if key == 0xff1b {
        gtk_widget_destroy(win);
        return 1;
    }
    0
}
unsafe fn pick(all: &All) -> Option<i64> {
    gtk_init(NIL, NIL);
    style(PICKER);
    let win = gtk_window_new(0);
    START.set(win);
    gtk_widget_set_name(win, c"start".as_ptr());
    gtk_window_set_title(win, c"ViewZero - choose a profile".as_ptr());
    gtk_window_set_decorated(win, 0);
    gtk_window_set_position(win, 1);
    gtk_window_set_resizable(win, 0);
    on(win, "destroy", shut as P, 0);
    on(win, "key-press-event", pressed as P, 0);
    let body = gtk_box_new(1, 6);
    gtk_container_set_border_width(body, 26);
    gtk_widget_set_size_request(body, 720, 440);
    for (text, name) in [("Who is browsing?", "big"), ("Each profile has its own history, bookmarks, Vault and sign-ins.", "small")] {
        let l = gtk_label_new(c(text).as_ptr());
        gtk_widget_set_name(l, c(name).as_ptr());
        gtk_box_pack_start(body, l, 0, 0, 0);
    }
    // Rows of four. The arrow keys go from one card to the next.
    let grid = gtk_box_new(1, 12);
    let mut row = NIL;
    gtk_widget_set_halign(grid, 3);
    gtk_widget_set_valign(grid, 3);
    let mut last = NIL;
    for (i, p) in all.list.iter().enumerate() {
        if i % 4 == 0 {
            row = gtk_box_new(0, 12);
            gtk_widget_set_halign(row, 3);
            gtk_box_pack_start(grid, row, 0, 0, 0);
        }
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"face".as_ptr());
        gtk_widget_set_size_request(b, 148, 138);
        let inside = gtk_box_new(1, 12);
        gtk_widget_set_valign(inside, 3);
        gtk_box_pack_start(inside, face(p, 64), 0, 0, 0);
        let l = gtk_label_new(c(&p.name).as_ptr());
        gtk_widget_set_name(l, c"name".as_ptr());
        gtk_label_set_ellipsize(l, 3);
        gtk_label_set_max_width_chars(l, 14);
        gtk_box_pack_start(inside, l, 0, 0, 0);
        gtk_container_add(b, inside);
        on(b, "clicked", picked as P, p.id as usize);
        gtk_box_pack_start(row, b, 0, 0, 0);
        if p.id == all.last {
            last = b;
        }
    }
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_container_add(scroll, grid);
    gtk_box_pack_start(body, scroll, 1, 1, 12);
    let foot = gtk_box_new(0, 12);
    gtk_widget_set_halign(foot, 3);
    for (text, n) in [("Guest mode", GUEST), ("New profile", NEW)] {
        let b = gtk_button_new_with_label(c(text).as_ptr());
        gtk_widget_set_name(b, c"soft".as_ptr());
        on(b, "clicked", picked as P, n);
        gtk_box_pack_start(foot, b, 0, 0, 0);
    }
    gtk_box_pack_start(body, foot, 0, 0, 0);
    gtk_container_add(win, body);
    gtk_widget_show_all(win);
    // The one of last time is ready for Enter.
    if !last.is_null() {
        gtk_widget_grab_focus(last);
    }
    gtk_main();
    CHOSEN.get()
}
// Decides which profile this start is for. The question starts the program again with the
// answer, because GTK looks at the folders once and keeps them.
pub unsafe fn choose() {
    use std::os::unix::process::CommandExt;
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    if std::env::var_os(ID).is_none() {
        let all = all();
        let mut me = all.last;
        let quiet = all.list.len() < 2 || has("--new") || has("--private") || !all.ask || requested().is_some();
        if !quiet {
            let Some(n) = pick(&all) else { std::process::exit(0) };
            let mut again = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "viewzero".into()));
            again.args(&arguments);
            match n as usize {
                GUEST => again.arg("--private").env(ID, all.last.to_string()),
                NEW => again.env(ID, create("", free_color(&all)).unwrap_or(all.last).to_string()).env("VIEWZERO_NAME", "1"),
                id => again.env(ID, id.to_string()),
            };
            let _ = again.exec();
            me = if n < GUEST as i64 - 1 { n as u32 } else { all.last };
        }
        // New windows of this one belong to the same profile.
        std::env::set_var(ID, me.to_string());
    }
    let me = id();
    if !private() && all().last != me {
        change(|all| all.last = me);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_loses_a_profile() {
        let one = read("", &[]);
        assert_eq!((one.list.len(), one.list[0].name.as_str(), one.ask, one.last), (1, "Default", true, 0));
        let all = read("3\tWork\t99\n3\tx\nbad\tname\n4\t \nask\toff\nlast\t3\n", &[3, 7]);
        let names: Vec<_> = all.list.iter().map(|p| (p.id, p.name.as_str(), p.color)).collect();
        assert_eq!(names, [(0, "Default", 0), (3, "Work", 11), (4, "Profile 4", 4), (7, "Profile 7", 7)]);
        assert_eq!((all.ask, all.last), (false, 3));
        assert_eq!(read(&written(&all), &[]), all);
        assert_eq!((suggested(&all).as_str(), free_color(&all)), ("Profile 1", 1));
        // The list of older versions has no colours.
        assert_eq!(read("0\tHome\n1\tSchool\n", &[]).list[1].color, 1);
    }
}
