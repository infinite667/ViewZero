// Page tools for Linux: permissions, popups, the right-click menu, errors, full screen,
// screenshots and recording. Everything runs on the GTK thread.
use super::*;
use crate::rules::{self, Guard, Openers, Step};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
};

#[repr(C)]
struct GError {
    domain: u32,
    code: i32,
    message: Str,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_fullscreen(w: P);
    fn gtk_window_unfullscreen(w: P);
    fn gtk_widget_show(p: P);
    fn gtk_scrolled_window_new(h: P, v: P) -> P;
    fn gtk_text_view_new() -> P;
    fn gtk_text_view_get_buffer(v: P) -> P;
    fn gtk_text_view_set_editable(v: P, on: i32);
    fn gtk_text_view_set_monospace(v: P, on: i32);
    fn gtk_text_buffer_set_text(b: P, s: Str, n: i32);
    fn gtk_widget_get_allocated_width(p: P) -> i32;
    fn gtk_widget_get_allocated_height(p: P) -> i32;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(p: P) -> P;
    fn g_object_set(p: P, name: Str, ...);
    fn g_signal_emit_by_name(p: P, name: Str, ...);
    fn g_type_check_instance_is_a(p: P, kind: usize) -> i32;
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_simple_action_new(name: Str, kind: P) -> P;
    fn g_resolver_error_quark() -> u32;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_free(p: P);
    fn g_error_free(p: P);
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_timeout_add_seconds(s: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_get_user_data_dir() -> Str;
    fn g_get_home_dir() -> Str;
    fn g_get_user_special_dir(kind: i32) -> Str;
    fn g_date_time_new_now_local() -> P;
    fn g_date_time_format(t: P, format: Str) -> *mut c_char;
    fn g_date_time_unref(t: P);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_image_surface_create(format: i32, w: i32, h: i32) -> P;
    fn cairo_image_surface_get_data(s: P) -> *mut u8;
    fn cairo_image_surface_get_stride(s: P) -> i32;
    fn cairo_image_surface_get_width(s: P) -> i32;
    fn cairo_image_surface_get_height(s: P) -> i32;
    fn cairo_surface_write_to_png(s: P, file: Str) -> i32;
    fn cairo_surface_flush(s: P);
    fn cairo_surface_destroy(s: P);
    fn cairo_create(s: P) -> P;
    fn cairo_destroy(c: P);
    fn cairo_paint(c: P);
    fn cairo_scale(c: P, x: f64, y: f64);
    fn cairo_translate(c: P, x: f64, y: f64);
    fn cairo_set_source_surface(c: P, s: P, x: f64, y: f64);
}
#[link(name = "gstreamer-1.0")]
extern "C" {
    fn gst_init_check(argc: P, argv: P, error: P) -> i32;
    fn gst_element_factory_find(name: Str) -> P;
    fn gst_object_unref(p: P);
    fn gst_parse_launch(s: Str, error: *mut *mut GError) -> P;
    fn gst_bin_get_by_name(bin: P, name: Str) -> P;
    fn gst_element_set_state(p: P, state: i32) -> i32;
    fn gst_element_get_bus(p: P) -> P;
    fn gst_bus_timed_pop_filtered(bus: P, wait: u64, kinds: u32) -> P;
    fn gst_message_get_structure(m: P) -> P;
    fn gst_mini_object_unref(p: P);
    fn gst_buffer_new_allocate(a: P, size: usize, params: P) -> P;
    fn gst_buffer_fill(b: P, at: usize, from: *const u8, size: usize) -> usize;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_view_new_with_related_view(w: P) -> P;
    fn webkit_web_view_get_settings(w: P) -> P;
    fn webkit_settings_set_enable_developer_extras(s: P, on: i32);
    fn webkit_settings_set_enable_media_stream(s: P, on: i32);
    fn webkit_web_view_get_title(w: P) -> Str;
    fn webkit_web_view_can_go_back(w: P) -> i32;
    fn webkit_web_view_stop_loading(w: P);
    fn webkit_web_view_is_playing_audio(w: P) -> i32;
    fn webkit_web_view_get_inspector(w: P) -> P;
    fn webkit_web_inspector_show(i: P);
    fn webkit_web_view_get_main_resource(w: P) -> P;
    fn webkit_web_resource_get_data(r: P, cancel: P, cb: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_web_resource_get_data_finish(r: P, res: P, n: *mut usize, e: *mut *mut GError) -> *mut u8;
    fn webkit_web_view_get_snapshot(
        w: P,
        region: i32,
        options: i32,
        cancel: P,
        cb: unsafe extern "C" fn(P, P, P),
        data: P,
    );
    fn webkit_web_view_get_snapshot_finish(w: P, res: P, e: *mut *mut GError) -> P;
    fn webkit_context_menu_append(m: P, item: P);
    fn webkit_context_menu_item_new_from_gaction(action: P, label: Str, target: P) -> P;
    fn webkit_context_menu_item_new_separator() -> P;
    fn webkit_navigation_action_is_user_gesture(a: P) -> i32;
    fn webkit_policy_error_quark() -> u32;
    fn webkit_network_error_quark() -> u32;
    fn webkit_permission_request_allow(p: P);
    fn webkit_geolocation_permission_request_get_type() -> usize;
    fn webkit_user_media_permission_request_get_type() -> usize;
    fn webkit_user_media_permission_is_for_audio_device(p: P) -> i32;
    fn webkit_user_media_permission_is_for_video_device(p: P) -> i32;
}

const FPS: u32 = 15;
const IDLE_MINUTES: u64 = 30;

pub struct Popup {
    pub url: String,
    view: P,
}
struct Recorder {
    line: P,
    source: P,
    path: PathBuf,
    size: (i32, i32),
    waiting: bool,
}
thread_local! {
    pub static GUARD: RefCell<Guard> = RefCell::default();
    pub static OPENERS: RefCell<Openers> = RefCell::default();
    static POPUPS: RefCell<Vec<(u64, P)>> = const { RefCell::new(vec![]) };
    static ANSWERS: RefCell<HashMap<(String, String), bool>> = RefCell::default();
    static ASKING: RefCell<Vec<(P, P, String)>> = const { RefCell::new(vec![]) };
    // Pages the person typed in. They are never unloaded.
    static TYPED: RefCell<HashSet<usize>> = RefCell::default();
    static CURRENT: Cell<P> = const { Cell::new(NIL) };
    static CURRENT_ID: Cell<u64> = const { Cell::new(0) };
    static BARS: Cell<[P; 2]> = const { Cell::new([NIL; 2]) };
    static BUTTONS: Cell<[P; 3]> = const { Cell::new([NIL; 3]) };
    static HINT: Cell<P> = const { Cell::new(NIL) };
    static RECORD: Cell<P> = const { Cell::new(NIL) };
    static FULL: Cell<bool> = const { Cell::new(false) };
    static ERROR: Cell<Option<&'static str>> = const { Cell::new(None) };
    static ADDRESS: RefCell<String> = RefCell::default();
    static JOB: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}
pub unsafe fn alert(s: &str) {
    let d = gtk_message_dialog_new(WIN.get(), 3, 0, 1, c("%s").as_ptr(), c(s).as_ptr());
    gtk_dialog_run(d);
    gtk_widget_destroy(d);
}
fn page() -> P {
    CURRENT.get()
}

// ---- Popups
pub fn popup(id: u64, p: Popup) {
    POPUPS.with_borrow_mut(|q| q.push((id, p.view)));
}
pub fn take_popup(id: u64) -> Option<P> {
    POPUPS.with_borrow_mut(|q| {
        q.iter()
            .position(|(n, _)| *n == id)
            .map(|i| q.swap_remove(i).1)
    })
}
unsafe extern "C" fn open_popup(w: P, action: P, _: P) -> P {
    let url = string(webkit_uri_request_get_uri(webkit_navigation_action_get_request(action)));
    let blank = url.is_empty() || url == "about:blank";
    if webkit_navigation_action_is_user_gesture(action) == 0 || !(allowed(&url) || blank) {
        return NIL;
    }
    // A related view keeps the link to the page that opened it. Sign-in windows need it.
    let view = webkit_web_view_new_with_related_view(w);
    let from = string(webkit_web_view_get_uri(w));
    OPENERS.with_borrow_mut(|o| o.opened(w as usize, from));
    dispatch(Event::Popup(Popup { url, view }));
    view
}
unsafe extern "C" fn closed(_: P, id: P) {
    dispatch(Event::CloseId(id as u64));
}

// ---- Loading and errors
// Returns true when this navigation must stop because another one replaces it.
pub unsafe fn redirect(w: P, id: u64, url: &str) -> bool {
    if !allowed(url) {
        return false;
    }
    if OPENERS.with_borrow(|o| o.advert(w as usize, false, url)) {
        webkit_web_view_stop_loading(w);
        return true;
    }
    match GUARD.with_borrow_mut(|g| g.check(id, url)) {
        Step::Load => false,
        Step::Replace(secure) => {
            webkit_web_view_load_uri(w, c(&secure).as_ptr());
            true
        }
        Step::Warn => {
            webkit_web_view_stop_loading(w);
            dispatch(Event::Broken(id, Some((rules::INSECURE, url.into()))));
            true
        }
    }
}
unsafe extern "C" fn loading(w: P, stage: i32, id: P) {
    if stage == 0 {
        TYPED.with_borrow_mut(|t| t.remove(&(w as usize)));
        dispatch(Event::Broken(id as u64, None));
        let url = string(webkit_web_view_get_uri(w));
        if allowed(&url) {
            dispatch(Event::Source(id as u64, url));
        }
    }
    // Stages 0 and 1 are "started" and "redirected". Only the page itself reports them,
    // so a frame inside the page can never replace the page.
    if stage < 2 {
        let url = string(webkit_web_view_get_uri(w));
        redirect(w, id as u64, &url);
    }
}
fn broken(id: u64, url: String, text: &'static str) {
    let page = match GUARD.with_borrow_mut(|g| g.failed(id)) {
        Some(plain) => (rules::INSECURE, plain),
        None => (text, url),
    };
    dispatch(Event::Broken(id, Some(page)));
}
unsafe extern "C" fn failed(_: P, _: i32, uri: Str, error: *const GError, id: P) -> i32 {
    let e = &*error;
    // Stopped on purpose: by the person, a download, or ViewZero itself.
    let stopped = e.domain == webkit_policy_error_quark() && e.code != 199
        || e.domain == webkit_network_error_quark() && e.code == 302;
    if !stopped {
        let text = if e.domain == g_resolver_error_quark() {
            rules::NOT_FOUND
        } else {
            rules::FAILED
        };
        broken(id as u64, string(uri), text);
    }
    1
}
unsafe extern "C" fn untrusted(_: P, uri: Str, _: P, _: u32, id: P) -> i32 {
    broken(id as u64, string(uri), rules::UNTRUSTED);
    1
}
unsafe extern "C" fn crashed(_: P, _: i32, id: P) {
    dispatch(Event::Crashed(id as u64));
}
unsafe extern "C" fn titled(w: P, _: P, id: P) {
    dispatch(Event::Title(id as u64, string(webkit_web_view_get_title(w))));
    dispatch(Event::Refresh);
}
unsafe extern "C" fn typed(w: P, _: P, _: P) -> i32 {
    TYPED.with_borrow_mut(|t| t.insert(w as usize));
    0
}
pub fn forget(w: P) {
    OPENERS.with_borrow_mut(|o| o.clear(w as usize));
    TYPED.with_borrow_mut(|t| t.remove(&(w as usize)));
    if CURRENT.get() == w {
        CURRENT.set(NIL);
    }
}
pub unsafe fn idle(w: P) -> bool {
    webkit_web_view_is_playing_audio(w) == 0
        && !TYPED.with_borrow(|t| t.contains(&(w as usize)))
}
unsafe extern "C" fn sweep(_: P) -> i32 {
    dispatch(Event::Sweep(std::time::Duration::from_secs(IDLE_MINUTES * 60)));
    1
}
unsafe extern "C" fn choose(_: P, data: P) {
    let url = ADDRESS.with_borrow(|a| a.clone());
    match data as usize {
        0 => command(Reload),
        1 => {
            if ERROR.get() == Some(rules::INSECURE) && allowed(&url) && !page().is_null() {
                GUARD.with_borrow_mut(|g| g.accept(&url));
                webkit_web_view_load_uri(page(), c(&url).as_ptr());
            }
        }
        _ => {
            // The page that was open before is still in the view.
            let before = if page().is_null() {
                String::new()
            } else {
                string(webkit_web_view_get_uri(page()))
            };
            let host = rules::hostname(&url);
            if allowed(&before) && rules::hostname(&before) != host {
                dispatch(Event::Restore(CURRENT_ID.get(), before));
            } else if !page().is_null() && webkit_web_view_can_go_back(page()) != 0 {
                command(Back);
            } else {
                command(Home);
            }
        }
    }
}

// ---- Permissions
unsafe extern "C" fn permission(w: P, r: P, _: P) -> i32 {
    let mut what = vec![];
    if g_type_check_instance_is_a(r, webkit_geolocation_permission_request_get_type()) != 0 {
        what.push("know your location");
    }
    if g_type_check_instance_is_a(r, webkit_user_media_permission_request_get_type()) != 0 {
        if webkit_user_media_permission_is_for_video_device(r) != 0 {
            what.push("use your camera");
        }
        if webkit_user_media_permission_is_for_audio_device(r) != 0 {
            what.push("use your microphone");
        }
    }
    if what.is_empty() || w != page() {
        webkit_permission_request_deny(r);
        return 1;
    }
    // Ask outside this callback, because a dialog runs its own event loop.
    ASKING.with_borrow_mut(|q| q.push((g_object_ref(r), g_object_ref(w), what.join(" and "))));
    g_idle_add(ask, NIL);
    1
}
unsafe extern "C" fn ask(_: P) -> i32 {
    for (request, w, what) in ASKING.take() {
        let allow = w == page()
            && rules::origin(&string(webkit_web_view_get_uri(w))).is_some_and(|site| {
                let key = (site.clone(), what.clone());
                let known = ANSWERS.with_borrow(|a| a.get(&key).copied());
                known.unwrap_or_else(|| {
                    let yes = confirm(&format!("Allow {site} to {what}?\n\nViewZero remembers your answer until this window closes."));
                    ANSWERS.with_borrow_mut(|a| a.insert(key, yes));
                    yes
                })
            });
        if allow {
            webkit_permission_request_allow(request);
        } else {
            webkit_permission_request_deny(request);
        }
        g_object_unref(request);
        g_object_unref(w);
    }
    0
}

// ---- Right-click menu
const TOOLS: [&str; 5] = [
    "Bookmark this page",
    "Take screenshot",
    "Record this page",
    "View page source",
    "Open developer tools and console",
];
unsafe extern "C" fn context_menu(_: P, menu: P, _: P, _: P, _: P) -> i32 {
    webkit_context_menu_append(menu, webkit_context_menu_item_new_separator());
    let saved = ADDRESS.with_borrow(|a| rules::bookmarks(&bookmark_file()).contains(a));
    for (i, label) in TOOLS.iter().enumerate() {
        let label = match i {
            0 if private() => continue,
            0 if saved => "Remove bookmark",
            2 if JOB.with_borrow(|j| j.is_some()) => "Stop recording",
            _ => label,
        };
        let action = g_simple_action_new(c(&format!("viewzero-{i}")).as_ptr(), NIL);
        on(action, "activate", picked as P, i);
        webkit_context_menu_append(
            menu,
            webkit_context_menu_item_new_from_gaction(action, c(label).as_ptr(), NIL),
        );
        g_object_unref(action);
    }
    0
}
unsafe extern "C" fn picked(_: P, _: P, i: P) {
    tool(i as usize)
}
unsafe extern "C" fn pressed(_: P, i: P) {
    tool(i as usize)
}
pub unsafe fn tool(i: usize) {
    if i == 5 {
        full(!FULL.get());
        return;
    }
    let w = page();
    if w.is_null() {
        alert("Open a page first.");
        return;
    }
    match i {
        0 => {
            let url = ADDRESS.with_borrow(|a| a.clone());
            if !private() && allowed(&url) && rules::bookmark(&bookmark_file(), &url).is_err() {
                alert("The bookmark could not be saved.");
            }
            MARKS_DIRTY.set(true);
            dispatch(Event::Refresh);
        }
        1 => webkit_web_view_get_snapshot(w, 0, 0, NIL, shot, NIL),
        2 => record(),
        3 => {
            let r = webkit_web_view_get_main_resource(w);
            if !r.is_null() {
                webkit_web_resource_get_data(r, NIL, source_ready, NIL);
            }
        }
        _ => webkit_web_inspector_show(webkit_web_view_get_inspector(w)),
    }
}
unsafe extern "C" fn source_ready(r: P, res: P, _: P) {
    let (mut n, mut e) = (0, null_mut());
    let data = webkit_web_resource_get_data_finish(r, res, &mut n, &mut e);
    if data.is_null() {
        if !e.is_null() {
            g_error_free(e.cast());
        }
        alert("The page source is not available.");
        return;
    }
    // GTK text must be valid UTF-8 without zero bytes.
    let text = String::from_utf8_lossy(std::slice::from_raw_parts(data, n)).replace('\0', "");
    g_free(data.cast());
    let win = gtk_window_new(0);
    gtk_window_set_title(win, c"Page source".as_ptr());
    gtk_window_set_default_size(win, 900, 640);
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    let view = gtk_text_view_new();
    gtk_text_view_set_editable(view, 0);
    gtk_text_view_set_monospace(view, 1);
    gtk_text_buffer_set_text(gtk_text_view_get_buffer(view), text.as_ptr().cast(), text.len() as i32);
    gtk_container_add(scroll, view);
    gtk_container_add(win, scroll);
    gtk_widget_show_all(win);
}

// ---- Bookmarks
thread_local! {
    static MARKS: Cell<P> = const { Cell::new(NIL) };
    static MARKS_DIRTY: Cell<bool> = const { Cell::new(true) };
    static MARKS_BUSY: Cell<bool> = const { Cell::new(false) };
}
fn bookmark_file() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/bookmarks.txt")
}
unsafe fn show_bookmarks() {
    if !MARKS_DIRTY.replace(false) {
        return;
    }
    MARKS_BUSY.set(true);
    gtk_combo_box_text_remove_all(MARKS.get());
    gtk_combo_box_text_append_text(MARKS.get(), c"Bookmarks".as_ptr());
    for url in rules::bookmarks(&bookmark_file()) {
        let short: String = url.chars().take(48).collect();
        gtk_combo_box_text_append_text(MARKS.get(), c(&short).as_ptr());
    }
    gtk_combo_box_set_active(MARKS.get(), 0);
    MARKS_BUSY.set(false);
}
unsafe extern "C" fn open_bookmark(w: P, _: P) {
    let n = gtk_combo_box_get_active(w);
    if n < 1 || MARKS_BUSY.get() {
        return;
    }
    MARKS_BUSY.set(true);
    gtk_combo_box_set_active(w, 0);
    MARKS_BUSY.set(false);
    if let Some(url) = rules::bookmarks(&bookmark_file()).get(n as usize - 1) {
        dispatch(Event::Input(url.clone()));
    }
}

// ---- Full screen
unsafe fn bars(show: bool) {
    for bar in BARS.get() {
        gtk_widget_set_visible(bar, show as i32);
    }
}
unsafe fn full(on: bool) {
    if on && page().is_null() {
        return;
    }
    FULL.set(on);
    bars(!on);
    if on {
        gtk_window_fullscreen(WIN.get());
    } else {
        gtk_window_unfullscreen(WIN.get());
    }
}
// WebKit resizes the window itself when a page asks. Only the bars are left to hide.
unsafe extern "C" fn page_full(_: P, on: P) -> i32 {
    bars(on.is_null() && !FULL.get());
    0
}

// ---- Screenshots and recording
// Pictures/ViewZero and Videos/ViewZero, in whatever folders this person's system uses.
unsafe fn media_file(video: bool) -> Option<PathBuf> {
    let known = string(g_get_user_special_dir(if video { 7 } else { 4 }));
    let folder = if known.is_empty() {
        PathBuf::from(string(g_get_home_dir())).join(if video { "Videos" } else { "Pictures" })
    } else {
        PathBuf::from(known)
    }
    .join("ViewZero");
    std::fs::create_dir_all(&folder).ok()?;
    let t = g_date_time_new_now_local();
    if t.is_null() {
        return None;
    }
    let s = g_date_time_format(t, c"%Y-%m-%d %H-%M-%S".as_ptr());
    g_date_time_unref(t);
    let stamp = string(s);
    g_free(s.cast());
    Some(rules::unique(folder, &stamp, if video { "mp4" } else { "png" }))
}
unsafe fn snapshot(w: P, res: P) -> Option<P> {
    let mut e = null_mut();
    let s = webkit_web_view_get_snapshot_finish(w, res, &mut e);
    if !e.is_null() {
        g_error_free(e.cast());
    }
    (!s.is_null()).then_some(s)
}
unsafe extern "C" fn shot(w: P, res: P, _: P) {
    let saved = snapshot(w, res).and_then(|s| {
        let path = media_file(false);
        let ok = path.as_ref().is_some_and(|p| {
            cairo_surface_write_to_png(s, c(&p.to_string_lossy()).as_ptr()) == 0
        });
        cairo_surface_destroy(s);
        path.filter(|_| ok)
    });
    match saved {
        Some(p) => alert(&format!("Screenshot saved:\n{}", p.display())),
        None => alert("Could not save the screenshot."),
    }
}
fn encoder() -> Option<&'static str> {
    [
        ("x264enc", "x264enc speed-preset=veryfast tune=zerolatency bitrate=4000 key-int-max=60"),
        ("openh264enc", "openh264enc bitrate=4000000"),
        ("vah264enc", "vah264enc"),
    ]
    .into_iter()
    .find(|(name, _)| unsafe {
        let f = gst_element_factory_find(c(name).as_ptr());
        if !f.is_null() {
            gst_object_unref(f);
        }
        !f.is_null()
    })
    .map(|(_, line)| line)
}
unsafe fn record() {
    if JOB.with_borrow(|j| j.is_some()) {
        finish();
        return;
    }
    if gst_init_check(NIL, NIL, NIL) == 0 {
        alert("GStreamer could not start, so recording is not available.");
        return;
    }
    let Some(encoder) = encoder() else {
        alert("Recording needs an H.264 encoder. Install the package gstreamer1.0-plugins-ugly, then try again.");
        return;
    };
    let Some(path) = media_file(true) else {
        alert("Could not create the ViewZero folder in Videos.");
        return;
    };
    // H.264 needs even sizes.
    let w = gtk_widget_get_allocated_width(page()).clamp(128, 1920) & !1;
    let h = gtk_widget_get_allocated_height(page()).clamp(128, 1200) & !1;
    let line = format!("appsrc name=source is-live=true do-timestamp=true format=time caps=video/x-raw,format=BGRx,width={w},height={h},framerate={FPS}/1 ! queue ! videoconvert ! video/x-raw,format=I420 ! {encoder} ! h264parse ! mp4mux ! filesink name=file");
    let mut e = null_mut();
    let line = gst_parse_launch(c(&line).as_ptr(), &mut e);
    if !e.is_null() {
        g_error_free(e.cast());
        if !line.is_null() {
            gst_object_unref(line);
        }
        alert("Recording could not start. Install gstreamer1.0-plugins-base and gstreamer1.0-plugins-good, then try again.");
        return;
    }
    let file = gst_bin_get_by_name(line, c"file".as_ptr());
    g_object_set(
        file,
        c"location".as_ptr(),
        c(&path.to_string_lossy()).as_ptr(),
        NIL,
    );
    gst_object_unref(file);
    let source = gst_bin_get_by_name(line, c"source".as_ptr());
    if gst_element_set_state(line, 4) == 0 {
        gst_object_unref(source);
        gst_object_unref(line);
        alert("Recording could not start.");
        return;
    }
    JOB.set(Some(Recorder {
        line,
        source,
        path,
        size: (w, h),
        waiting: false,
    }));
    gtk_button_set_label(RECORD.get(), c"Stop recording".as_ptr());
    g_timeout_add(1000 / FPS, tick, NIL);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_button_set_label(b: P, s: Str);
}
unsafe extern "C" fn tick(_: P) -> i32 {
    let w = page();
    let ready = JOB.with_borrow_mut(|j| {
        j.as_mut().map(|r| {
            let free = !r.waiting && !w.is_null();
            r.waiting |= free;
            free
        })
    });
    match ready {
        None => 0,
        Some(false) => 1,
        Some(true) => {
            webkit_web_view_get_snapshot(w, 0, 0, NIL, frame, NIL);
            1
        }
    }
}
unsafe extern "C" fn frame(w: P, res: P, _: P) {
    let picture = snapshot(w, res);
    JOB.with_borrow_mut(|j| {
        let Some(r) = j.as_mut() else { return };
        r.waiting = false;
        let Some(s) = picture else { return };
        // Scale into the size the file started with, so resizing the window is safe.
        let (iw, ih) = (
            cairo_image_surface_get_width(s).max(1) as f64,
            cairo_image_surface_get_height(s).max(1) as f64,
        );
        let (w, h) = (r.size.0 as f64, r.size.1 as f64);
        let canvas = cairo_image_surface_create(1, r.size.0, r.size.1);
        let scale = (w / iw).min(h / ih);
        let cr = cairo_create(canvas);
        cairo_translate(cr, (w - iw * scale) / 2., (h - ih * scale) / 2.);
        cairo_scale(cr, scale, scale);
        cairo_set_source_surface(cr, s, 0., 0.);
        cairo_paint(cr);
        cairo_destroy(cr);
        cairo_surface_flush(canvas);
        // A 32-bit cairo row is always width times four, which is what the encoder expects.
        let size = cairo_image_surface_get_stride(canvas) as usize * r.size.1 as usize;
        let buffer = gst_buffer_new_allocate(NIL, size, NIL);
        if !buffer.is_null() {
            gst_buffer_fill(buffer, 0, cairo_image_surface_get_data(canvas), size);
            let mut flow = 0i32;
            g_signal_emit_by_name(
                r.source,
                c"push-buffer".as_ptr(),
                buffer,
                &mut flow as *mut i32,
            );
            gst_mini_object_unref(buffer);
        }
        cairo_surface_destroy(canvas);
    });
    if let Some(s) = picture {
        cairo_surface_destroy(s);
    }
}
// Waits for the encoder to write the end of the file. Without it, the video would not open.
unsafe fn finalize() -> Option<(PathBuf, bool)> {
    let r = JOB.take()?;
    let mut flow = 0i32;
    g_signal_emit_by_name(r.source, c"end-of-stream".as_ptr(), &mut flow as *mut i32);
    let bus = gst_element_get_bus(r.line);
    // End of stream is 1 and error is 2. Only an error carries details.
    let m = gst_bus_timed_pop_filtered(bus, 10_000_000_000, 3);
    let ok = !m.is_null() && gst_message_get_structure(m).is_null();
    if !m.is_null() {
        gst_mini_object_unref(m);
    }
    gst_object_unref(bus);
    gst_element_set_state(r.line, 1);
    gst_object_unref(r.source);
    gst_object_unref(r.line);
    Some((r.path, ok))
}
unsafe fn finish() {
    let Some((path, ok)) = finalize() else { return };
    gtk_button_set_label(RECORD.get(), c"Record".as_ptr());
    if ok {
        alert(&format!("Recording saved, without sound:\n{}", path.display()));
    } else {
        let _ = std::fs::remove_file(&path);
        alert("The recording could not be saved.");
    }
}
pub unsafe fn quitting() {
    finalize();
}

