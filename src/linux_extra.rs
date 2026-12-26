// Page tools for Linux: permissions, popups, the right-click menu, errors, full screen,
// screenshots and recording. Everything runs on the GTK thread.
use super::*;
use crate::rules::{self, Guard, Openers, Step};
use std::time::Instant;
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
    fn gtk_label_set_justify(l: P, how: i32);
    fn gtk_popover_popup(p: P);
    fn gtk_widget_queue_draw(w: P);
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
    fn g_object_new(kind: usize, name: Str, ...) -> P;
    fn g_object_get_data(o: P, key: Str) -> P;
    fn g_object_set_data(o: P, key: Str, value: P);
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
    fn webkit_navigation_action_get_navigation_type(a: P) -> i32;
    fn webkit_policy_error_quark() -> u32;
    fn webkit_network_error_quark() -> u32;
    fn webkit_user_content_manager_new() -> P;
    fn webkit_settings_new() -> P;
    fn webkit_web_view_get_type() -> usize;
}

const FPS: u32 = 15;
const IDLE_MINUTES: u64 = 30;

pub struct Popup {
    pub url: String,
    // The page that opened it, so the new tab is placed beside that one.
    pub opener: u64,
    pub behind: bool,
    from: String,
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
    // The last click in the pages of each content manager, and when it was.
    static CLICKS: RefCell<HashMap<usize, (Instant, rules::Click, bool)>> = RefCell::default();
    // Empty tabs from a doubtful click: the page and the frame behind them.
    static DOUBT: RefCell<HashMap<usize, (Instant, String, String)>> = RefCell::default();
    static POPUPS: RefCell<Vec<(u64, P, String)>> = const { RefCell::new(vec![]) };
    // Tabs that a page opened, and which page it was.
    static OPENED: RefCell<HashMap<usize, (Instant, String)>> = RefCell::default();
    // Pages the person typed in. They are never unloaded.
    static TYPED: RefCell<HashSet<usize>> = RefCell::default();
    static CURRENT: Cell<P> = const { Cell::new(NIL) };
    static CURRENT_ID: Cell<u64> = const { Cell::new(0) };
    static BARS: Cell<[P; 2]> = const { Cell::new([NIL; 2]) };
    static BUTTONS: Cell<[P; 3]> = const { Cell::new([NIL; 3]) };
    static HINT: Cell<P> = const { Cell::new(NIL) };
    static HOST: Cell<P> = const { Cell::new(NIL) };
    static LOGO: Cell<P> = const { Cell::new(NIL) };
    static RECORD: Cell<P> = const { Cell::new(NIL) };
    static FULL: Cell<bool> = const { Cell::new(false) };
    static ERROR: Cell<Option<&'static str>> = const { Cell::new(None) };
    static ADDRESS: RefCell<String> = RefCell::default();
    static JOB: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}
pub unsafe fn alert(s: &str) {
    ask::tell(s);
}
fn page() -> P {
    CURRENT.get()
}
pub fn front_view() -> Option<P> {
    Some(page()).filter(|w| !w.is_null())
}

