// The bookmarks bar below the address, as on Windows: site icons and names, the ones that do not
// fit behind the button at the right end, and the menu of each.
use super::*;
use crate::rules;
use std::cell::RefCell;
const ICONS: &str = "bookmark-icons.txt";
// More never fit into a row or its list.
const SOME: usize = 80;
const LISTED: usize = 20;
const WIDEST: i32 = 174;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_label_set_ellipsize(l: P, how: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
    fn gtk_widget_get_allocated_width(w: P) -> i32;
    fn gtk_widget_get_preferred_width(w: P, minimum: *mut i32, natural: *mut i32);
    fn gtk_scrolled_window_new(horizontal: P, vertical: P) -> P;
    fn gtk_scrolled_window_set_policy(s: P, horizontal: i32, vertical: i32);
    fn gtk_separator_menu_item_new() -> P;
    fn gtk_menu_popup_at_pointer(menu: P, event: P);
    fn gtk_event_box_new() -> P;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_event_get_button(e: P, button: *mut u32) -> i32;
}
type Write = unsafe extern "C" fn(P, *const u8, u32) -> i32;
type Read = unsafe extern "C" fn(P, *mut u8, u32) -> i32;
#[link(name = "cairo")]
extern "C" {
    fn cairo_surface_write_to_png_stream(s: P, f: Write, data: P) -> i32;
    fn cairo_image_surface_create_from_png_stream(f: Read, data: P) -> P;
    fn cairo_surface_status(s: P) -> i32;
}
#[derive(Clone, Copy)]
enum Do {
    Open,
    Tab,
    First,
    Remove,
    All,
    Hide,
}
thread_local! {
    static ROW: Cell<P> = const { Cell::new(NIL) };
    static BAR: Cell<P> = const { Cell::new(NIL) };
    static MENU: Cell<P> = const { Cell::new(NIL) };
    static LIST: RefCell<Vec<(String, String)>> = const { RefCell::new(vec![]) };
    static PICKS: RefCell<Vec<(Do, String)>> = const { RefCell::new(vec![]) };
    static FIT: Cell<usize> = const { Cell::new(0) };
    static WIDTH: Cell<i32> = const { Cell::new(0) };
    static DIRTY: Cell<bool> = const { Cell::new(true) };
    // Full screen hides the bar.
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
}
pub fn on_bar() -> bool {
    vault::page::pref("marks_bar", true)
}
pub fn dirty() {
    DIRTY.set(true);
}
// The bar stands below the toolbar and never makes the window wider.
pub unsafe fn attach(root: P) {
    let bar = gtk_event_box_new();
    gtk_widget_set_name(bar, c"marks".as_ptr());
    let room = gtk_scrolled_window_new(NIL, NIL);
    gtk_scrolled_window_set_policy(room, 3, 2);
    let row = gtk_box_new(0, 2);
    gtk_container_add(room, row);
    gtk_container_add(bar, room);
    gtk_widget_show_all(bar);
    gtk_widget_set_no_show_all(bar, 1);
    gtk_widget_set_visible(bar, 0);
    on(bar, "button-press-event", pressed as P, usize::MAX);
    gtk_box_pack_start(root, bar, 0, 0, 0);
    ROW.set(row);
    BAR.set(bar);
}
pub unsafe fn show(on: bool) {
    HIDDEN.set(!on);
    visible();
}
unsafe fn visible() {
    let some = !HIDDEN.get() && LIST.with_borrow(|l| !l.is_empty());
    gtk_widget_set_visible(BAR.get(), some as i32);
}
// Draws the bar again when the bookmarks or the width of the window changed.
pub unsafe fn draw() {
    let wide = gtk_widget_get_allocated_width(vault::page::LAYER.get());
    if WIDTH.replace(wide) != wide {
        DIRTY.set(true);
    }
    if !DIRTY.replace(false) {
        return;
    }
    let row = ROW.get();
    gtk_container_foreach(row, remove, NIL);
    let list: Vec<(String, String)> = if private() || !on_bar() {
        vec![]
    } else {
        let titles = files::read("bookmark-titles.txt");
        let title = |url: &str| titles.lines().filter_map(|l| l.split_once('\t')).find(|l| l.0 == url).map(|l| l.1.to_owned());
        extra::marks().into_iter().take(SOME).map(|url| {
            let name = title(&url).filter(|t| !t.is_empty()).unwrap_or_else(|| {
                if local(&url) { local::name(&url) } else { host(&url).trim_start_matches("www.").into() }
            });
            (url, name)
        }).collect()
    };
    let icons = if list.is_empty() { String::new() } else { files::read(ICONS) };
    // Without a size yet, only the first few are drawn until the window has one.
    let room = if wide > 300 { wide - sc(14 + 36) } else { sc(700) };
    let (mut used, mut fit) = (0, 0);
    for (i, (url, name)) in list.iter().enumerate() {
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"flat".as_ptr());
        let inside = gtk_box_new(0, 6);
        gtk_box_pack_start(inside, picture(&icons, &host(url)), 0, 0, 0);
        let label = gtk_label_new(c(name).as_ptr());
        // 3 cuts the end.
        gtk_label_set_ellipsize(label, 3);
        gtk_label_set_max_width_chars(label, 18);
        gtk_box_pack_start(inside, label, 0, 0, 0);
        gtk_container_add(b, inside);
        gtk_widget_set_tooltip_text(b, c(&format!("{name}\n{}", url.chars().take(90).collect::<String>())).as_ptr());
        gtk_widget_show_all(b);
        gtk_box_pack_start(row, b, 0, 0, 0);
        let (mut least, mut wants) = (0, 0);
        gtk_widget_get_preferred_width(b, &mut least, &mut wants);
        used += wants.min(sc(WIDEST + 60)) + sc(2);
        if used > room {
            gtk_widget_destroy(b);
            break;
        }
        on(b, "clicked", clicked as P, i);
        on(b, "button-press-event", pressed as P, i);
        fit = i + 1;
    }
    if fit < list.len() {
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"flat".as_ptr());
        gtk_button_set_image(b, art::image(18, 18, r##"<g fill="#f8f7ff"><circle cx="4" cy="9" r="1.3"/><circle cx="9" cy="9" r="1.3"/><circle cx="14" cy="9" r="1.3"/></g>"##));
        gtk_widget_set_tooltip_text(b, c"More bookmarks".as_ptr());
        on(b, "clicked", more as P, 0);
        gtk_widget_show_all(b);
        gtk_box_pack_end(row, b, 0, 0, 0);
    }
    FIT.set(fit);
    LIST.set(list);
    visible();
}
fn host(url: &str) -> String {
    rules::hostname(url)
}
// ---- Icons, kept as text in an encrypted file: the site, a tab and the picture.
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}
unsafe extern "C" fn write(out: P, data: *const u8, n: u32) -> i32 {
    (*out.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(data, n as usize));
    0
}
unsafe extern "C" fn read(from: P, out: *mut u8, n: u32) -> i32 {
    let from = &mut *from.cast::<&[u8]>();
    if from.len() < n as usize {
        // CAIRO_STATUS_READ_ERROR
        return 10;
    }
    std::ptr::copy_nonoverlapping(from.as_ptr(), out, n as usize);
    *from = &from[n as usize..];
    0
}
unsafe fn resized(icon: P, n: i32) -> P {
    let (w, h) = (cairo_image_surface_get_width(icon).max(1), cairo_image_surface_get_height(icon).max(1));
    let small = cairo_image_surface_create(0, n, n);
    let draw = cairo_create(small);
    cairo_scale(draw, f64::from(n) / f64::from(w), f64::from(n) / f64::from(h));
    cairo_set_source_surface(draw, icon, 0.0, 0.0);
    cairo_paint(draw);
    cairo_destroy(draw);
    small
}
unsafe fn picture(icons: &str, host: &str) -> P {
    let saved = icons.lines().filter_map(|l| l.split_once('\t')).find(|l| l.0 == host && !host.is_empty());
    if let Some((_, data)) = saved {
        let data = unhex(data);
        let mut left = &data[..];
        let icon = cairo_image_surface_create_from_png_stream(read, (&raw mut left).cast());
        let image = (cairo_surface_status(icon) == 0).then(|| {
            let small = resized(icon, sc(18));
            let image = gtk_image_new_from_surface(small);
            cairo_surface_destroy(small);
            image
        });
        cairo_surface_destroy(icon);
        if let Some(image) = image {
            return image;
        }
    }
    art::icon("globe")
}
// Keeps the icon of a page that is a bookmark.
pub unsafe fn keep(w: P) {
    let icon = webkit_web_view_get_favicon(w);
    let host = host(&string(webkit_web_view_get_uri(w)));
    let marks = extra::marks();
    if private() || icon.is_null() || host.is_empty() || !marks.iter().any(|m| self::host(m) == host) {
        return;
    }
    let small = resized(icon, 48);
    let mut data: Vec<u8> = vec![];
    let ok = cairo_surface_write_to_png_stream(small, write, (&raw mut data).cast()) == 0;
    cairo_surface_destroy(small);
    if !ok {
        return;
    }
    let new = format!("{host}\t{}", hex(&data));
    let mut other = false;
    files::change(ICONS, |old| {
        other = !old.lines().any(|l| l == new);
        if !other {
            return old.into();
        }
        // Sites without a bookmark lose theirs.
        let mut lines: Vec<&str> = old
            .lines()
            .filter(|l| l.split_once('\t').is_some_and(|l| l.0 != host && marks.iter().any(|m| self::host(m) == l.0)))
            .collect();
        lines.push(&new);
        lines.join("\n")
    });
    if other {
        extra::bookmarks_changed();
    }
}
pub unsafe extern "C" fn icon_changed(w: P, _: P, _: P) {
    keep(w);
}
pub fn forget_icons() {
    files::remove(ICONS);
}
// Deletes the icon when the last bookmark of a site goes.
fn tidy() {
    let marks = extra::marks();
    files::change(ICONS, |old| {
        old.lines().filter(|l| l.split_once('\t').is_some_and(|l| marks.iter().any(|m| host(m) == l.0))).collect::<Vec<_>>().join("\n")
    });
}

