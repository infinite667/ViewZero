// GTK 3 and WebKitGTK 4.1. All objects and callbacks stay on the GTK thread.
use crate::browser::{Command::*, *};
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
    fn gtk_window_set_default_size(w: P, x: i32, y: i32);
    fn gtk_window_set_title(w: P, s: Str);
    fn gtk_box_new(kind: i32, spacing: i32) -> P;
    fn gtk_box_pack_start(b: P, child: P, expand: i32, fill: i32, pad: u32);
    fn gtk_container_add(p: P, v: P);
    fn gtk_widget_show_all(p: P);
    fn gtk_widget_set_visible(p: P, visible: i32);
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
    fn gtk_combo_box_text_new() -> P;
    fn gtk_combo_box_text_append_text(p: P, s: Str);
    fn gtk_combo_box_text_remove_all(p: P);
    fn gtk_combo_box_get_active(p: P) -> i32;
    fn gtk_combo_box_set_active(p: P, n: i32);
    fn gtk_css_provider_new() -> P;
    fn gtk_css_provider_load_from_data(p: P, data: Str, n: isize, error: P) -> i32;
    fn gtk_style_context_add_provider_for_screen(s: P, p: P, priority: u32);
    fn gtk_message_dialog_new(parent: P, flags: i32, kind: i32, buttons: i32, fmt: Str, ...) -> P;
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
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_bytes_new(data: *const u8, n: usize) -> P;
    fn g_bytes_unref(p: P);
    fn g_get_user_cache_dir() -> Str;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_new_ephemeral() -> P;
    fn webkit_web_context_get_default() -> P;
    fn webkit_web_view_new_with_context(context: P) -> P;
    fn webkit_web_view_get_uri(w: P) -> Str;
    fn webkit_web_view_load_uri(w: P, s: Str);
    fn webkit_web_view_go_back(w: P);
    fn webkit_web_view_go_forward(w: P);
    fn webkit_web_view_reload(w: P);
    fn webkit_web_view_get_user_content_manager(w: P) -> P;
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
    fn webkit_permission_request_deny(p: P);
    fn webkit_response_policy_decision_is_mime_type_supported(d: P) -> i32;
    fn webkit_download_cancel(p: P);
}
thread_local! {
    static WIN:Cell<P>=const{Cell::new(NIL)};
    static BOX:Cell<P>=const{Cell::new(NIL)};
    static HOME:Cell<P>=const{Cell::new(NIL)};
    static STATUS:Cell<P>=const{Cell::new(NIL)};
    static TABS:Cell<P>=const{Cell::new(NIL)};
    static EDIT:Cell<P>=const{Cell::new(NIL)};
    static CONTEXT:Cell<P>=const{Cell::new(NIL)};
    static FILTER:Cell<P>=const{Cell::new(NIL)};
    static LINKBAR:Cell<P>=const{Cell::new(NIL)};
    static CHANGING:Cell<bool>=const{Cell::new(false)};
}
#[path = "linux_extra.rs"]
mod extra;
pub use extra::{popup, Popup};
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
        unsafe { webkit_web_view_load_uri(self.0, c(s).as_ptr()) }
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
        unsafe { gtk_widget_destroy(self.0) }
    }
}
unsafe fn on(w: P, name: &str, cb: P, data: usize) {
    g_signal_connect_data(w, c(name).as_ptr(), cb, data as P, NIL, 0);
}
unsafe extern "C" fn source(w: P, _: P, id: P) {
    let s = string(webkit_web_view_get_uri(w));
    if allowed(&s) || s == "about:blank" {
        dispatch(Event::Source(id as u64, s));
    }
}
unsafe extern "C" fn policy(w: P, d: P, kind: i32, id: P) -> i32 {
    let ok = match kind {
        0 | 1 => {
            let req = webkit_navigation_action_get_request(
                webkit_navigation_policy_decision_get_navigation_action(d),
            );
            let url = string(webkit_uri_request_get_uri(req));
            // An address that this view was told to open is the page itself. Upgrade it
            // before anything is sent. Links are upgraded when they start loading.
            let main = kind == 0 && url == string(webkit_web_view_get_uri(w));
            (allowed(&url) || url == "about:blank")
                && !(main && extra::redirect(w, id as u64, &url))
        }
        2 => webkit_response_policy_decision_is_mime_type_supported(d) != 0,
        _ => false,
    };
    if ok {
        0
    } else {
        webkit_policy_decision_ignore(d);
        1
    }
}
unsafe extern "C" fn cancel(_: P, d: P, _: P) {
    webkit_download_cancel(d);
}
unsafe extern "C" fn filtered(store: P, result: P, data: P) {
    let f = webkit_user_content_filter_store_save_finish(store, result, NIL);
    if f.is_null() {
        dispatch(Event::Failed(data as u64));
        return;
    }
    FILTER.set(f);
    make_view(data as u64);
}
unsafe fn make_view(id: u64) {
    if CONTEXT.get().is_null() {
        let ctx = if private() {
            webkit_web_context_new_ephemeral()
        } else {
            webkit_web_context_get_default()
        };
        if ctx.is_null() {
            dispatch(Event::Failed(id));
            return;
        }
        CONTEXT.set(ctx);
        on(ctx, "download-started", cancel as P, 0);
    }
    // A popup shares its opener's filter and storage.
    let popup = extra::take_popup(id);
    let w = popup.unwrap_or_else(|| webkit_web_view_new_with_context(CONTEXT.get()));
    if popup.is_none() {
        webkit_user_content_manager_add_filter(
            webkit_web_view_get_user_content_manager(w),
            FILTER.get(),
        );
    }
    on(w, "notify::uri", source as P, id as usize);
    on(w, "decide-policy", policy as P, id as usize);
    extra::install(w, id);
    gtk_box_pack_start(BOX.get(), w, 1, 1, 0);
    dispatch(Event::Ready(id, View(w)));
}
pub fn create(id: u64) {
    unsafe {
        if !FILTER.get().is_null() {
            make_view(id);
            return;
        }
        let path = format!("{}/viewzero/rules", string(g_get_user_cache_dir()));
        let store = webkit_user_content_filter_store_new(c(&path).as_ptr());
        let rules = crate::shield::webkit_rules();
        let bytes = g_bytes_new(rules.as_ptr(), rules.len());
        webkit_user_content_filter_store_save(
            store,
            c"shield".as_ptr(),
            bytes,
            NIL,
            filtered,
            id as P,
        );
        g_bytes_unref(bytes);
        g_object_unref(store);
    }
}
pub fn focus() {
    unsafe {
        gtk_widget_grab_focus(EDIT.get());
        gtk_editable_select_region(EDIT.get(), 0, -1)
    }
}
pub fn quit() {
    unsafe { gtk_main_quit() }
}
unsafe fn confirm(s: &str) -> bool {
    let d = gtk_message_dialog_new(WIN.get(), 3, 0, 5, c("%s").as_ptr(), c(s).as_ptr());
    let r = gtk_dialog_run(d);
    gtk_widget_destroy(d);
    r == -5
}
pub fn invalid() {
    unsafe {
        confirm("Enter a search or web address without credentials.");
    }
    focus();
}
pub fn render(b: &Browser, update: bool) {
    unsafe {
        CHANGING.set(true);
        gtk_combo_box_text_remove_all(TABS.get());
        for t in &b.tabs {
            gtk_combo_box_text_append_text(
                TABS.get(),
                c(&t.label().chars().take(32).collect::<String>()).as_ptr(),
            );
        }
        gtk_combo_box_set_active(TABS.get(), b.at as i32);
        CHANGING.set(false);
        let t = b.current();
        if update {
            gtk_entry_set_text(EDIT.get(), c(&t.url).as_ptr());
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
    }
}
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
    let cmd = ACTIONS[data as usize];
    if !matches!(cmd, Release)
        || confirm("Unload background pages? Any unsaved changes will be lost.")
    {
        command(cmd)
    }
}
unsafe extern "C" fn switch(w: P, _: P) {
    let n = gtk_combo_box_get_active(w);
    if n >= 0 && !CHANGING.get() {
        command(Select(n as usize))
    }
}
unsafe extern "C" fn enter(w: P, _: P) {
    dispatch(Event::Input(string(gtk_entry_get_text(w))))
}
unsafe extern "C" fn close(_: P, _: P, _: P) -> i32 {
    quit();
    1
}
unsafe extern "C" fn key(_: P, e: P, _: P) -> i32 {
    let (mut k, mut s) = (0, 0);
    gdk_event_get_keyval(e, &mut k);
    gdk_event_get_state(e, &mut s);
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
unsafe fn button(parent: P, name: &str, i: usize) {
    let w = gtk_button_new_with_label(c(name).as_ptr());
    on(w, "clicked", click as P, i);
    gtk_box_pack_start(parent, w, 0, 0, 0);
}
pub fn run() {
    unsafe {
        gtk_init(NIL, NIL);
        let css = gtk_css_provider_new();
        let data = c(r#"window,box { background-color:#121118;color:white; }
    button,entry,combobox { background-image:none;background-color:#252232;color:white;border:1px solid #3e3751;border-radius:10px;padding:7px; box-shadow:none;text-shadow:none; }
    button:hover,entry:focus {border-color:#b38cff;} #home {background-image:url('file:///usr/share/viewzero/dusk.jpg');background-size:cover;background-position:center;}
    #links {background-color:transparent;} #mark {font-size:36px;font-weight:bold;color:white;}
    menu {background-color:#1b1926;border:1px solid #3e3751;padding:4px;} menuitem {color:white;padding:5px 8px;}
    menuitem:hover {background-color:#3e3751;} menuitem:disabled,menuitem:disabled label {color:#8a8599;}"#);
        gtk_css_provider_load_from_data(css, data.as_ptr(), -1, NIL);
        gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), css, 600);
        g_object_unref(css);
        let win = gtk_window_new(0);
        WIN.set(win);
        gtk_window_set_default_size(win, 1120, 740);
        on(win, "delete-event", close as P, 0);
        on(win, "key-press-event", key as P, 0);
        let root = gtk_box_new(1, 0);
        BOX.set(root);
        gtk_container_add(win, root);
        let tabs = gtk_box_new(0, 5);
        gtk_box_pack_start(root, tabs, 0, 0, 4);
        let list = gtk_combo_box_text_new();
        TABS.set(list);
        on(list, "changed", switch as P, 0);
        gtk_box_pack_start(tabs, list, 0, 0, 4);
        for (i, title) in ["+", "×", "Private window", "Free RAM"].iter().enumerate() {
            button(tabs, title, i + 4);
        }
        let bar = gtk_box_new(0, 5);
        gtk_box_pack_start(root, bar, 0, 0, 5);
        for (i, label) in ["←", "→", "↻", "Home"].iter().enumerate() {
            button(bar, label, i);
        }
        let edit = gtk_entry_new();
        EDIT.set(edit);
        gtk_entry_set_placeholder_text(edit, c"Search Google or enter an address".as_ptr());
        on(edit, "activate", enter as P, 0);
        gtk_box_pack_start(bar, edit, 1, 1, 5);
        extra::toolbar(tabs, bar);
        let home = gtk_box_new(1, 0);
        HOME.set(home);
        gtk_widget_set_name(home, c"home".as_ptr());
        gtk_box_pack_start(root, home, 1, 1, 0);
        let group = gtk_box_new(1, 20);
        gtk_widget_set_name(group, c"links".as_ptr());
        gtk_widget_set_valign(group, 3);
        gtk_widget_set_halign(group, 3);
        gtk_box_pack_start(home, group, 1, 1, 0);
        let mark = gtk_label_new(c"ViewZero".as_ptr());
        STATUS.set(mark);
        gtk_widget_set_name(mark, c"mark".as_ptr());
        gtk_box_pack_start(group, mark, 0, 0, 0);
        extra::error_page(group);
        let links = gtk_box_new(0, 8);
        LINKBAR.set(links);
        gtk_widget_set_name(links, c"links".as_ptr());
        gtk_box_pack_start(group, links, 0, 0, 0);
        for (i, (label, _)) in LINKS.iter().enumerate() {
            button(links, label, i + 8);
        }
        gtk_widget_show_all(win);
        dispatch(Event::Start);
        gtk_main();
        extra::quitting();
        shutdown();
        gtk_widget_destroy(win);
    }
}
