// The choices for the home screen and the look of the window.
use super::*;
use std::{
    cell::RefCell,
    path::PathBuf,
};

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_file_chooser_native_new(title: Str, parent: P, action: i32, accept: Str, cancel: Str) -> P;
    fn gtk_native_dialog_run(d: P) -> i32;
    fn gtk_file_chooser_get_filename(d: P) -> *mut c_char;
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
}
pub fn choices() -> (bool, bool) {
    HOME_SET.with_borrow(|h| (h.clock, h.shortcuts))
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