// ---- The mouse
unsafe fn run(what: Do, url: &str) {
    match what {
        Do::Open => {
            vault::page::close();
            dispatch(Event::Input(url.into()));
        }
        Do::Tab => {
            vault::page::close();
            dispatch(Event::Open(url.into()));
        }
        Do::First => {
            files::change("bookmarks.txt", |old| {
                let mut list = rules::marks(old);
                list.retain(|m| m != url);
                list.insert(0, url.into());
                list.join("\n")
            });
            extra::bookmarks_changed();
        }
        Do::Remove => {
            if extra::marks().iter().any(|m| m == url) && !extra::mark(url) {
                extra::alert("The bookmark could not be removed.");
            }
            tidy();
            extra::bookmarks_changed();
        }
        Do::All => vault::page::go("Bookmarks"),
        Do::Hide => {
            vault::page::flip_marks();
            extra::bookmarks_changed();
        }
    }
}
fn url(i: usize) -> Option<String> {
    LIST.with_borrow(|l| l.get(i).map(|m| m.0.clone()))
}
unsafe extern "C" fn clicked(_: P, i: P) {
    if let Some(url) = url(i as usize) {
        run(Do::Open, &url);
    }
}
// The middle button, or the left one with Ctrl, opens a tab. The right one opens the menu.
unsafe extern "C" fn pressed(_: P, e: P, i: P) -> i32 {
    let (mut n, mut keys) = (0, 0);
    gdk_event_get_button(e, &mut n);
    gdk_event_get_state(e, &mut keys);
    let url = url(i as usize);
    match (n, url) {
        (2, Some(url)) => run(Do::Tab, &url),
        (1, Some(url)) if keys & 4 != 0 => run(Do::Tab, &url),
        (3, url) => {
            let menu = fresh();
            if let Some(url) = url {
                for (label, what) in [("Open", Do::Open), ("Open in new tab", Do::Tab), ("", Do::Open), ("Move to the front", Do::First), ("Remove bookmark", Do::Remove), ("", Do::Open)] {
                    item(menu, label, what, &url);
                }
            }
            item(menu, "All bookmarks", Do::All, "");
            item(menu, "Hide bookmarks bar", Do::Hide, "");
            open(menu, e);
        }
        _ => return 0,
    }
    1
}
unsafe fn fresh() -> P {
    let old = MENU.replace(gtk_menu_new());
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    PICKS.with_borrow_mut(Vec::clear);
    MENU.get()
}
// An empty label is a line.
unsafe fn item(menu: P, label: &str, what: Do, url: &str) {
    let item = if label.is_empty() {
        gtk_separator_menu_item_new()
    } else {
        let item = gtk_menu_item_new_with_label(c(label).as_ptr());
        let n = PICKS.with_borrow_mut(|p| {
            p.push((what, url.into()));
            p.len() - 1
        });
        on(item, "activate", picked as P, n);
        item
    };
    gtk_menu_shell_append(menu, item);
}
unsafe fn open(menu: P, e: P) {
    gtk_widget_show_all(menu);
    gtk_menu_popup_at_pointer(menu, e);
}
unsafe extern "C" fn picked(_: P, n: P) {
    if let Some((what, url)) = PICKS.with_borrow(|p| p.get(n as usize).cloned()) {
        run(what, &url);
    }
}
unsafe extern "C" fn more(_: P, _: P) {
    let menu = fresh();
    for (url, name) in LIST.with_borrow(Clone::clone).into_iter().skip(FIT.get()).take(LISTED) {
        item(menu, &name.chars().take(40).collect::<String>(), Do::Open, &url);
    }
    item(menu, "", Do::Open, "");
    item(menu, "All bookmarks", Do::All, "");
    open(menu, NIL);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icons_survive_as_text() {
        assert_eq!(unhex(&hex(b"\x89PNG\0\xff")), b"\x89PNG\0\xff");
        assert!(unhex("zz").is_empty());
    }
}