// ---- Popups
pub fn popup(id: u64, p: Popup) {
    POPUPS.with_borrow_mut(|q| q.push((id, p.view, p.from)));
}
pub fn take_popup(id: u64) -> Option<(P, String)> {
    POPUPS.with_borrow_mut(|q| {
        let i = q.iter().position(|p| p.0 == id)?;
        let (_, view, from) = q.swap_remove(i);
        Some((view, from))
    })
}
// A moment later, so that it comes after the advert that the page itself sends this tab to.
unsafe extern "C" fn follow(data: P) -> i32 {
    let (w, link) = *Box::from_raw(data as *mut (P, String));
    // The tab may be closed by now.
    if panels::VIEWS.with_borrow(|v| v.contains(&w)) {
        webkit_web_view_load_uri(w, c(&link).as_ptr());
    }
    0
}
unsafe extern "C" fn open_popup(w: P, action: P, id: P) -> P {
    let url = string(webkit_uri_request_get_uri(webkit_navigation_action_get_request(action)));
    let blank = url.is_empty() || url == "about:blank";
    let from = string(webkit_web_view_get_uri(w));
    let choice = sites::of(&from, "popups");
    let free = choice == Some(true);
    if choice == Some(false) || !(free || webkit_navigation_action_is_user_gesture(action) != 0) || !(allowed(&url) || blank || local(&url) && local(&from)) {
        return NIL;
    }
    let manager = webkit_web_view_get_user_content_manager(w) as usize;
    let guarded = !free && shield::guards(w);
    let (verdict, frame, link) = CLICKS.with_borrow(|all| {
        let recent = all.get(&manager).filter(|(at, ..)| at.elapsed().as_secs() < 6);
        // "Open link in new tab" from the menu is a clear wish, so no rule applies to it.
        let chosen = all.get(&manager).is_some_and(|(at, c, menu)| *menu && at.elapsed().as_secs() < 30 && c.link == url);
        let click = recent.filter(|_| guarded).map(|c| &c.1);
        let frame = click.filter(|c| !c.empty).map_or_else(|| from.clone(), |c| c.frame.clone());
        let link = click.map(|c| c.link.clone()).unwrap_or_default();
        if chosen || !guarded {
            (rules::NewTab::Open, frame, link)
        } else if shield::lists::popup(&url, &from) || rules::copy_of(&from, &url) {
            (rules::NewTab::Block, frame, link)
        } else {
            (rules::new_tab(&from, click, &url), frame, link)
        }
    });
    if verdict == rules::NewTab::Block {
        shield::note(w, &url);
        // The page opened a copy of itself in place of the link, so ViewZero follows the link.
        if rules::copy_of(&from, &url) && allowed(&link) && !rules::copy_of(&from, &link) {
            g_timeout_add(60, follow, Box::into_raw(Box::new((w, link))).cast());
        }
        return NIL;
    }
    let view = new_view(w);
    BORN.with_borrow_mut(|p| p.insert(view as usize));
    if verdict == rules::NewTab::Watch {
        DOUBT.with_borrow_mut(|d| d.insert(view as usize, (Instant::now(), from.clone(), frame)));
    }
    if guarded {
        OPENED.with_borrow_mut(|o| o.insert(view as usize, (Instant::now(), from.clone())));
    }
    OPENERS.with_borrow_mut(|o| o.opened(w as usize, from.clone()));
    dispatch(Event::Popup(Popup { url, opener: id as u64, behind: false, from, view }));
    view
}
thread_local! { static BORN: RefCell<HashSet<usize>> = RefCell::default(); }
extern "C" {
    fn webkit_web_view_get_back_forward_list(w: P) -> P;
    fn webkit_back_forward_list_get_current_item(l: P) -> P;
}
// A link that opened a tab only for a download leaves nothing in it, so the tab closes, as on Windows.
pub unsafe fn close_empty(w: P) {
    let opened = BORN.with_borrow_mut(|p| p.remove(&(w as usize)));
    if opened && webkit_back_forward_list_get_current_item(webkit_web_view_get_back_forward_list(w)).is_null() {
        g_idle_add(close_view, w);
    }
}
unsafe extern "C" fn close_view(w: P) -> i32 {
    if let Some(i) = TAB_VIEWS.with_borrow(|v| v.iter().position(|v| *v == w as usize)) {
        command(CloseAt(i));
    }
    0
}
// Each view has settings and a content manager of its own, so that every site can have its own
// rules. A related view keeps the link to the page that opened it. Sign-in windows need it.
pub unsafe fn new_view(opener: P) -> P {
    let (manager, settings) = (webkit_user_content_manager_new(), webkit_settings_new());
    let (name, value) = if opener.is_null() { (c"web-context", CONTEXT.get()) } else { (c"related-view", opener) };
    let view = g_object_new(
        webkit_web_view_get_type(),
        name.as_ptr(),
        value,
        c"user-content-manager".as_ptr(),
        manager,
        c"settings".as_ptr(),
        settings,
        NIL,
    );
    g_object_unref(manager);
    g_object_unref(settings);
    view
}
// A new tab that turned out to be an advert after it had opened on a harmless address.
unsafe fn advert(w: P, id: u64, url: &str) -> bool {
    let Some((at, page)) = OPENED.with_borrow(|o| o.get(&(w as usize)).cloned()) else { return false };
    if at.elapsed().as_secs() >= 10 {
        OPENED.with_borrow_mut(|o| o.remove(&(w as usize)));
        return false;
    }
    if !shield::enabled(&rules::hostname(&page)) || !shield::lists::popup(url, &page) {
        return false;
    }
    webkit_web_view_stop_loading(w);
    g_idle_add(close_later, id as usize as P);
    true
}
unsafe extern "C" fn close_later(id: P) -> i32 {
    dispatch(Event::CloseId(id as u64));
    0
}
// The first address of an empty tab from a doubtful click. True when the tab has to close.
pub unsafe fn doubtful(w: P, id: u64, url: &str) -> bool {
    if !allowed(url) {
        return false;
    }
    let Some((at, page, frame)) = DOUBT.with_borrow_mut(|d| d.remove(&(w as usize))) else { return false };
    if at.elapsed().as_secs() >= 10 || !shield::enabled(&rules::hostname(&page)) || !rules::stranger(&page, &frame, url) {
        return false;
    }
    shield::note(w, url);
    // Closed a moment later: the view is still busy with this navigation.
    g_idle_add(close_later, id as usize as P);
    true
}
// A report from linux_clicks.js.
pub unsafe fn page_click(manager: P, report: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(report) else { return };
    let text = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let flag = |key: &str| v[key].as_bool().unwrap_or_default();
    let click = rules::Click { top: flag("top"), empty: flag("empty"), frame: text("frame"), useful: flag("useful"), link: text("link") };
    CLICKS.with_borrow_mut(|all| all.insert(manager as usize, (Instant::now(), click, flag("menu"))));
}
unsafe extern "C" fn playing(w: P, _: P, id: P) {
    dispatch(Event::Playing(id as u64, webkit_web_view_is_playing_audio(w) != 0));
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
    if advert(w, id, url) {
        return true;
    }
    if !vault::page::pref("secure", true) {
        return false;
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
        if opens(&url) {
            dispatch(Event::Source(id as u64, url));
        }
    }
    // Stage 3 is "finished".
    if stage == 3 && !private() {
        let url = string(webkit_web_view_get_uri(w));
        if allowed(&url) {
            vault::page::visited(&url, &string(webkit_web_view_get_title(w)));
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
    let title = string(webkit_web_view_get_title(w));
    // The title often arrives after the page has finished loading.
    let url = string(webkit_web_view_get_uri(w));
    if !private() && !title.is_empty() && allowed(&url) {
        vault::page::visited(&url, &title);
        name_bookmark(&url, &title);
    }
    dispatch(Event::Title(id as u64, title));
    dispatch(Event::Refresh);
}
unsafe extern "C" fn typed(w: P, _: P, _: P) -> i32 {
    TYPED.with_borrow_mut(|t| t.insert(w as usize));
    0
}
pub fn forget(w: P) {
    OPENERS.with_borrow_mut(|o| o.clear(w as usize));
    TYPED.with_borrow_mut(|t| t.remove(&(w as usize)));
    OPENED.with_borrow_mut(|o| o.remove(&(w as usize)));
    DOUBT.with_borrow_mut(|o| o.remove(&(w as usize)));
    if CURRENT.get() == w {
        CURRENT.set(NIL);
    }
}
pub unsafe fn idle(w: P) -> bool {
    webkit_web_view_is_playing_audio(w) == 0
        && !TYPED.with_borrow(|t| t.contains(&(w as usize)))
}
unsafe extern "C" fn sweep(_: P) -> i32 {
    if vault::page::pref("unload", true) {
        dispatch(Event::Sweep(std::time::Duration::from_secs(IDLE_MINUTES * 60)));
    }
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
            if opens(&before) && rules::hostname(&before) != host {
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
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_inspector_attach(i: P);
    fn webkit_web_inspector_detach(i: P);
    fn webkit_web_inspector_get_web_view(i: P) -> P;
    fn gtk_container_remove(c: P, w: P);
    fn gtk_widget_get_parent(w: P) -> P;
}
thread_local! {
    static DOCKED: Cell<P> = const { Cell::new(NIL) };
}
// WebKitGTK only docks at the bottom by itself, so the view is placed beside the page here.
unsafe extern "C" fn dock(inspector: P, _: P) -> i32 {
    if !vault::page::pref("tools_side", true) {
        return 0;
    }
    undock(NIL, NIL);
    let view = webkit_web_inspector_get_web_view(inspector);
    if view.is_null() {
        return 0;
    }
    gtk_widget_set_size_request(view, 440, -1);
    // Held so that it outlives its removal.
    g_object_ref(view);
    gtk_box_pack_end(gtk_widget_get_parent(SIDE.get()), view, 0, 0, 0);
    gtk_widget_show(view);
    DOCKED.set(view);
    1
}
unsafe extern "C" fn undock(_: P, _: P) {
    let view = DOCKED.replace(NIL);
    if !view.is_null() {
        let parent = gtk_widget_get_parent(view);
        if !parent.is_null() {
            gtk_container_remove(parent, view);
        }
        g_object_unref(view);
    }
}
pub unsafe fn no_article() {
    toast("There is no article on this page to read");
}

// A file on this PC opens because the person or another file asks for it, never for a website.
pub unsafe fn to_file(w: P, action: P) -> bool {
    // 2 is back or forward, 3 is reload.
    local(&string(webkit_web_view_get_uri(w))) || matches!(webkit_navigation_action_get_navigation_type(action), 2 | 3)
}
pub unsafe fn clicked(action: P) -> bool {
    webkit_navigation_action_is_user_gesture(action) != 0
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
    let saved = ADDRESS.with_borrow(|a| marks().contains(a));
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
        alert(match i {
            1 => "Open a page to take a screenshot.",
            2 => "Open a page to record it.",
            _ => "Open a page first.",
        });
        return;
    }
    match i {
        0 => {
            let url = ADDRESS.with_borrow(|a| a.clone());
            if !private() && opens(&url) && !mark(&url) {
                alert("The bookmark could not be saved.");
            }
            name_bookmark(&url, &string(webkit_web_view_get_title(w)));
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
        _ => {
            let inspector = webkit_web_view_get_inspector(w);
            webkit_web_inspector_show(inspector);
            if vault::page::pref("tools_side", true) {
                webkit_web_inspector_attach(inspector);
            } else {
                webkit_web_inspector_detach(inspector);
            }
        }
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
    static MARKS_DIRTY: Cell<bool> = const { Cell::new(true) };
}
pub fn marks() -> Vec<String> {
    rules::marks(&files::read("bookmarks.txt"))
}
// Adds the page, or removes it when it is already there.
pub fn mark(url: &str) -> bool {
    files::change("bookmarks.txt", |old| rules::marked(old, url))
}
unsafe fn show_bookmarks() {
    if !MARKS_DIRTY.replace(false) {
        return;
    }
    let menu = MARKMENU.get();
    if menu.is_null() {
        return;
    }
    gtk_container_foreach(menu, remove, NIL);
    for (n, url) in marks().iter().enumerate() {
        let short: String = url.chars().take(48).collect();
        let item = gtk_menu_item_new_with_label(c(&short).as_ptr());
        on(item, "activate", open_bookmark as P, n);
        gtk_menu_shell_append(menu, item);
    }
    gtk_widget_show_all(menu);
}
unsafe extern "C" fn open_bookmark(_: P, n: P) {
    if let Some(url) = marks().get(n as usize) {
        dispatch(Event::Input(url.clone()));
    }
}

// Page titles of bookmarks, in a file of their own so the bookmark list keeps its format.
pub fn bookmark_title(url: &str) -> String {
    let all = files::read("bookmark-titles.txt");
    all.lines().filter_map(|l| l.split_once('\t')).find(|l| l.0 == url).map(|l| l.1.into()).unwrap_or_default()
}
// Remembers the title when the page is bookmarked, and forgets those of removed bookmarks.
fn name_bookmark(url: &str, title: &str) {
    let marks = marks();
    let title: String = title.chars().filter(|c| !c.is_control()).take(120).collect();
    if title.is_empty() || !marks.iter().any(|m| m == url) || bookmark_title(url) == title {
        return;
    }
    let old = files::read("bookmark-titles.txt");
    let mut lines: Vec<&str> = old
        .lines()
        .filter(|l| l.split_once('\t').is_some_and(|l| l.0 != url && marks.iter().any(|m| m == l.0)))
        .collect();
    let new = format!("{url}\t{title}");
    lines.push(&new);
    files::write("bookmark-titles.txt", &(lines.join("\n") + "\n"));
}
pub unsafe fn bookmarks_changed() {
    MARKS_DIRTY.set(true);
    dispatch(Event::Refresh);
}

// ---- The star and key in the address bar
thread_local! {
    static STAR: Cell<P> = const { Cell::new(NIL) };
    static LIT: Cell<Option<bool>> = const { Cell::new(None) };
    static KEY: Cell<P> = const { Cell::new(NIL) };
}
unsafe fn small(tip: &str) -> P {
    let w = gtk_button_new();
    gtk_widget_set_name(w, c"flat".as_ptr());
    gtk_widget_set_tooltip_text(w, c(tip).as_ptr());
    gtk_widget_set_valign(w, 3);
    // Only shown where it applies.
    gtk_widget_set_no_show_all(w, 1);
    w
}
pub unsafe fn address_buttons(address: P) {
    let star = small("Bookmark this page (Ctrl+D)");
    STAR.set(star);
    on(star, "clicked", pressed as P, 0);
    gtk_box_pack_start(address, star, 0, 0, 0);
    let key = small("Passwords for this site");
    KEY.set(key);
    let image = art::icon("key");
    gtk_widget_set_visible(image, 1);
    gtk_button_set_image(key, image);
    on(key, "clicked", vault::logins::pressed as P, 0);
    gtk_box_pack_start(address, key, 0, 0, 0);
}
pub unsafe fn mark_address(url: &str, home: bool) {
    let page = !home && opens(url);
    let saved = page && marks().iter().any(|m| m == url);
    if LIT.replace(Some(saved)) != Some(saved) {
        let image = art::icon(if saved { "starred" } else { "star" });
        gtk_widget_set_visible(image, 1);
        gtk_button_set_image(STAR.get(), image);
    }
    gtk_widget_set_visible(STAR.get(), (page && !private()) as i32);
    sites::mark(url, page && allowed(url));
    vault::logins::recommend();
    gtk_widget_set_visible(KEY.get(), (!home && vault::key()) as i32);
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
        Some(_) => toast("Screenshot saved in Pictures/ViewZero"),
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
        alert("Recording could not start. Install the packages gstreamer1.0-plugins-base, -good and -bad, then try again.");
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
    record_look(true);
    g_timeout_add(1000 / FPS, tick, NIL);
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
// A red stop square while recording, as on Windows.
unsafe fn record_look(recording: bool) {
    let button = RECORD.get();
    let (icon, name, tip) = if recording {
        (art::image(18, 18, r##"<rect x="4" y="4" width="10" height="10" fill="none" stroke="#ffffff" stroke-width="1.4"/>"##), c"recording", c"Stop recording")
    } else {
        (art::icon("video"), c"flat", c"Record")
    };
    gtk_button_set_image(button, icon);
    gtk_widget_set_name(button, name.as_ptr());
    gtk_widget_set_tooltip_text(button, tip.as_ptr());
}
unsafe fn finish() {
    let Some((path, ok)) = finalize() else { return };
    record_look(false);
    if ok {
        toast("Recording saved without sound in Videos/ViewZero");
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
    on(w, "create", open_popup as P, n);
    on(w, "notify::is-playing-audio", playing as P, n);
    on(w, "close", closed as P, n);
    on(w, "load-changed", loading as P, n);
    on(w, "load-failed", failed as P, n);
    on(w, "load-failed-with-tls-errors", untrusted as P, n);
    on(w, "web-process-terminated", crashed as P, n);
    on(w, "notify::title", titled as P, n);
    on(w, "permission-request", sites::permission as P, 0);
    let inspector = webkit_web_view_get_inspector(w);
    on(inspector, "attach", dock as P, 0);
    on(inspector, "closed", undock as P, 0);
    on(inspector, "detach", undock as P, 0);
    on(w, "context-menu", context_menu as P, 0);
    on(w, "key-press-event", typed as P, 0);
    on(w, "enter-fullscreen", page_full as P, 1);
    on(w, "leave-fullscreen", page_full as P, 0);
}
pub unsafe fn toolbar(tabs: P, bar: P) {
    BARS.set([tabs, bar]);
    for (icon, label, i) in [("camera", "Screenshot", 1), ("video", "Record", 2)] {
        let b = icon_button(icon, label);
        // Shows the icon again beside the "Stop recording" text.
        g_object_set(b, c"always-show-image".as_ptr(), 1i32, NIL);
        on(b, "clicked", pressed as P, i);
        gtk_box_pack_start(bar, b, 0, 0, 0);
        if i == 2 {
            RECORD.set(b);
        }
    }
    g_timeout_add_seconds(60, sweep, NIL);
}
pub unsafe fn error_mark(group: P) {
    let logo = art::logo(66);
    LOGO.set(logo);
    gtk_box_pack_start(group, logo, 0, 0, 0);
}
// The home screen doubles as the error page.
pub unsafe fn error_page(group: P) {
    let hint = gtk_label_new(c"".as_ptr());
    gtk_widget_set_name(hint, c"hint".as_ptr());
    gtk_label_set_justify(hint, 2);
    HINT.set(hint);
    gtk_box_pack_start(group, hint, 0, 0, 0);
    let host = gtk_label_new(c"".as_ptr());
    gtk_widget_set_name(host, c"host".as_ptr());
    HOST.set(host);
    gtk_box_pack_start(group, host, 0, 0, 0);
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
        // The safe choice is the bright one.
        gtk_widget_set_name(b, if i == 1 { c"other" } else { c"main" }.as_ptr());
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
    gtk_label_set_text(HOST.get(), c(&rules::hostname(&t.url)).as_ptr());
    for w in [HOST.get(), LOGO.get()] {
        gtk_widget_set_visible(w, t.error.is_some() as i32);
    }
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
// When the person last clicked on this page.
pub unsafe fn last_click(w: P) -> Option<Instant> {
    let manager = webkit_web_view_get_user_content_manager(w) as usize;
    CLICKS.with_borrow(|all| all.get(&manager).map(|c| c.0))
}
// Opens a small panel.
pub unsafe fn show_panel(panel: P) {
    unsafe extern "C" fn closed(_: P, _: P) {
        redraw();
    }
    // Once for each panel.
    if g_object_get_data(panel, c"vz-closed".as_ptr()).is_null() {
        g_object_set_data(panel, c"vz-closed".as_ptr(), 1 as P);
        on(panel, "closed", closed as P, 0);
    }
    gtk_popover_popup(panel);
    redraw();
}
// A page that stands still is drawn again under a panel that opens, grows or closes, because the
// engine leaves black corners there otherwise.
pub unsafe fn redraw() {
    unsafe extern "C" fn again(_: P) -> i32 {
        gtk_widget_queue_draw(WIN.get());
        0
    }
    for after in [30, 120, 300, 700, 1500] {
        g_timeout_add(after, again, NIL);
    }
}
