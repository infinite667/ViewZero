// GTK 3 and WebKitGTK 4.1. All objects and callbacks stay on the GTK thread.
use crate::browser::{local::{self, local}, Command::*, *};
use std::{
    cell::Cell,
    ffi::{c_char, c_void, CStr, CString},
    ptr::null_mut,
};
type P = *mut c_void;
type Str = *const c_char;
const NIL: P = null_mut();
fn c(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}
unsafe fn string(p: Str) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_init(argc: P, argv: P);
    fn gtk_main();
    fn gtk_main_quit();
    fn gtk_window_new(kind: i32) -> P;
    fn gtk_overlay_new() -> P;
    fn gtk_widget_queue_draw(w: P);
    #[link_name = "gtk_container_set_border_width"]
    fn gtk_container_set_border_width_raw(c: P, n: u32);
    fn gtk_overlay_add_overlay(o: P, w: P);
    fn gtk_window_set_decorated(w: P, on: i32);
    #[link_name = "gtk_window_set_default_size"]
    fn gtk_window_set_default_size_raw(w: P, x: i32, y: i32);
    fn gtk_window_set_title(w: P, s: Str);
    #[link_name = "gtk_box_pack_end"]
    fn gtk_box_pack_end_raw(b: P, child: P, expand: i32, fill: i32, pad: u32);
    fn gtk_header_bar_pack_start(h: P, w: P);
    fn gtk_entry_set_icon_from_icon_name(e: P, pos: i32, name: Str);
    #[link_name = "gtk_box_new"]
    fn gtk_box_new_raw(kind: i32, spacing: i32) -> P;
    #[link_name = "gtk_box_pack_start"]
    fn gtk_box_pack_start_raw(b: P, child: P, expand: i32, fill: i32, pad: u32);
    fn gtk_container_add(p: P, v: P);
    fn gtk_widget_show_all(p: P);
    fn gtk_widget_set_visible(p: P, visible: i32);
    fn gtk_widget_set_no_show_all(p: P, on: i32);
    fn gtk_widget_destroy(p: P);
    fn gtk_widget_grab_focus(p: P);
    fn gtk_widget_set_name(p: P, name: Str);
    fn gtk_widget_set_halign(p: P, a: i32);
    fn gtk_widget_set_valign(p: P, a: i32);
    fn gtk_entry_new() -> P;
    fn gtk_entry_get_text(p: P) -> Str;
    fn gtk_entry_set_text(p: P, s: Str);
    fn gtk_entry_set_placeholder_text(p: P, s: Str);
    fn gtk_editable_select_region(p: P, start: i32, end: i32);
    fn gtk_label_new(s: Str) -> P;
    fn gtk_label_set_text(p: P, s: Str);
    fn gtk_button_new_with_label(s: Str) -> P;
    fn gtk_header_bar_new() -> P;
    fn gtk_header_bar_set_decoration_layout(h: P, s: Str);
    fn gtk_bin_get_child(b: P) -> P;
    fn gtk_label_set_xalign(l: P, x: f32);
    fn gtk_button_new() -> P;
    #[link_name = "gtk_widget_set_margin_top"]
    fn gtk_widget_set_margin_top_raw(w: P, n: i32);
    fn gtk_widget_get_allocated_height(w: P) -> i32;
    fn gtk_box_set_homogeneous(b: P, on: i32);
    fn gtk_entry_set_has_frame(e: P, on: i32);
    fn gtk_header_bar_set_show_close_button(h: P, on: i32);
    fn gtk_header_bar_set_custom_title(h: P, w: P);
    fn gtk_window_set_titlebar(w: P, t: P);
    fn gtk_button_set_image(b: P, image: P);
    fn gtk_menu_new() -> P;
    fn gtk_menu_item_new_with_label(s: Str) -> P;
    fn gtk_menu_shell_append(m: P, item: P);
    fn gtk_container_foreach(p: P, f: unsafe extern "C" fn(P, P), data: P);
    #[link_name = "gtk_widget_set_size_request"]
    fn gtk_widget_set_size_request_raw(p: P, w: i32, h: i32);
    fn gtk_widget_set_tooltip_text(p: P, s: Str);
    fn gtk_css_provider_new() -> P;
    #[link_name = "gtk_css_provider_load_from_data"]
    fn gtk_css_provider_load_from_data_raw(p: P, data: Str, n: isize, error: P) -> i32;
    fn gtk_style_context_add_provider_for_screen(s: P, p: P, priority: u32);
    fn gtk_dialog_run(p: P) -> i32;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_screen_get_default() -> P;
    fn gdk_event_get_keyval(e: P, value: *mut u32) -> i32;
    fn gdk_event_get_state(e: P, state: *mut u32) -> i32;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_signal_connect_data(p: P, name: Str, f: P, data: P, destroy: P, flags: i32) -> usize;
    fn g_object_unref(p: P);
    fn g_object_set(p: P, name: Str, ...);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_bytes_new(data: *const u8, n: usize) -> P;
    fn g_bytes_unref(p: P);
    fn g_get_user_cache_dir() -> Str;
    fn g_get_user_data_dir() -> Str;
    fn g_free(p: P);
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_timeout_add_seconds(s: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_date_time_new_now_local() -> P;
    fn g_date_time_format(t: P, format: Str) -> *mut c_char;
    fn g_date_time_unref(t: P);
}
#[link(name = "soup-3.0")]
extern "C" {
    fn soup_message_headers_get_one(h: P, name: Str) -> Str;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_new_ephemeral() -> P;
    fn webkit_web_context_get_default() -> P;
    fn webkit_web_context_get_cookie_manager(c: P) -> P;
    fn webkit_cookie_manager_set_persistent_storage(m: P, file: Str, kind: i32);
    #[link_name = "webkit_web_view_get_zoom_level"]
    fn webkit_web_view_get_zoom_level_raw(w: P) -> f64;
    #[link_name = "webkit_web_view_set_zoom_level"]
    fn webkit_web_view_set_zoom_level_raw(w: P, z: f64);
    fn webkit_print_operation_new(w: P) -> P;
    fn webkit_print_operation_run_dialog(o: P, parent: P) -> i32;
    fn webkit_web_view_get_uri(w: P) -> Str;
    fn webkit_web_view_load_uri(w: P, s: Str);
    fn webkit_web_view_go_back(w: P);
    fn webkit_web_view_go_forward(w: P);
    fn webkit_web_view_reload(w: P);
    fn webkit_web_view_set_is_muted(w: P, muted: i32);
    fn webkit_web_view_get_user_content_manager(w: P) -> P;
    fn webkit_web_view_new_with_context(context: P) -> P;
    fn webkit_user_content_filter_store_new(path: Str) -> P;
    fn webkit_user_content_filter_store_save(
        store: P,
        id: Str,
        bytes: P,
        cancellable: P,
        cb: unsafe extern "C" fn(P, P, P),
        data: P,
    );
    fn webkit_user_content_filter_store_save_finish(store: P, result: P, err: P) -> P;
    fn webkit_user_content_manager_add_filter(manager: P, filter: P);
    fn webkit_navigation_policy_decision_get_navigation_action(d: P) -> P;
    fn webkit_navigation_action_get_request(a: P) -> P;
    fn webkit_uri_request_get_uri(r: P) -> Str;
    fn webkit_policy_decision_ignore(d: P);
    fn webkit_policy_decision_use_with_policies(d: P, policies: P);
    fn webkit_website_policies_new_with_policies(first: Str, ...) -> P;
    fn webkit_permission_request_deny(p: P);
    fn webkit_response_policy_decision_is_mime_type_supported(d: P) -> i32;
    fn webkit_download_cancel(p: P);
    fn webkit_policy_decision_download(d: P);
    fn webkit_response_policy_decision_get_response(d: P) -> P;
    fn webkit_uri_response_get_http_headers(r: P) -> P;
}
// GTK 3 cannot enlarge a window by a part such as 125%, so every size is enlarged here.
// Text and icons stay sharp. WSL does not pass on the Windows display scaling, so 125% is
// used there. VIEWZERO_SCALE chooses another value, such as 1.5.
fn scale() -> f64 {
    static SCALE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| {
        let usual = if std::env::var_os("WSL_DISTRO_NAME").is_some() { 1.25 } else { 1.0 };
        std::env::var("VIEWZERO_SCALE").ok().and_then(|v| v.parse::<f64>().ok()).filter(|v| (1.0..=3.0).contains(v)).unwrap_or(usual)
    })
}
fn sc(n: i32) -> i32 {
    if n <= 0 {
        n
    } else {
        (f64::from(n) * scale()).round() as i32
    }
}
// Enlarges every length in px. Text in quotes, such as a file address, is left alone.
fn scaled_css(css: &str, k: f64) -> String {
    let (mut out, mut number, mut quote) = (String::new(), String::new(), None);
    let mut chars = css.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            out.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && chars.peek().is_some_and(char::is_ascii_digit)) {
            number.push(ch);
            continue;
        }
        if !number.is_empty() {
            if ch == 'p' && chars.peek() == Some(&'x') {
                out.push_str(&format!("{:.2}", number.parse::<f64>().unwrap_or(0.0) * k));
            } else {
                out.push_str(&number);
            }
            number.clear();
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
        }
        out.push(ch);
    }
    out.push_str(&number);
    out
}
unsafe fn gtk_css_provider_load_from_data(p: P, data: Str, _: isize, error: P) -> i32 {
    let text = string(data);
    let k = scale();
    let mut css = scaled_css(&text, k);
    // The window buttons use icons of the system theme.
    if k > 1.0 && text.contains("#titlebar") {
        css.push_str(&format!(" #titlebar button.titlebutton image, #toolbar entry image {{ -gtk-icon-transform: scale({k}); }}"));
    }
    gtk_css_provider_load_from_data_raw(p, c(&css).as_ptr(), -1, error)
}
unsafe fn gtk_window_set_default_size(w: P, x: i32, y: i32) {
    gtk_window_set_default_size_raw(w, sc(x), sc(y))
}
unsafe fn gtk_widget_set_size_request(p: P, w: i32, h: i32) {
    gtk_widget_set_size_request_raw(p, sc(w), sc(h))
}
unsafe fn gtk_widget_set_margin_top(w: P, n: i32) {
    gtk_widget_set_margin_top_raw(w, sc(n))
}
unsafe fn gtk_container_set_border_width(c: P, n: u32) {
    gtk_container_set_border_width_raw(c, sc(n as i32) as u32)
}
unsafe fn gtk_box_new(kind: i32, spacing: i32) -> P {
    gtk_box_new_raw(kind, sc(spacing))
}
unsafe fn gtk_box_pack_start(b: P, child: P, expand: i32, fill: i32, pad: u32) {
    gtk_box_pack_start_raw(b, child, expand, fill, sc(pad as i32) as u32)
}
unsafe fn gtk_box_pack_end(b: P, child: P, expand: i32, fill: i32, pad: u32) {
    gtk_box_pack_end_raw(b, child, expand, fill, sc(pad as i32) as u32)
}
// Zoom is counted from the enlarged size, so 100% looks as on Windows.
unsafe fn webkit_web_view_get_zoom_level(w: P) -> f64 {
    webkit_web_view_get_zoom_level_raw(w) / scale()
}
unsafe fn webkit_web_view_set_zoom_level(w: P, z: f64) {
    webkit_web_view_set_zoom_level_raw(w, z * scale())
}
thread_local! {
    static WIN:Cell<P>=const{Cell::new(NIL)};
    static BOX:Cell<P>=const{Cell::new(NIL)};
    static HOME:Cell<P>=const{Cell::new(NIL)};
    static STATUS:Cell<P>=const{Cell::new(NIL)};
    static CLOCK:Cell<[P;2]>=const{Cell::new([NIL;2])};
    static LAUNCH:Cell<P>=const{Cell::new(NIL)};
    static CUSTOM: Cell<P> = const { Cell::new(NIL) };
    // The start page shows why a page did not open.
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static TABS:Cell<P>=const{Cell::new(NIL)};
    static SIDE:Cell<P>=const{Cell::new(NIL)};
    static EDIT:Cell<P>=const{Cell::new(NIL)};
    static OPEN_TABS:std::cell::RefCell<(Vec<String>,usize)>=Default::default();
    // The view of each of those tabs, for its site icon.
    static TAB_VIEWS:std::cell::RefCell<Vec<usize>>=Default::default();
    static CONTEXT:Cell<P>=const{Cell::new(NIL)};
    static LINKBAR:Cell<P>=const{Cell::new(NIL)};
}
#[path = "linux_extra.rs"]
mod extra;
#[path = "linux_menu.rs"]
mod menu;
#[path = "linux_ext.rs"]
mod ext;
#[path = "linux_import.rs"]
mod importer;
#[path = "linux_people.rs"]
mod persons;
pub use extra::{popup, Popup};
#[path = "linux_downloads.rs"]
mod downloads;
#[path = "linux_grab.rs"]
pub mod grabber;
#[path = "linux_panels.rs"]
mod panels;
#[path = "linux_shield.rs"]
mod shield;
#[path = "linux_sites.rs"]
mod sites;
#[path = "linux_files.rs"]
mod files;
#[path = "linux_art.rs"]
mod art;
#[path = "linux_vault.rs"]
pub mod vault;
#[path = "linux_update.rs"]
mod update;
#[path = "linux_tools.rs"]
mod tools;
#[path = "linux_suggest.rs"]
mod suggest;
#[path = "linux_links.rs"]
mod links;
#[path = "linux_clear.rs"]
mod clear;
#[path = "linux_ask.rs"]
mod ask;
use ask::Kind;
#[path = "linux_tabs.rs"]
mod tabs;
#[path = "linux_marks.rs"]
mod marks;
#[path = "linux_torrent.rs"]
mod torrent;
#[path = "linux_single.rs"]
mod single;
#[path = "linux_safe.rs"]
mod safe;
pub struct View(P);
impl View {
    // An error page covers the view without closing it.
    pub fn show(&self, v: bool) {
        self.visible(v);
    }
    pub fn idle(&self) -> bool {
        unsafe { extra::idle(self.0) }
    }
    pub fn visible(&self, v: bool) {
        extra::OPENERS.with_borrow_mut(|o| o.show(self.0 as usize, v));
        unsafe { gtk_widget_set_visible(self.0, v as i32) }
    }
    pub fn navigate(&self, s: &str) {
        extra::OPENERS.with_borrow_mut(|o| o.clear(self.0 as usize));
        let mut s = s.to_owned();
        if let Some(query) = s.strip_prefix("https://www.google.com/search?") {
            // The chosen search engine, as on Windows.
            if vault::page::pref("brave", false) {
                s = format!("https://search.brave.com/search?{query}");
            } else if vault::page::pref("duck", false) {
                s = format!("https://duckduckgo.com/?{query}");
            }
        }
        unsafe { webkit_web_view_load_uri(self.0, c(&s).as_ptr()) }
    }
    pub fn sound(&self, muted: bool) {
        shield::mute(self.0, muted)
    }
    pub fn command(&self, cmd: Command) {
        unsafe {
            match cmd {
                Back => webkit_web_view_go_back(self.0),
                Forward => webkit_web_view_go_forward(self.0),
                _ => webkit_web_view_reload(self.0),
            }
        }
    }
}
impl Drop for View {
    fn drop(&mut self) {
        extra::forget(self.0);
        tools::translate::forget(self.0);
        sites::closed(self.0);
        unsafe {
            vault::forget(self.0);
            shield::forget(self.0)
        }
        panels::VIEWS.with_borrow_mut(|v| v.retain(|&w| w != self.0));
        unsafe { gtk_widget_destroy(self.0) }
    }
}
unsafe fn on(w: P, name: &str, cb: P, data: usize) {
    g_signal_connect_data(w, c(name).as_ptr(), cb, data as P, NIL, 0);
}
unsafe extern "C" fn source(w: P, _: P, id: P) {
    let s = string(webkit_web_view_get_uri(w));
    grabber::page(&s);
    if opens(&s) || s == "about:blank" {
        dispatch(Event::Source(id as u64, s));
    }
}
unsafe fn attachment(d: P) -> bool {
    let headers = webkit_uri_response_get_http_headers(webkit_response_policy_decision_get_response(d));
    !headers.is_null()
        && string(soup_message_headers_get_one(headers, c"Content-Disposition".as_ptr()))
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("attachment")
}
unsafe extern "C" fn policy(w: P, d: P, kind: i32, id: P) -> i32 {
    let ok = match kind {
        0 | 1 => {
            let req = webkit_navigation_action_get_request(
                webkit_navigation_policy_decision_get_navigation_action(d),
            );
            let url = string(webkit_uri_request_get_uri(req));
            let action = webkit_navigation_policy_decision_get_navigation_action(d);
            // The store button. A question follows before anything is added.
            if let Some(id) = url.strip_prefix("viewzero-add:") {
                if string(webkit_web_view_get_uri(w)).starts_with("https://chromewebstore.google.com/") {
                    ext::add(id);
                }
            }
            if let Some(order) = url.strip_prefix("viewzero-save:") {
                if extra::clicked(action) && extra::front_view() == Some(w) {
                    grabber::order(order, &string(webkit_web_view_get_uri(w)));
                }
            }
            // Only a click may ask to open another app.
            if links::link(&url) && extra::clicked(action) {
                links::offer(url.clone());
            }
            if torrent::magnet(&url) && extra::clicked(action) {
                torrent::offer(&url);
            }
            // An address that this view was told to open is the page itself. Upgrade it
            // before anything is sent. Links are upgraded when they start loading.
            let main = kind == 0 && url == string(webkit_web_view_get_uri(w));
            (allowed(&url) || url == "about:blank" || local(&url) && extra::to_file(w, action))
                && !extra::doubtful(w, id as u64, &url)
                && !(main && extra::redirect(w, id as u64, &url))
        }
        // Files the page cannot show, or that the site offers as a download, are saved.
        2 => {
            if webkit_response_policy_decision_is_mime_type_supported(d) != 0 && !attachment(d) {
                true
            } else {
                webkit_policy_decision_download(d);
                return 1;
            }
        }
        _ => false,
    };
    if ok {
        let target = string(webkit_web_view_get_uri(w));
        // What the person chose for this site. Without a choice only silent videos start.
        if let Some(on) = (kind == 0).then(|| sites::of(&target, "autoplay")).flatten() {
            let policies = webkit_website_policies_new_with_policies(c"autoplay".as_ptr(), if on { 0i32 } else { 2i32 }, NIL);
            webkit_policy_decision_use_with_policies(d, policies);
            g_object_unref(policies);
            return 1;
        }
        0
    } else {
        webkit_policy_decision_ignore(d);
        1
    }
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_save(cr: P);
    fn cairo_restore(cr: P);
    fn cairo_new_path(cr: P);
    fn cairo_move_to(cr: P, x: f64, y: f64);
    fn cairo_line_to(cr: P, x: f64, y: f64);
    fn cairo_arc(cr: P, x: f64, y: f64, radius: f64, from: f64, to: f64);
    fn cairo_close_path(cr: P);
    fn cairo_stroke(cr: P);
    fn cairo_clip(cr: P);
    fn cairo_translate(cr: P, x: f64, y: f64);
    fn cairo_scale(cr: P, x: f64, y: f64);
    fn cairo_set_source_rgb(cr: P, r: f64, g: f64, b: f64);
    fn cairo_set_line_width(cr: P, width: f64);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_get_allocated_width(w: P) -> i32;
    fn gtk_window_is_maximized(w: P) -> i32;
    fn gtk_widget_draw(w: P, cr: P);
}
// The rounded window. The tab bar is the top half and the layer under it the bottom half.
// Each is drawn inside a rounded shape, so nothing is painted in the corners and the
// shadow that GTK has already drawn there stays. The outline is one line on top.
unsafe extern "C" fn rounded(widget: P, cr: P, top: P) -> i32 {
    thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
    // The second call, made from below, lets GTK draw as usual.
    if INSIDE.get() || gtk_window_is_maximized(WIN.get()) != 0 {
        return 0;
    }
    use std::f64::consts::PI;
    let w = f64::from(gtk_widget_get_allocated_width(widget));
    let h = f64::from(gtk_widget_get_allocated_height(widget));
    let r = f64::from(sc(8));
    // A whole number of pixels keeps the line sharp.
    let line = scale().round();
    let d = line / 2.0;
    cairo_save(cr);
    cairo_new_path(cr);
    if top.is_null() {
        cairo_move_to(cr, 0.0, 0.0);
        cairo_line_to(cr, w, 0.0);
        cairo_arc(cr, w - r, h - r, r, 0.0, PI / 2.0);
        cairo_arc(cr, r, h - r, r, PI / 2.0, PI);
    } else {
        cairo_move_to(cr, 0.0, h);
        cairo_arc(cr, r, r, r, PI, 1.5 * PI);
        cairo_arc(cr, w - r, r, r, 1.5 * PI, 2.0 * PI);
        cairo_line_to(cr, w, h);
    }
    cairo_close_path(cr);
    cairo_clip(cr);
    INSIDE.set(true);
    gtk_widget_draw(widget, cr);
    INSIDE.set(false);
    // Side, curve, edge, curve, side. The lower half is the upper half upside down.
    if top.is_null() {
        cairo_translate(cr, 0.0, h);
        cairo_scale(cr, 1.0, -1.0);
    }
    cairo_new_path(cr);
    cairo_set_source_rgb(cr, 61.0 / 255.0, 58.0 / 255.0, 73.0 / 255.0);
    cairo_set_line_width(cr, line);
    cairo_move_to(cr, d, h);
    cairo_arc(cr, r, r, r - d, PI, 1.5 * PI);
    cairo_arc(cr, w - r, r, r - d, 1.5 * PI, 2.0 * PI);
    cairo_line_to(cr, w - d, h);
    cairo_stroke(cr);
    cairo_restore(cr);
    1
}
unsafe fn draw_outline(widget: P, top: bool) {
    g_signal_connect_data(widget, c"draw".as_ptr(), rounded as P, top as usize as P, NIL, 0);
}
// Pages need nothing of their own: the window outline lies over them.
unsafe fn round_corners(_: P) {}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_header_bar_pack_end(h: P, w: P);
    fn gtk_window_iconify(w: P);
    fn gtk_window_maximize(w: P);
    fn gtk_window_unmaximize(w: P);
    fn gtk_window_close(w: P);
}
// The window buttons of the Windows version: thin lines, 44 by 36.
unsafe fn window_icon(shape: &str) -> P {
    art::image(10, 10, &format!(r##"<path d="{shape}" fill="none" stroke="#f8f7ff" stroke-width="1"/>"##))
}
const MINIMIZE: &str = "M0 5.5h10";
const MAXIMIZE: &str = "M2 .5h6a1.500 1.500 0 0 1 1.500 1.500v6a1.500 1.500 0 0 1-1.500 1.500H2a1.500 1.500 0 0 1-1.500-1.500V2A1.500 1.500 0 0 1 2 .5z";
const RESTORE: &str = "M1.500 2.500h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM2.500 2.500v-1a1 1 0 0 1 1-1H7a2.500 2.500 0 0 1 2.500 2.500v3.500a1 1 0 0 1-1 1h-1";
const CLOSE: &str = "M.5 .5l9 9M9.5 .5l-9 9";
unsafe extern "C" fn window_button(_: P, which: P) {
    let win = WIN.get();
    match which as usize {
        0 => gtk_window_iconify(win),
        1 if gtk_window_is_maximized(win) != 0 => gtk_window_unmaximize(win),
        1 => gtk_window_maximize(win),
        _ => gtk_window_close(win),
    }
}
// The middle button shows two squares while the window is maximized.
unsafe extern "C" fn window_state(win: P, _: P, button: P) -> i32 {
    let shape = if gtk_window_is_maximized(win) != 0 { RESTORE } else { MAXIMIZE };
    gtk_button_set_image(button, window_icon(shape));
    gtk_widget_show_all(button);
    0
}
unsafe fn window_buttons(bar: P) {
    // Packed from the right edge, so Close comes first.
    for (which, shape, tip) in [(2, CLOSE, "Close"), (1, MAXIMIZE, "Maximize"), (0, MINIMIZE, "Minimize")] {
        let b = gtk_button_new();
        gtk_button_set_image(b, window_icon(shape));
        gtk_widget_set_name(b, c"winbtn".as_ptr());
        gtk_widget_set_tooltip_text(b, c(tip).as_ptr());
        gtk_widget_set_size_request(b, 44, 36);
        gtk_widget_set_valign(b, 1);
        gtk_widget_set_margin_top(b, 2);
        on(b, "clicked", window_button as P, which);
        gtk_header_bar_pack_end(bar, b);
        if which == 1 {
            g_signal_connect_data(WIN.get(), c"window-state-event".as_ptr(), window_state as P, b, NIL, 1);
        }
    }
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_box_reorder_child(b: P, child: P, at: i32);
    fn gtk_image_new_from_surface(surface: P) -> P;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_image_surface_create(format: i32, w: i32, h: i32) -> P;
    fn cairo_image_surface_get_width(s: P) -> i32;
    fn cairo_image_surface_get_height(s: P) -> i32;
    fn cairo_create(s: P) -> P;
    fn cairo_destroy(c: P);
    fn cairo_set_source_surface(c: P, s: P, x: f64, y: f64);
    fn cairo_paint(c: P);
    fn cairo_surface_destroy(s: P);
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_view_get_favicon(w: P) -> P;
    fn webkit_web_context_set_favicon_database_directory(c: P, folder: Str);
}
// Puts the icon of a tab's site at the start of its row.
unsafe fn tab_icon(row: P, i: usize) {
    let view = TAB_VIEWS.with_borrow(|v| v.get(i).copied().unwrap_or(0)) as P;
    if view.is_null() {
        return;
    }
    let icon = webkit_web_view_get_favicon(view);
    if icon.is_null() {
        return;
    }
    let (w, h) = (cairo_image_surface_get_width(icon), cairo_image_surface_get_height(icon));
    if w < 1 || h < 1 {
        return;
    }
    let n = sc(18);
    let small = cairo_image_surface_create(0, n, n);
    let draw = cairo_create(small);
    cairo_scale(draw, f64::from(n) / f64::from(w), f64::from(n) / f64::from(h));
    cairo_set_source_surface(draw, icon, 0.0, 0.0);
    cairo_paint(draw);
    cairo_destroy(draw);
    let image = gtk_image_new_from_surface(small);
    cairo_surface_destroy(small);
    gtk_box_pack_start(row, image, 0, 0, 4);
    gtk_box_reorder_child(row, image, 0);
}
unsafe fn start_engine() -> bool {
    if CONTEXT.get().is_null() {
        safe::wait();
        let ctx = if private() {
            webkit_web_context_new_ephemeral()
        } else {
            webkit_web_context_get_default()
        };
        if ctx.is_null() {
            return false;
        }
        CONTEXT.set(ctx);
        // Site icons, for the list of open tabs.
        webkit_web_context_set_favicon_database_directory(ctx, std::ptr::null());
        if !private() {
            keep_cookies(ctx);
        }
        on(ctx, "download-started", downloads::started as P, 0);
        ext::run::engine(ctx);
        vault::page::apply_strict();
        shield::lists::check();
    }
    true
}
unsafe fn make_view(id: u64) {
    if !start_engine() {
        dispatch(Event::Failed(id));
        return;
    }
    // A pop-up shares the storage of its opener.
    let popup = extra::take_popup(id);
    let (w, from) = popup.unwrap_or_else(|| (extra::new_view(NIL), String::new()));
    panels::VIEWS.with_borrow_mut(|v| v.push(w));
    on(w, "notify::uri", source as P, id as usize);
    on(w, "decide-policy", policy as P, id as usize);
    on(w, "notify::favicon", marks::icon_changed as P, 0);
    extra::install(w, id);
    vault::watch(w);
    shield::watch(w, &from);
    webkit_web_view_set_zoom_level(w, 1.0);
    gtk_box_pack_start(BOX.get(), w, 1, 1, 0);
    dispatch(Event::Ready(id, View(w)));
}
// WebKitGTK forgets cookies on exit unless it is given a file, which signed people out.
unsafe fn keep_cookies(context: P) {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::path::PathBuf::from(string(g_get_user_data_dir())).join("viewzero");
    let file = folder.join("cookies.sqlite");
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    // Only this user may read them.
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(&file);
    let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    let manager = webkit_web_context_get_cookie_manager(context);
    webkit_cookie_manager_set_persistent_storage(manager, c(&file.to_string_lossy()).as_ptr(), 1);
}
// "Start the engine while typing": does the slow first steps before an address is sent.
unsafe fn warm() {
    if !shield::ready() {
        shield::prepare(None);
    }
}
pub fn create(id: u64) {
    unsafe {
        if shield::ready() {
            make_view(id);
        } else {
            shield::prepare(Some(id));
        }
    }
}
pub fn focus() {
    unsafe {
        gtk_widget_grab_focus(EDIT.get());
        gtk_editable_select_region(EDIT.get(), 0, -1)
    }
}
// An address or a file given at start, as when another app opens it.
pub fn requested() -> Option<String> {
    asked()?.ok()
}
unsafe extern "C" fn cannot_show(name: P) -> i32 {
    ask::tell(&local::refusal(&Box::from_raw(name.cast::<String>())));
    0
}
// Err names a file that no browser can show.
pub fn asked() -> Option<Result<String, String>> {
    static ASKED: std::sync::OnceLock<Option<Result<String, String>>> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| local::wanted(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()))).clone()
}
// Only one window of a profile reopens and saves the tabs, as on Windows. Others, and a window
// opened for a link, would copy every tab and then save over them.
pub fn keeps_session() -> bool {
    static KEEPS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KEEPS.get_or_init(|| {
        // After an update the old window needs a moment to close.
        let restarted = std::env::var_os("VIEWZERO_RESTART").is_some();
        std::env::remove_var("VIEWZERO_RESTART");
        if private() || requested().is_some() || std::env::args_os().skip(1).any(|a| a == "--new") {
            return false;
        }
        let folder = std::path::PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero");
        let _ = std::fs::create_dir_all(&folder);
        let Ok(file) = std::fs::File::create(folder.join("session.lock")) else { return true };
        for _ in 0..if restarted { 100 } else { 1 } {
            if file.try_lock().is_ok() {
                // Held until this window is gone.
                std::mem::forget(file);
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    })
}
// The tabs of last time, read before the first draw saves over them.
pub fn restore() -> Session {
    if !keeps_session() {
        Session::default()
    } else {
        vault::page::saved_tabs()
    }
}
pub fn quit() {
    unsafe { gtk_main_quit() }
}
pub fn invalid() {
    unsafe {
        ask::tell("Enter a search or a web address.\n\nAn address with a user name or password in it is not opened.");
    }
    focus();
}
pub fn render(b: &Browser, update: bool) {
    unsafe {
        tabs::draw(b);
        let t = b.current();
        if update {
            suggest::put(EDIT.get(), &t.url);
        }
        gtk_widget_set_visible(HOME.get(), (t.view.is_none() || t.error.is_some()) as i32);
        let message = if let Some(e) = extra::show(t, LINKBAR.get()) {
            e
        } else if !t.url.is_empty() && t.view.is_none() {
            "Opening page…"
        } else if private() {
            "Private window"
        } else {
            "V⁰   ViewZero"
        };
        gtk_label_set_text(STATUS.get(), c(message).as_ptr());
        let failed = t.error.is_some();
        gtk_widget_set_name(STATUS.get(), if failed { c"headline" } else { c"mark" }.as_ptr());
        gtk_widget_set_name(HOME.get(), if failed { c"failed" } else { c"home" }.as_ptr());
        gtk_widget_set_valign(LAUNCH.get(), if failed { 3 } else { 1 });
        gtk_widget_set_visible(CUSTOM.get(), !failed as i32);
        FAILED.set(failed);
        place(NIL, NIL, NIL);
        // The plain home screen shows the clock and search, as on Windows.
        gtk_widget_set_visible(STATUS.get(), (message != "V⁰   ViewZero") as i32);
        let title = format!(
            "ViewZero{}{}",
            if private() { " • Private" } else { "" },
            if t.url.starts_with("http://") {
                " • Not secure"
            } else {
                ""
            }
        );
        gtk_window_set_title(WIN.get(), c(&title).as_ptr());
        extra::mark_address(&t.url, t.view.is_none() || t.error.is_some());
        shield::show_count();
    }
}
const UNLOAD: &str = "Unload background pages?\n\nTheir addresses stay in the tab bar. Unsaved forms and page history in those tabs will be lost.";
const ACTIONS: [Command; 13] = [
    Back,
    Forward,
    Reload,
    Home,
    New,
    Close,
    WindowMode(true),
    Release,
    Link(0),
    Link(1),
    Link(2),
    Link(3),
    Link(4),
];
unsafe extern "C" fn click(_: P, data: P) {
    vault::page::close();
    let cmd = ACTIONS[data as usize];
    if !matches!(cmd, Release)
        || ask::ask(UNLOAD, "Unload", "Cancel", Kind::Plain)
    {
        command(cmd)
    }
}
unsafe extern "C" fn select(_: P, n: P) {
    vault::page::close();
    command(Select(n as usize))
}
unsafe extern "C" fn close_tab(_: P, n: P) {
    command(CloseAt(n as usize))
}
unsafe extern "C" fn remove(w: P, _: P) {
    gtk_widget_destroy(w)
}
unsafe fn icon_button(icon: &str, tip: &str) -> P {
    let w = gtk_button_new();
    gtk_button_set_image(w, art::icon(icon));
    gtk_widget_set_tooltip_text(w, c(tip).as_ptr());
    gtk_widget_set_name(w, c"flat".as_ptr());
    gtk_widget_set_valign(w, 3);
    w
}
unsafe extern "C" fn place(_: P, _: P, _: P) -> i32 {
    // The search box sits at the same height as on Windows: about a third down the window.
    let top = gtk_widget_get_allocated_height(WIN.get()) * 34 / 100 - sc(248);
    gtk_widget_set_margin_top_raw(LAUNCH.get(), if FAILED.get() { 0 } else { top.max(sc(10)) });
    0
}
unsafe fn now(format: &str) -> String {
    let t = g_date_time_new_now_local();
    let p = g_date_time_format(t, c(format).as_ptr());
    let s = string(p);
    g_free(p.cast());
    g_date_time_unref(t);
    s
}
unsafe extern "C" fn clock(_: P) -> i32 {
    let [time, date] = CLOCK.get();
    let hello = match now("%H").parse::<u32>().unwrap_or(12) {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    gtk_label_set_text(time, c(&now("%H:%M")).as_ptr());
    gtk_label_set_text(date, c(&format!("{hello}  ·  {}", now("%A, %B %-d"))).as_ptr());
    1
}
unsafe extern "C" fn enter(w: P, _: P) {
    vault::page::close();
    let typed = string(gtk_entry_get_text(w));
    if torrent::magnet(typed.trim()) {
        focus();
        torrent::offer(typed.trim());
    } else {
        dispatch(Event::Input(typed));
        // The keyboard goes on to the page, as on Windows.
        if let Some(view) = extra::front_view() {
            gtk_widget_grab_focus(view);
        }
    }
}
// As on Windows, a running download is not stopped without asking.
unsafe fn may_close() -> bool {
    !(downloads::busy() || torrent::busy())
        || ask::ask(
            "Close ViewZero while a download is active?\n\nThe download stops.",
            "Close",
            "Stay",
            Kind::Danger,
        )
}
unsafe extern "C" fn close(_: P, _: P, _: P) -> i32 {
    if may_close() {
        quit();
    }
    1
}
unsafe extern "C" fn key(_: P, e: P, _: P) -> i32 {
    let (mut k, mut s) = (0, 0);
    gdk_event_get_keyval(e, &mut k);
    gdk_event_get_state(e, &mut s);
    // Escape and the shortcuts close the menu first. Keys such as Ctrl alone do not.
    let shortcut = s & 4 != 0 && !(0xffe1..=0xffee).contains(&k);
    if k == 0xff1b || shortcut {
        let closed = menu::close();
        if closed && k == 0xff1b {
            return 1;
        }
    }
    if !vault::page::open() && tools::key(k, s & 4 != 0, s & 1 != 0) {
        return 1;
    }
    // Escape leaves the Vault page.
    if k == 0xff1b && vault::page::open() {
        vault::page::close();
        return 1;
    }
    let tool = match (k, s & 4 != 0) {
        (0xffc8, _) => 5,
        (0xffc9, _) => 4,
        (100, true) => 0,
        (83, true) => 1,
        (69, true) => 2,
        (117, true) => 3,
        _ => 9,
    };
    if tool != 9 {
        extra::tool(tool);
        return 1;
    }
    if s & 4 == 0 {
        return 0;
    }
    // The same page shortcuts as on Windows. s & 1 is Shift.
    let section = match (k, s & 1 != 0) {
        (104, false) => Some("History"),
        (106, false) => Some("Downloads"),
        (66, true) => Some("Bookmarks"),
        (44, _) => Some("Appearance"),
        // Ctrl+Shift+Delete
        (0xffff, true) => {
            clear::open();
            return 1;
        }
        _ => None,
    };
    if let Some(name) = section {
        vault::page::go(name);
        return 1;
    }
    if let Some(view) = extra::front_view() {
        let zoom = match k {
            0x2b | 0x3d | 0xffab => Some((webkit_web_view_get_zoom_level(view) + 0.1).min(3.0)),
            0x2d | 0xffad => Some((webkit_web_view_get_zoom_level(view) - 0.1).max(0.5)),
            0x30 | 0xffb0 => Some(1.0),
            _ => None,
        };
        if let Some(zoom) = zoom {
            webkit_web_view_set_zoom_level(view, zoom);
            return 1;
        }
        if k == 112 {
            let job = webkit_print_operation_new(view);
            webkit_print_operation_run_dialog(job, WIN.get());
            g_object_unref(job);
            return 1;
        }
    }
    let cmd = match k {
        84 => Reopen,
        108 => Focus,
        116 => New,
        119 => Close,
        114 => Reload,
        78 | 110 => WindowMode(s & 1 != 0),
        0xff09 => Next,
        0xfe20 => Previous,
        _ => return 0,
    };
    command(cmd);
    1
}
unsafe extern "C" fn go(_: P, search: P) {
    enter(search, NIL)
}
thread_local! {
    static RESTORED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
unsafe extern "C" fn time_up(_: P) -> i32 {
    std::process::exit(0);
}
unsafe extern "C" fn customize(_: P, _: P) {
    vault::page::go("Appearance");
}
// Opens the Downloads page, as on Windows. A running download keeps the list with its progress.
unsafe extern "C" fn show_downloads(_: P, _: P) {
    downloads::show();
}
thread_local! {
    static TOAST: Cell<(P, usize)> = const { Cell::new((NIL, 0)) };
}
unsafe extern "C" fn redraw(_: P) -> i32 {
    gtk_widget_queue_draw(WIN.get());
    0
}
unsafe extern "C" fn end_toast(id: P) -> i32 {
    let (label, latest) = TOAST.get();
    if id as usize == latest && !label.is_null() {
        gtk_widget_destroy(label);
        // The page has to draw the place under the notice again.
        g_timeout_add(30, redraw, NIL);
        TOAST.set((NIL, latest));
    }
    0
}
// A short notice at the top of the page that goes away by itself.
pub unsafe fn toast(message: &str) {
    let (old, last) = TOAST.get();
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    let label = gtk_label_new(c(message).as_ptr());
    gtk_widget_set_name(label, c"toast".as_ptr());
    gtk_widget_set_halign(label, 3);
    gtk_widget_set_valign(label, 1);
    gtk_widget_set_margin_top(label, 100);
    gtk_overlay_add_overlay(vault::page::LAYER.get(), label);
    gtk_widget_show_all(label);
    TOAST.set((label, last + 1));
    g_timeout_add_seconds(3, end_toast, (last + 1) as P);
}
// The .deb puts the home picture in /usr/share. Other installs get a copy of their own.
unsafe fn wallpaper(css: CString) -> CString {
    const SHARED: &str = "/usr/share/viewzero/dusk.jpg";
    if std::path::Path::new(SHARED).exists() {
        return css;
    }
    let folder = std::path::PathBuf::from(string(g_get_user_cache_dir())).join("viewzero");
    let file = folder.join("dusk.jpg");
    if !file.exists() {
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(&file, include_bytes!("../assets/dusk.jpg"));
    }
    let text = css.to_str().unwrap_or_default();
    c(&text.replace(SHARED, &file.to_string_lossy().replace('\'', "%27")))
}
pub fn run() {
    unsafe {
        if shield::lists::helper() {
            persons::begin();
            shield::lists::prepare();
        }
        if safe::helper() {
            persons::begin();
            safe::work();
            return;
        }
        persons::choose();
        persons::begin();
        // Another app asked for a link, and a window is already open for it.
        if single::handed_over() {
            return;
        }
        safe::begin();
        gtk_init(NIL, NIL);
        let css = gtk_css_provider_new();
        let data = c(r#"window,box { background-color:#0e0d13;color:#f8f7ff; }
    button,entry,combobox { background-image:none;background-color:#1a1921;color:#f8f7ff;border:1px solid #2a2734;border-radius:9px;padding:5px 9px;box-shadow:none;text-shadow:none; }
    #titlebar { background:#101016;border:none;box-shadow:none;padding:2px 6px;min-height:40px; } #titlebar box { background-color:transparent; }
    #titlebar button { background:transparent;border:none; }
    #titlebar #tab { background-color:#1a1921;border-radius:9px; } #titlebar #front { background-color:#302c3e;border-radius:9px;border-bottom:2px solid #af86ff; }
    #side { background-color:#101016; padding:8px 6px; } #side box, #side button { background-color:transparent; border-color:transparent; }
    #side #tab { background-color:#1a1921; border-radius:9px; min-height:32px; } #side #front { background-color:#302c3e; border-radius:9px; min-height:32px; }
    #toolbar, #toolbar box { background-color:#1a1921; } #toolbar { padding:4px 6px; } #toolbar entry { background-color:#101016; }
    tooltip, tooltip.background { background-color:#1a1921; border:1px solid #3d3654; border-radius:8px; } tooltip decoration { background:none; border:none; box-shadow:none; } tooltip box, tooltip label { background-color:transparent; color:#f8f7ff; }
    #flat, #flat button { background:transparent;border-color:transparent; }
    button:hover, #flat:hover, #titlebar button:hover { background-color:#3d3654; } entry:focus { border-color:#af86ff; }
    popover#panel { background-color:#1a1921; border:1px solid #3d3654; border-radius:10px; padding:8px; }
    popover#panel box, popover#panel label { background-color:transparent; }
    popover#panel #item { background:transparent; border:none; padding:5px 9px; min-height:22px; }
    popover#panel #item:hover { background-color:#3d3654; }
    popover#panel #keys { color:#bab5c9; font-size:12px; } popover#panel #heading { font-size:16px; font-weight:700; }
    popover#panel #zoom button { padding:2px 12px; min-height:22px; background-color:#302c3e; border:none; }
    popover#panel #card { background-color:#242230; border-radius:10px; padding:10px 12px; }
    popover#panel #strong { font-weight:700; }
    popover#panel button#login { background-color:#242230; border:none; border-radius:10px; padding:7px 12px; } popover#panel button#login:hover { background-color:#352c49; } popover#panel #accent { color:#af86ff; font-weight:700; }
    popover#panel #warn { color:#ffb453; font-size:12px; } popover#panel #main { background-color:#8052f0; border:none; } popover#panel #soft { background-color:#383246; border:none; }
    popover#panel progressbar trough { min-height:4px; background-color:#484156; border:none; border-radius:2px; } popover#panel progressbar progress { min-height:4px; background-color:#af86ff; border:none; border-radius:2px; }
    popover#panel #big { font-size:22px; font-weight:700; color:#af86ff; }
    #toast { background-color:#14121b; color:#f7f5ff; border:1px solid #484057; border-radius:16px; padding:13px 28px; font-size:14px; font-weight:600; box-shadow:0 4px 14px rgba(0,0,0,0.45); }
    #ask { background-color:transparent; } #ask box { background-color:transparent; }
    #ask box#askcard { background-color:#14121b; border:1px solid #484057; border-radius:16px; padding:20px 22px 22px 22px; }
    #ask box#asksquare { background-color:#14121b; border:1px solid #484057; padding:20px 22px 22px 22px; }
    #ask label#asktitle { font-size:16px; font-weight:700; color:#f7f5ff; } #ask label#askbody { font-size:13px; color:#bab5c9; }
    #ask button { border:2px solid transparent; border-radius:12px; font-weight:600; color:#f7f5ff; padding:0 8px; }
    #ask button#askyes { background-color:#8556f0; } #ask button#askyes:hover { background-color:#9a72f5; }
    #ask button#askdanger { background-color:#b3364a; } #ask button#askdanger:hover { background-color:#c9465b; }
    #ask button#askno { background-color:#353043; } #ask button#askno:hover { background-color:#514561; }
    #ask button:focus { border-color:#d9d2ea; }
    #toolbar #dotted { border-color:transparent; background-color:transparent; background-image:radial-gradient(circle at 76% 24%, #af86ff 3px, rgba(0,0,0,0) 4px); } #toolbar #dotted:hover { background-color:#3d3654; }
    #toolbar #recording { background-color:#c92a52; border-color:#c92a52; }
    #toolbar #address #count { color:#af86ff; font-weight:700; padding:0 12px 0 4px; }
    filechooser, filechooser box, filechooser scrolledwindow, filechooser viewport, filechooser list, filechooser row, filechooser placessidebar, filechooser treeview.view, filechooser stack, filechooser actionbar, filechooser label, filechooser separator { background-color:#14121b; color:#f8f7ff; background-image:none; border-color:#2a2734; }
    filechooser row:hover { background-color:#2a2438; } filechooser row:hover label, filechooser row:hover box { background-color:transparent; } filechooser row:selected, filechooser row:selected label, filechooser row:selected box, filechooser treeview.view:selected { background-color:#8456f0; } filechooser treeview.view header button { background-color:#1a1921; border-radius:0; }
    #notice { background-color:#14121b; border:1px solid #3d3654; } #notice box, #notice scrolledwindow, #notice viewport { background-color:#14121b; }
    #notice #title { font-size:19px; font-weight:700; } #notice #version { color:#af86ff; font-weight:700; font-size:15px; margin-top:14px; }
    #notice #strong { font-weight:700; font-size:15px; margin-top:6px; } #notice #muted { color:#bab5c9; }
    #notice button { min-width:118px; min-height:34px; border:none; font-weight:700; }
    #notice #primary { background-color:#8556f0; } #notice #secondary { background-color:#353043; }
    decoration { border:1px solid #3d3a49; border-radius:8px; } .maximized decoration { border:none; border-radius:0; }
    #frame { background-color:transparent; } window.csd { border-radius:8px; }
    #main decoration { border:none; } #main.maximized, #main.maximized #titlebar { border-radius:0; }
    #main #titlebar { border-radius:8px 8px 0 0; padding-right:3px; }
    #titlebar #winbtn { min-width:0; min-height:0; padding:0; border:none; border-radius:9px; background:transparent; }
    #titlebar #winbtn:hover { background-color:#3d3654; }
    #drop { background-color:#14121b; border:1px solid #3d3654; border-radius:10px; padding:10px 11px; }
    #drop box, #drop scrolledwindow, #drop viewport, #drop label { background-color:transparent; }
    #drop label { font-size:14px; } #drop #keys { color:#bab5c9; font-size:12px; }
    #drop #item { background:transparent; border:none; border-radius:9px; padding:0 9px; min-height:32px; }
    #drop #item:hover { background-color:#30283e; }
    #drop #zoom button { background-color:#353043; border:none; border-radius:9px; padding:0; min-height:30px; }
    #drop #zoom button:hover { background-color:#3d3654; }
    #drop separator { background-color:#353043; min-height:1px; margin:0 5px; }
    popover#panel button#chosen { background-color:#362e45; border:none; padding:5px 9px; min-height:22px; }
    popover#panel separator { background-color:#302c3e; min-height:1px; }
    #home { background-image:url('file:///usr/share/viewzero/dusk.jpg');background-size:cover;background-position:center; }
    #home box { background-color:transparent; }
    #failed { background-color:#100f16; } #failed box { background-color:transparent; } #headline { font-size:26px; font-weight:600; } #failed #hint { color:#bab4cb; font-size:15px; } #failed #host { color:#af86ff; font-size:13px; }
    #failed #main, #failed #other { min-width:160px; min-height:40px; border:none; border-radius:20px; font-size:15px; font-weight:600; margin-top:12px; } #failed #main { background-color:#8556f0; } #failed #main:hover { background-color:#af86ff; } #failed #other { background-color:#302c3e; } #failed #other:hover { background-color:#4a4260; }
    #clearround { background-color:transparent; } #clearround decoration { box-shadow:none; border:none; background:none; }
    #clear { background-color:#14121b; border:1px solid #484057; padding:20px; } #clearround #clear { border-radius:16px; }
    #clear box, #clear label { background-color:transparent; } #clear #site { font-size:14px; font-weight:600; } #clear #detail { color:#bab5c9; font-size:12px; }
    #clear #ticks { background-color:#242230; border-radius:12px; padding:6px 10px; }
    #clear button { padding:7px 12px; border:none; font-weight:600; } #clear button#soft { background-color:#353043; } #clear button#soft:hover { background-color:#514561; }
    #clear checkbutton { padding:5px 6px; border-radius:9px; background-color:transparent; } #clear checkbutton:hover { background-color:#2a2438; }
    #clear check { background-image:none; background-color:#242230; border:2px solid #6d6879; border-radius:5px; min-width:15px; min-height:15px; margin-right:12px; color:#ffffff; box-shadow:none; }
    #clear check:checked { background-color:#8456f0; border-color:#8456f0; }
    #clear button#main { background-image:none; background-color:#8456f0; border-color:#8456f0; color:#ffffff; }
    #clear button:disabled { background-color:#2a2733; } #clear button:disabled label { color:#7d778b; }
    #find { background-color:#16141c; border:1px solid #484057; border-radius:12px; padding:8px 10px; }
    #find entry { min-height:30px; padding:0 10px; background-color:#101016; border:1px solid #2a2734; border-radius:9px; }
    #find entry:focus { border-color:#af86ff; }
    #find label { background-color:transparent; color:#a39eaf; } #find #none { color:#ff8b9b; }
    #find button { min-width:28px; min-height:28px; padding:0; border:none; border-radius:8px; background-image:none; background-color:transparent; box-shadow:none; }
    #find button:hover { background-color:#353043; } #find button label { color:#e4dff0; } #find button:disabled label { color:#5d576b; }
    * { font-family: "Segoe UI","Open Sans","Noto Sans",sans-serif; font-size:13px; }
    #titlebar scrolledwindow, #titlebar viewport { background:none; border:none; } #titlebar undershoot, #titlebar overshoot { background:none; }
    #titlebar #tab, #titlebar #front { min-height:32px; margin:0; }
    #titlebar #front { background-image:linear-gradient(#af86ff,#af86ff); background-size:32px 3px; background-position:center bottom; background-repeat:no-repeat; border:none; }
    #toolbar #address { background-color:#101016; border:1px solid #2a2734; border-radius:14px; min-height:34px; }
    #toolbar #address entry { background:transparent; border:none; }
    #titlebar { min-height:42px; padding:0 6px; } #titlebar button { min-height:22px; min-width:22px; padding:3px 6px; margin-top:0; margin-bottom:0; }
    #toolbar { padding:0 6px; min-height:44px; } #toolbar button { min-height:24px; padding:4px 8px; } #toolbar #address { min-height:34px; margin:4px 0; } #toolbar entry { min-height:30px; padding-top:0; padding-bottom:0; }
    #marks { background-color:#1a1921; padding:0 6px 4px 6px; } #marks box, #marks scrolledwindow, #marks viewport { background-color:transparent; border:none; } #marks button { padding:2px 8px; min-height:24px; font-weight:500; } #marks undershoot, #marks overshoot { background:none; }
    #clock { font-size:60px; font-weight:600; margin:-6px 0; }
    #home #pill { background-color:#191821; border:1px solid #6a5e86; border-radius:17px; padding:0 9px 0 16px; }
    #pill entry { background:transparent; border:none; font-size:15px; }
    #go { background-color:#8556f0; border:none; border-radius:12px; }
    #tile { border-radius:15px; border:none; background-color:rgba(26,20,43,0.76); padding:0; }
    #name { font-weight:600; text-shadow:0 1px #160d25; }
    #custom { border-radius:18px; border:none; background-color:rgba(19,22,31,0.85); padding:8px 18px; margin-right:19px; font-weight:600; }
    menu {background-color:#1a1921;border:1px solid #3d3654;padding:4px;} menuitem {color:white;padding:5px 8px;}
    menuitem:hover {background-color:#3d3654;} menuitem:disabled,menuitem:disabled label {color:#8a8599;}
    dialog, messagedialog { background-color:#14121b; }
    dialog headerbar, messagedialog headerbar { background-image:none; background-color:#1a1921; color:#f8f7ff; border:none; box-shadow:none; }
    dialog headerbar box, dialog headerbar label { background-color:transparent; }
    dialog decoration, messagedialog decoration { background-color:#1a1921; }"#);
        let data = wallpaper(c(&format!("{}\n{}", data.to_string_lossy(), tabs::style())));
        gtk_css_provider_load_from_data(css, data.as_ptr(), -1, NIL);
        panels::keep_style(css, data.to_str().unwrap_or_default());
        gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), css, 600);
        let win = gtk_window_new(0);
        WIN.set(win);
        gtk_widget_set_name(win, c"main".as_ptr());
        // The same size as the Windows window before display scaling.
        gtk_window_set_default_size(win, 1140, 716);
        on(win, "delete-event", close as P, 0);
        on(win, "key-press-event", key as P, 0);
        let root = gtk_box_new(1, 0);
        gtk_widget_set_name(root, c"frame".as_ptr());
        BOX.set(root);
        // The Vault page lies over the web pages.
        let layer = gtk_overlay_new();
        vault::page::LAYER.set(layer);
        draw_outline(layer, false);
        gtk_container_add(layer, root);
        gtk_container_add(win, layer);
        let tabs = gtk_header_bar_new();
        gtk_widget_set_name(tabs, c"titlebar".as_ptr());
        gtk_header_bar_set_show_close_button(tabs, 0);
        g_object_set(tabs, c"spacing".as_ptr(), 1i32, NIL);
        window_buttons(tabs);
        persons::label(tabs);
        gtk_header_bar_set_decoration_layout(tabs, c":minimize,maximize,close".as_ptr());
        let strip = gtk_box_new(0, 3);
        gtk_widget_set_halign(strip, 1);
        TABS.set(strip);
        // An empty title keeps the strip at the left edge.
        gtk_header_bar_set_custom_title(tabs, gtk_box_new(0, 0));
        // Many tabs never make the window wider than the screen.
        gtk_header_bar_pack_start(tabs, self::tabs::hold(tabs, strip));
        draw_outline(tabs, true);
        gtk_window_set_titlebar(win, tabs);
        let bar = gtk_box_new(0, 5);
        gtk_widget_set_name(bar, c"toolbar".as_ptr());
        gtk_box_pack_start(root, bar, 0, 0, 0);
        for (i, (icon, tip)) in [
            ("back", "Back"),
            ("forward", "Forward"),
            ("reload", "Reload"),
            ("home", "Home"),
        ]
        .iter()
        .enumerate()
        {
            let w = icon_button(icon, tip);
            on(w, "clicked", click as P, i);
            gtk_box_pack_start(bar, w, 0, 0, 0);
        }
        let edit = gtk_entry_new();
        EDIT.set(edit);
        gtk_entry_set_placeholder_text(edit, c"Search Google or enter an address".as_ptr());
        gtk_entry_set_icon_from_icon_name(edit, 0, c"edit-find-symbolic".as_ptr());
        suggest::attach(edit);
        on(edit, "activate", enter as P, 0);
        let address = gtk_box_new(0, 0);
        gtk_widget_set_name(address, c"address".as_ptr());
        ask::ADDRESS.set(address);
        sites::button(address);
        gtk_box_pack_start(address, edit, 1, 1, 0);
        extra::address_buttons(address);
        let shield = icon_button("shield", "Shield");
        on(shield, "clicked", shield::panel as P, 0);
        gtk_box_pack_start(address, shield, 0, 0, 0);
        let count = gtk_label_new(c"0".as_ptr());
        gtk_widget_set_name(count, c"count".as_ptr());
        shield::COUNT.set(count);
        gtk_box_pack_start(address, count, 0, 0, 0);
        gtk_box_pack_start(bar, address, 1, 1, 8);
        tools::attach(layer, address);
        let more = gtk_button_new();
        gtk_widget_set_name(more, c"flat".as_ptr());
        gtk_button_set_image(more, art::icon("menu"));
        menu::attach(more);
        let puzzle = icon_button("puzzle", "Extensions");
        on(puzzle, "clicked", menu::extensions as P, 0);
        menu::PUZZLE.set(puzzle);
        gtk_box_pack_start(bar, puzzle, 0, 0, 0);
        extra::toolbar(tabs, bar);
        for (icon, tip, n) in [("download", "Downloads", 1), ("lock", "Vault", 2)] {
            let w = icon_button(icon, tip);
            if n == 1 {
                downloads::BUTTON.set(w);
                on(w, "clicked", show_downloads as P, 0);
            } else {
                vault::logins::BUTTON.set(w);
                on(w, "clicked", vault::page::toggle as P, n);
            }
            gtk_box_pack_start(bar, w, 0, 0, 0);
        }
        gtk_box_pack_start(bar, more, 0, 0, 0);
        marks::attach(root);
        // Below the bars: the vertical tabs, then the pages.
        let middle = gtk_box_new(0, 0);
        gtk_widget_set_name(middle, c"frame".as_ptr());
        gtk_box_pack_start(root, middle, 1, 1, 0);
        let side = gtk_box_new(1, 4);
        gtk_widget_set_name(side, c"side".as_ptr());
        gtk_widget_set_size_request(side, 220, -1);
        SIDE.set(side);
        gtk_box_pack_start(middle, side, 0, 0, 0);
        let root = gtk_box_new(1, 0);
        gtk_widget_set_name(root, c"frame".as_ptr());
        BOX.set(root);
        gtk_box_pack_start(middle, root, 1, 1, 0);
        let home = gtk_box_new(1, 0);
        HOME.set(home);
        gtk_widget_set_name(home, c"home".as_ptr());
        gtk_box_pack_start(root, home, 1, 1, 0);
        let group = gtk_box_new(1, 12);
        gtk_widget_set_name(group, c"links".as_ptr());
        gtk_widget_set_valign(group, 1);
        gtk_widget_set_halign(group, 3);
        LAUNCH.set(group);
        gtk_box_pack_start(home, group, 1, 1, 0);
        extra::error_mark(group);
        let mark = gtk_label_new(c"ViewZero".as_ptr());
        STATUS.set(mark);
        gtk_widget_set_name(mark, c"mark".as_ptr());
        gtk_box_pack_start(group, mark, 0, 0, 0);
        extra::error_page(group);
        let launch = gtk_box_new(1, 0);
        LINKBAR.set(launch);
        gtk_box_pack_start(group, launch, 0, 0, 0);
        let time = gtk_label_new(c"".as_ptr());
        gtk_widget_set_name(time, c"clock".as_ptr());
        gtk_widget_set_size_request(time, -1, 72);
        let date = gtk_label_new(c"".as_ptr());
        gtk_widget_set_size_request(date, -1, 26);
        CLOCK.set([time, date]);
        gtk_box_pack_start(launch, time, 0, 0, 0);
        gtk_box_pack_start(launch, date, 0, 0, 0);
        clock(NIL);
        g_timeout_add_seconds(1, clock, NIL);
        let pill = gtk_box_new(0, 16);
        gtk_widget_set_name(pill, c"pill".as_ptr());
        gtk_widget_set_size_request(pill, 536, 56);
        gtk_widget_set_halign(pill, 3);
        let g = art::google();
        gtk_box_pack_start(pill, g, 0, 0, 4);
        let search = gtk_entry_new();
        gtk_widget_set_name(search, c"search".as_ptr());
        gtk_entry_set_has_frame(search, 0);
        gtk_entry_set_placeholder_text(search, c"Search Google or type a URL".as_ptr());
        suggest::attach(search);
        on(search, "activate", enter as P, 0);
        gtk_box_pack_start(pill, search, 1, 1, 0);
        let button = gtk_button_new();
        gtk_widget_set_name(button, c"go".as_ptr());
        gtk_button_set_image(button, art::arrow());
        gtk_widget_set_size_request(button, 39, 38);
        gtk_widget_set_valign(button, 3);
        on(button, "clicked", go as P, search as usize);
        gtk_box_pack_start(pill, button, 0, 0, 0);
        gtk_box_pack_start(launch, pill, 0, 0, 10);
        let links = gtk_box_new(0, 1);
        gtk_box_set_homogeneous(links, 1);
        gtk_widget_set_halign(links, 3);
        gtk_box_pack_start(launch, links, 0, 0, 16);
        panels::TILES.set(links);
        for (i, (label, _)) in LINKS.iter().enumerate() {
            let tile = gtk_box_new(1, 6);
            gtk_widget_set_size_request(tile, 88, -1);
            let w = gtk_button_new();
            gtk_widget_set_name(w, c"tile".as_ptr());
            gtk_button_set_image(w, art::site(i));
            gtk_widget_set_size_request(w, 48, 48);
            gtk_widget_set_halign(w, 3);
            on(w, "clicked", click as P, i + 8);
            gtk_box_pack_start(tile, w, 0, 0, 0);
            let name = gtk_label_new(c(label).as_ptr());
            gtk_widget_set_name(name, c"name".as_ptr());
            gtk_box_pack_start(tile, name, 0, 0, 0);
            gtk_box_pack_start(links, tile, 0, 0, 0);
        }
        let custom = gtk_button_new_with_label(c"Customize".as_ptr());
        gtk_button_set_image(custom, art::image(18, 18, r##"<path d="M15 9v6H3V4h6M7 11l1-3 7-6 2 2-7 6z" fill="none" stroke="#f8f7ff" stroke-width="1.2" stroke-linejoin="round"/>"##));
        g_object_set(custom, c"always-show-image".as_ptr(), 1i32, NIL);
        gtk_widget_set_name(custom, c"custom".as_ptr());
        gtk_widget_set_halign(custom, 2);
        on(custom, "clicked", customize as P, 0);
        gtk_box_pack_end(home, custom, 0, 0, 18);
        CUSTOM.set(custom);
        on(win, "configure-event", place as P, 0);
        // ViewZero opens maximized, as on Windows since 0.5.3.
        gtk_window_maximize(win);
        gtk_widget_show_all(win);
        panels::apply();
        // Data that should have gone on exit goes before the tabs are read.
        files::begin();
        vault::logins::begin();
        if files::locked() {
            extra::alert("History and bookmarks stay closed\n\nThey are encrypted, and the keyring of this system did not give the key to ViewZero. Nothing is lost. Unlock the keyring, then start ViewZero again.");
        }
        clear::begin();
        dispatch(Event::Start);
        RESTORED.set(true);
        single::listen();
        if std::env::var_os("VIEWZERO_TIMED").is_some() {
            std::env::remove_var("VIEWZERO_TIMED");
            g_timeout_add_seconds(900, time_up, NIL);
        }
        g_timeout_add_seconds(1, update::poll, NIL);
        g_timeout_add_seconds(20, vault::page::watch_idle, NIL);
        g_timeout_add_seconds(1, update::whats_new, NIL);
        if vault::page::pref("app_updates", true) {
            update::check(false);
        }
        vault::page::name_profile();
        ext::check();
        if let Some(Err(name)) = asked() {
            g_idle_add(cannot_show, Box::into_raw(Box::new(name)).cast());
        }
        gtk_main();
        extra::quitting();
        ext::run::save_now();
        shutdown();
        crate::grab::shutdown();
        clear::leaving();
        gtk_widget_destroy(win);
        safe::end();
    }
}
