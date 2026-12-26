// The shield and Customize menus. Home screen choices are saved; blocking starts on every time.
use super::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_popup(p: P);
    fn gtk_popover_popdown(p: P);
    fn gtk_file_chooser_native_new(title: Str, parent: P, action: i32, accept: Str, cancel: Str) -> P;
    fn gtk_native_dialog_run(d: P) -> i32;
    fn gtk_file_chooser_get_filename(d: P) -> *mut c_char;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_content_manager_remove_all_filters(m: P);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
    fn g_filename_to_uri(path: Str, host: Str, error: P) -> *mut c_char;
}

#[derive(Clone)]
struct Home {
    clock: bool,
    shortcuts: bool,
    picture: String,
    theme: usize,
    wallpaper: bool,
    vertical: bool,
}
thread_local! {
    static HOME_SET: RefCell<Home> = RefCell::new(load());
    pub static VIEWS: RefCell<Vec<P>> = const { RefCell::new(vec![]) };
    pub static TILES: Cell<P> = const { Cell::new(NIL) };
    static STYLE: Cell<P> = const { Cell::new(NIL) };
    static BLOCKING: Cell<bool> = const { Cell::new(true) };
}
pub fn choices() -> (bool, bool) {
    HOME_SET.with_borrow(|h| (h.clock, h.shortcuts))
}
pub fn blocking() -> bool {
    BLOCKING.get()
}
fn file() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/home.txt")
}
fn read(text: &str) -> Home {
    let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
    Home {
        clock: value("clock=") != Some("off"),
        shortcuts: value("shortcuts=") != Some("off"),
        picture: value("picture=").unwrap_or_default().into(),
        theme: value("theme=").and_then(|v| v.parse().ok()).filter(|&t| t < THEMES.len()).unwrap_or(0),
        wallpaper: value("wallpaper=") != Some("off"),
        vertical: value("vertical=") == Some("on"),
    }
}
fn load() -> Home {
    read(&std::fs::read_to_string(file()).unwrap_or_default())
}
fn write(h: &Home) -> String {
    let word = |on| if on { "on" } else { "off" };
    format!("clock={}\nshortcuts={}\npicture={}\ntheme={}\nwallpaper={}\nvertical={}\n", word(h.clock), word(h.shortcuts), h.picture, h.theme, word(h.wallpaper), word(h.vertical))
}
fn change(f: impl FnOnce(&mut Home)) {
    HOME_SET.with_borrow_mut(|h| {
        f(h);
        let path = file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, write(h));
    });
    unsafe { apply() }
}
// The same accent colours as on Windows: name, light, deep.
pub const THEMES: [(&str, u32, u32); 12] = [
    ("Darkus", 0xaf86ff, 0x8052ef),
    ("Ocean", 0x61caff, 0x2464d9),
    ("Orchid", 0xe783fd, 0xa834be),
    ("Mint", 0x70e4bc, 0x008671),
    ("Sunset", 0xff886d, 0xe14b2a),
    ("Rose", 0xff8bba, 0xd63c70),
    ("Amber", 0xffc562, 0xb77619),
    ("Ice", 0x98dafa, 0x287fb4),
    ("Matcha", 0xbcdc85, 0x598335),
    ("Coffee", 0xe9b18c, 0x9a5932),
    ("Aurora", 0x5eeada, 0x5842ec),
    ("Graphite", 0xd1d3de, 0x616676),
];
thread_local! {
    static BASE: std::cell::RefCell<(P, String)> = const { std::cell::RefCell::new((NIL, String::new())) };
}
pub fn keep_style(provider: P, css: &str) {
    BASE.set((provider, css.into()));
}
pub fn theme() -> usize {
    HOME_SET.with_borrow(|h| h.theme)
}
// Swaps the purple of the original style for the chosen colour.
pub fn themed(css: &str) -> String {
    let (_, light, deep) = THEMES[theme()];
    let mut out = css.to_owned();
    if theme() != 0 {
        for old in ["#af86ff", "#ac86ff"] {
            out = out.replace(old, &format!("#{light:06x}"));
        }
        for old in ["#8052f0", "#8153ef", "#8556f0"] {
            out = out.replace(old, &format!("#{deep:06x}"));
        }
    }
    out
}
pub fn set_theme(i: usize) {
    change(|h| h.theme = i.min(THEMES.len() - 1));
}
pub fn wallpaper() -> bool {
    HOME_SET.with_borrow(|h| h.wallpaper)
}
pub fn flip_wallpaper() {
    change(|h| h.wallpaper = !h.wallpaper);
}
pub fn vertical() -> bool {
    HOME_SET.with_borrow(|h| h.vertical)
}
pub fn flip_vertical() {
    change(|h| h.vertical = !h.vertical);
}
pub unsafe fn apply() {
    let h = HOME_SET.with_borrow(Clone::clone);
    for label in CLOCK.get() {
        gtk_widget_set_visible(label, h.clock as i32);
    }
    gtk_widget_set_visible(TILES.get(), h.shortcuts as i32);
    if STYLE.get().is_null() {
        let style = gtk_css_provider_new();
        gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), style, 601);
        STYLE.set(style);
    }
    // The colours are part of the main style, so it is loaded again.
    BASE.with_borrow(|(provider, base)| {
        if !provider.is_null() {
            gtk_css_provider_load_from_data(*provider, c(&themed(base)).as_ptr(), -1, NIL);
        }
    });
    let mut css = String::new();
    if !h.wallpaper {
        css = "#home { background-image:none; }".into();
    } else if std::path::Path::new(&h.picture).is_file() {
        let uri = g_filename_to_uri(c(&h.picture).as_ptr(), std::ptr::null(), NIL);
        if !uri.is_null() {
            css = format!("#home {{ background-image:url(\"{}\"); }}", string(uri));
            g_free(uri.cast());
        }
    }
    gtk_css_provider_load_from_data(STYLE.get(), c(&css).as_ptr(), -1, NIL);
}
#[path = "linux_hide.rs"]
pub mod hide;
pub unsafe fn set_blocking(on: bool) {
    BLOCKING.set(on);
    VIEWS.with_borrow(|views| {
        for &view in views {
            let manager = webkit_web_view_get_user_content_manager(view);
            webkit_user_content_manager_remove_all_filters(manager);
            // Tabs can share a manager, so the script is removed before it is added.
            webkit_user_content_manager_remove_script(manager, adverts());
            if on {
                webkit_user_content_manager_add_script(manager, adverts());
            }
            if on {
                webkit_user_content_manager_add_filter(manager, FILTER.get());
            }
            hide::apply(manager);
            webkit_web_view_reload(view);
        }
    });
}
thread_local! {
    static SHIELD: Cell<P> = const { Cell::new(NIL) };
    pub static COUNT: Cell<P> = const { Cell::new(NIL) };
    // What was blocked on the page of each view, by the view's content manager.
    static BLOCKED: RefCell<HashMap<usize, BTreeMap<String, u32>>> = RefCell::default();
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_content_manager_register_script_message_handler_in_world(m: P, name: Str, world: Str) -> i32;
    fn webkit_user_script_new(source: Str, frames: i32, time: i32, allow: P, block: P) -> P;
    fn webkit_user_script_new_for_world(source: Str, frames: i32, time: i32, world: Str, allow: P, block: P) -> P;
    fn webkit_user_content_manager_add_script(m: P, script: P);
    fn webkit_user_content_manager_remove_script(m: P, script: P);
    fn webkit_user_script_unref(script: P);
    fn webkit_javascript_result_get_js_value(r: P) -> P;
}
#[link(name = "javascriptcoregtk-4.1")]
extern "C" {
    fn jsc_value_is_string(v: P) -> i32;
    fn jsc_value_to_string(v: P) -> *mut c_char;
}
// Reports the address of each picture, script or frame that did not load.
const REPORT: &str = "window.addEventListener('error', (e) => { const t = e.target; const u = t && (t.src || t.href); if (typeof u === 'string') window.webkit.messageHandlers.vzshield.postMessage(u); }, true);";
fn listed(host: &str) -> bool {
    let under = |d: &str| host == d || host.strip_suffix(d).is_some_and(|rest| rest.ends_with('.'));
    crate::shield::domains().iter().any(|d| under(d))
        || include_str!("../assets/extra.txt")
            .lines()
            .filter_map(|l| l.strip_prefix("||")?.split_once('^'))
            .any(|(d, _)| under(d))
}
unsafe extern "C" fn reported(manager: P, result: P, _: P) {
    let value = webkit_javascript_result_get_js_value(result);
    if !blocking() || value.is_null() || jsc_value_is_string(value) == 0 {
        return;
    }
    let p = jsc_value_to_string(value);
    let host = crate::rules::hostname(&string(p));
    g_free(p.cast());
    // Only failures of addresses on the block lists count.
    if host.is_empty() || !listed(&host) {
        return;
    }
    BLOCKED.with_borrow_mut(|all| {
        if let Some(page) = all.get_mut(&(manager as usize)) {
            *page.entry(host).or_default() += 1;
        }
    });
    show_count();
}
// Counts a new tab that was stopped.
pub unsafe fn note(view: P, url: &str) {
    let host = crate::rules::hostname(url);
    if host.is_empty() {
        return;
    }
    let manager = webkit_web_view_get_user_content_manager(view) as usize;
    BLOCKED.with_borrow_mut(|all| {
        *all.entry(manager).or_default().entry(host).or_default() += 1;
    });
    show_count();
}
unsafe extern "C" fn clicked(manager: P, result: P, _: P) {
    let value = webkit_javascript_result_get_js_value(result);
    if value.is_null() || jsc_value_is_string(value) == 0 {
        return;
    }
    let p = jsc_value_to_string(value);
    super::extra::page_click(manager, &string(p));
    g_free(p.cast());
}
unsafe extern "C" fn loading(view: P, event: i32, _: P) {
    // A new page starts from zero.
    if event == 0 {
        let manager = webkit_web_view_get_user_content_manager(view) as usize;
        BLOCKED.with_borrow_mut(|all| all.entry(manager).or_default().clear());
        show_count();
    }
}
// The same page script as on Windows, which takes the adverts out of YouTube. It runs in every
// frame before the page's own code. Fingerprint protection stays off until Linux has its switch.
thread_local! {
    static SCRIPT: Cell<P> = const { Cell::new(NIL) };
    // New for each start, so the small changes to pictures differ between starts.
    static SECRET: String = {
        let mut bytes = [0u8; 16];
        let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes));
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    };
}
unsafe fn adverts() -> P {
    if SCRIPT.get().is_null() {
        let fingers = if vault::page::pref("fingers", false) { "true" } else { "false" };
        let code = include_str!("start.js").replace("SECRET", &SECRET.with(Clone::clone)).replace("FINGERS", fingers).replace("EXEMPT", "[]");
        SCRIPT.set(webkit_user_script_new(c(&code).as_ptr(), 0, 0, NIL, NIL));
    }
    SCRIPT.get()
}
// Builds the page script again after a switch changed.
pub unsafe fn renew_script() {
    let old = SCRIPT.replace(NIL);
    VIEWS.with_borrow(|views| {
        for &view in views {
            let manager = webkit_web_view_get_user_content_manager(view);
            if !old.is_null() {
                webkit_user_content_manager_remove_script(manager, old);
            }
            if blocking() {
                webkit_user_content_manager_remove_script(manager, adverts());
                webkit_user_content_manager_add_script(manager, adverts());
            }
            webkit_web_view_reload(view);
        }
    });
}
pub unsafe fn count_blocked(view: P) {
    let manager = webkit_web_view_get_user_content_manager(view);
    on(view, "load-changed", loading as P, 0);
    // A popup shares the manager of its opener, which is set up already.
    if BLOCKED.with_borrow(|all| all.contains_key(&(manager as usize))) {
        return;
    }
    BLOCKED.with_borrow_mut(|all| all.insert(manager as usize, BTreeMap::new()));
    on(manager, "script-message-received::vzshield", reported as P, 0);
    let world = c"ViewZeroShield";
    webkit_user_content_manager_register_script_message_handler_in_world(manager, c"vzshield".as_ptr(), world.as_ptr());
    let script = webkit_user_script_new_for_world(c(REPORT).as_ptr(), 0, 0, world.as_ptr(), NIL, NIL);
    webkit_user_content_manager_add_script(manager, script);
    webkit_user_script_unref(script);
    on(manager, "script-message-received::vzclick", clicked as P, 0);
    webkit_user_content_manager_register_script_message_handler_in_world(manager, c"vzclick".as_ptr(), world.as_ptr());
    let script = webkit_user_script_new_for_world(c(include_str!("linux_clicks.js")).as_ptr(), 0, 0, world.as_ptr(), NIL, NIL);
    webkit_user_content_manager_add_script(manager, script);
    webkit_user_script_unref(script);
    if blocking() {
        webkit_user_content_manager_add_script(manager, adverts());
    }
    hide::apply(manager);
}
// The blocked domains of the page in front, the most blocked first.
fn front_blocked() -> Vec<(String, u32)> {
    let Some(view) = super::extra::front_view() else { return vec![] };
    let manager = unsafe { webkit_web_view_get_user_content_manager(view) } as usize;
    let mut rows: Vec<_> = BLOCKED.with_borrow(|all| all.get(&manager).cloned().unwrap_or_default().into_iter().collect());
    rows.sort_by(|a: &(String, u32), b| b.1.cmp(&a.1));
    rows
}
pub unsafe fn show_count() {
    let total: u32 = front_blocked().iter().map(|r| r.1).sum();
    if !COUNT.get().is_null() {
        gtk_label_set_text(COUNT.get(), c(&total.to_string()).as_ptr());
    }
}
unsafe extern "C" fn done(_: P, popover: P) {
    gtk_popover_popdown(popover);
}
unsafe extern "C" fn toggle_blocking(_: P, popover: P) {
    gtk_popover_popdown(popover);
    set_blocking(!blocking());
}
unsafe extern "C" fn settings(_: P, popover: P) {
    gtk_popover_popdown(popover);
    super::vault::page::go("Shields");
}
unsafe fn text(parent: P, words: &str, name: &str) {
    let label = gtk_label_new(c(words).as_ptr());
    gtk_widget_set_name(label, c(name).as_ptr());
    gtk_label_set_xalign(label, 0.0);
    gtk_box_pack_start(parent, label, 0, 0, 0);
}
unsafe fn action(parent: P, words: &str, cb: P, popover: P) {
    let button = gtk_button_new_with_label(c(words).as_ptr());
    gtk_widget_set_name(button, c"item".as_ptr());
    on(button, "clicked", cb, popover as usize);
    gtk_box_pack_start(parent, button, 0, 0, 0);
}
// The same layout as the Shield panel on Windows.
pub unsafe extern "C" fn shield(button: P, _: P) {
    // The panel is built again each time, so it shows the present state.
    if !SHIELD.get().is_null() {
        gtk_widget_destroy(SHIELD.get());
    }
    let popover = gtk_popover_new(button);
    SHIELD.set(popover);
    gtk_widget_set_name(popover, c"panel".as_ptr());
    let body = gtk_box_new(1, 8);
    gtk_widget_set_size_request(body, 300, -1);
    let head = gtk_box_new(0, 8);
    text(head, "ViewZero Shield", "heading");
    let close = gtk_button_new_with_label(c"Done".as_ptr());
    on(close, "clicked", done as P, popover as usize);
    gtk_box_pack_end(head, close, 0, 0, 0);
    gtk_box_pack_start(body, head, 0, 0, 0);
    let card = gtk_box_new(1, 4);
    gtk_widget_set_name(card, c"card".as_ptr());
    let rows = front_blocked();
    let total: u32 = rows.iter().map(|r| r.1).sum();
    let title = if blocking() { "Protection ready" } else { "Protection off" };
    text(card, title, "strong");
    text(card, &format!("{total} blocked"), "big");
    text(card, "Network requests", "keys");
    gtk_box_pack_start(body, card, 0, 0, 0);
    text(body, "Blocked domains", "strong");
    if rows.is_empty() {
        text(body, "No blocked requests on this page.", "keys");
    }
    for (host, n) in rows.iter().take(6) {
        text(body, &format!("{host}   {n}"), "keys");
    }
    let switch = if blocking() {
        "Turn protection off (reloads pages)"
    } else {
        "Turn protection on (reloads pages)"
    };
    action(body, switch, toggle_blocking as P, popover);
    action(body, "Filter lists and settings", settings as P, popover);
    gtk_container_add(popover, body);
    gtk_widget_show_all(body);
    gtk_popover_popup(popover);
}
pub fn flip_clock() {
    change(|h| h.clock = !h.clock);
}
pub fn flip_shortcuts() {
    change(|h| h.shortcuts = !h.shortcuts);
}
pub unsafe fn original_picture() {
    change(|h| h.picture.clear());
}
pub unsafe fn pick_picture() {
    let dialog = gtk_file_chooser_native_new(c"Choose a background picture".as_ptr(), WIN.get(), 0, c"Use picture".as_ptr(), c"Cancel".as_ptr());
    if gtk_native_dialog_run(dialog) == -3 {
        let name = gtk_file_chooser_get_filename(dialog);
        let path = string(name);
        g_free(name.cast());
        if !path.contains('\n') {
            change(|h| h.picture = path);
        }
    }
    g_object_unref(dialog);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_choices_survive_saving() {
        let start = read("");
        assert!(start.clock && start.shortcuts && start.picture.is_empty());
        let saved = write(&Home { clock: false, shortcuts: true, picture: "/a b.jpg".into(), theme: 3, wallpaper: false, vertical: true });
        let back = read(&saved);
        assert!(!back.clock && back.shortcuts && back.picture == "/a b.jpg");
        assert!(back.theme == 3 && !back.wallpaper && back.vertical);
    }
}