// ---- Wiring
pub unsafe fn install(w: P, id: u64) {
    let s = webkit_web_view_get_settings(w);
    webkit_settings_set_enable_developer_extras(s, 1);
    webkit_settings_set_enable_media_stream(s, 1);
    let n = id as usize;
    on(w, "create", open_popup as P, 0);
    on(w, "close", closed as P, n);
    on(w, "load-changed", loading as P, n);
    on(w, "load-failed", failed as P, n);
    on(w, "load-failed-with-tls-errors", untrusted as P, n);
    on(w, "web-process-terminated", crashed as P, n);
    on(w, "notify::title", titled as P, n);
    on(w, "permission-request", permission as P, 0);
    on(w, "context-menu", context_menu as P, 0);
    on(w, "key-press-event", typed as P, 0);
    on(w, "enter-fullscreen", page_full as P, 1);
    on(w, "leave-fullscreen", page_full as P, 0);
}
pub unsafe fn toolbar(tabs: P, bar: P) {
    BARS.set([tabs, bar]);
    let list = gtk_combo_box_text_new();
    MARKS.set(list);
    on(list, "changed", open_bookmark as P, 0);
    if !private() {
        gtk_box_pack_start(bar, list, 0, 0, 0);
    }
    for (label, i) in [("Screenshot", 1), ("Record", 2)] {
        let b = gtk_button_new_with_label(c(label).as_ptr());
        on(b, "clicked", pressed as P, i);
        gtk_box_pack_start(bar, b, 0, 0, 0);
        if i == 2 {
            RECORD.set(b);
        }
    }
    g_timeout_add_seconds(60, sweep, NIL);
}
// The home screen doubles as the error page.
pub unsafe fn error_page(group: P) {
    let hint = gtk_label_new(c"".as_ptr());
    HINT.set(hint);
    gtk_box_pack_start(group, hint, 0, 0, 0);
    let row = gtk_box_new(0, 8);
    gtk_widget_set_name(row, c"links".as_ptr());
    gtk_widget_set_halign(row, 3);
    gtk_box_pack_start(group, row, 0, 0, 0);
    let mut buttons = [NIL; 3];
    for (n, (label, i)) in [("Try again", 0), ("Go back", 2), ("Continue anyway", 1)]
        .into_iter()
        .enumerate()
    {
        let b = gtk_button_new_with_label(c(label).as_ptr());
        on(b, "clicked", choose as P, i);
        gtk_box_pack_start(row, b, 0, 0, 0);
        buttons[n] = b;
    }
    BUTTONS.set(buttons);
}
// Returns the headline to show.
pub unsafe fn show(t: &Tab, links: P) -> Option<&'static str> {
    CURRENT.set(t.view.as_ref().map_or(NIL, |v| v.0));
    CURRENT_ID.set(t.generation);
    ADDRESS.with_borrow_mut(|a| a.clone_from(&t.url));
    ERROR.set(t.error);
    show_bookmarks();
    let (title, hint) = match t.error {
        Some(e) => {
            let (title, hint) = e.split_once('\n').unwrap_or((e, ""));
            (Some(title), hint)
        }
        None => (None, ""),
    };
    gtk_label_set_text(HINT.get(), c(hint).as_ptr());
    let warn = t.error == Some(rules::INSECURE);
    let [again, back, go] = BUTTONS.get();
    gtk_widget_set_visible(HINT.get(), t.error.is_some() as i32);
    gtk_widget_set_visible(again, (t.error.is_some() && !warn) as i32);
    gtk_widget_set_visible(back, warn as i32);
    gtk_widget_set_visible(go, warn as i32);
    gtk_widget_set_visible(links, t.error.is_none() as i32);
    if t.error.is_none() && !page().is_null() {
        gtk_widget_show(page());
    }
    title
}
