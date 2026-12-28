// Find in page (Ctrl+F) and reading mode (F9). Reading mode uses the same scripts as Windows.
use super::*;
use std::cell::RefCell;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_set_no_show_all(w: P, on: i32);
    fn gtk_widget_show(w: P);
    fn gtk_widget_hide(w: P);
    fn gtk_widget_get_visible(w: P) -> i32;
    fn gtk_widget_is_focus(w: P) -> i32;
    fn gtk_widget_set_sensitive(w: P, on: i32);
    fn gtk_widget_set_margin_top(w: P, n: i32);
    fn gtk_widget_set_margin_end(w: P, n: i32);
    fn gtk_widget_set_tooltip_text(w: P, s: Str);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(p: P) -> P;
    fn g_signal_handler_disconnect(p: P, id: usize);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_free(p: P);
}
#[link(name = "javascriptcoregtk-4.1")]
extern "C" {
    fn jsc_value_to_string(v: P) -> *mut c_char;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_view_is_loading(w: P) -> i32;
    fn webkit_web_view_get_user_content_manager(w: P) -> P;
    fn webkit_user_content_manager_register_script_message_handler_in_world(m: P, name: Str, world: Str) -> i32;
    fn webkit_web_view_get_find_controller(w: P) -> P;
    fn webkit_find_controller_search(f: P, text: Str, options: u32, most: u32);
    fn webkit_find_controller_count_matches(f: P, text: Str, options: u32, most: u32);
    fn webkit_find_controller_search_next(f: P);
    fn webkit_find_controller_search_previous(f: P);
    fn webkit_find_controller_search_finish(f: P);
    fn webkit_web_view_call_async_javascript_function(w: P, body: Str, n: isize, args: P, world: Str, source: Str, cancel: P, done: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_web_view_call_async_javascript_function_finish(w: P, result: P, error: P) -> P;
}
#[path = "linux_translate.rs"]
pub mod translate;
const WORLD: &str = "ViewZero page";
// Ignore case, and start again at the top after the last match.
const OPTIONS: u32 = 1 | 16;
const MOST: u32 = 1000;
thread_local! {
    static BAR: Cell<[P; 3]> = const { Cell::new([NIL; 3]) };
    static ARROWS: Cell<[P; 2]> = const { Cell::new([NIL; 2]) };
    static BUTTON: Cell<P> = const { Cell::new(NIL) };
    // The view that is being searched, and its two signal connections.
    static FOUND: Cell<(P, usize, usize)> = const { Cell::new((NIL, 0, 0)) };
    static HELD: RefCell<std::collections::HashSet<usize>> = RefCell::default();
    static LOOKED: RefCell<(usize, String)> = const { RefCell::new((0, String::new())) };
}

unsafe fn flat(label: Str, tip: Str, cb: unsafe extern "C" fn(P, P), into: P) -> P {
    let b = gtk_button_new_with_label(label);
    gtk_widget_set_tooltip_text(b, tip);
    on(b, "clicked", cb as P, 0);
    gtk_box_pack_start(into, b, 0, 0, 0);
    b
}
pub unsafe fn attach(layer: P, address: P) {
    let bar = gtk_box_new(0, 4);
    gtk_widget_set_name(bar, c"find".as_ptr());
    gtk_widget_set_halign(bar, 2);
    gtk_widget_set_valign(bar, 1);
    gtk_widget_set_margin_top(bar, sc(48));
    gtk_widget_set_margin_end(bar, sc(14));
    let entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(entry, c"Find in page".as_ptr());
    on(entry, "changed", changed as P, 0);
    gtk_box_pack_start(bar, entry, 0, 0, 0);
    let count = gtk_label_new(c"".as_ptr());
    gtk_box_pack_start(bar, count, 0, 0, 4);
    let arrows = [
        flat(c"↑".as_ptr(), c"Previous (Shift+Enter)".as_ptr(), previous, bar),
        flat(c"↓".as_ptr(), c"Next (Enter)".as_ptr(), next, bar),
    ];
    flat(c"×".as_ptr(), c"Close (Esc)".as_ptr(), shut, bar);
    gtk_widget_show_all(bar);
    gtk_widget_hide(bar);
    gtk_widget_set_no_show_all(bar, 1);
    gtk_overlay_add_overlay(layer, bar);
    BAR.set([bar, entry, count]);
    ARROWS.set(arrows);
    say("", false);
    // Shows only on pages that hold an article, as on Windows.
    let read = gtk_button_new_with_label(c"Aa".as_ptr());
    gtk_widget_set_name(read, c"flat".as_ptr());
    gtk_widget_set_tooltip_text(read, c"Reading mode (F9)".as_ptr());
    on(read, "clicked", read_clicked as P, 0);
    gtk_widget_set_no_show_all(read, 1);
    gtk_box_pack_start(address, read, 0, 0, 0);
    BUTTON.set(read);
    translate::attach(address);
    g_timeout_add(700, watch, NIL);
}
fn front() -> Option<P> {
    extra::front_view().filter(|w| unsafe { gtk_widget_get_visible(*w) != 0 })
}

// ---- Find in page
// What the bar says, and whether there is a match to go to.
unsafe fn say(text: &str, some: bool) {
    let label = BAR.get()[2];
    gtk_widget_set_name(label, if some || text.is_empty() { c"count" } else { c"none" }.as_ptr());
    gtk_label_set_text(label, c(text).as_ptr());
    for b in ARROWS.get() {
        gtk_widget_set_sensitive(b, some as i32);
    }
}
unsafe fn open() {
    if front().is_none() {
        return;
    }
    let [bar, entry, _] = BAR.get();
    gtk_widget_show(bar);
    gtk_widget_grab_focus(entry);
    gtk_editable_select_region(entry, 0, -1);
    changed(entry, NIL);
}
unsafe fn finish() {
    let (view, a, b) = FOUND.replace((NIL, 0, 0));
    if view.is_null() {
        return;
    }
    let find = webkit_web_view_get_find_controller(view);
    g_signal_handler_disconnect(find, a);
    g_signal_handler_disconnect(find, b);
    webkit_find_controller_search_finish(find);
    g_object_unref(view);
}
unsafe extern "C" fn shut(_: P, _: P) {
    finish();
    gtk_widget_hide(BAR.get()[0]);
    if let Some(view) = front() {
        gtk_widget_grab_focus(view);
    }
}
unsafe extern "C" fn counted(_: P, n: u32, _: P) {
    let text = match n {
        0 => "No matches".to_owned(),
        1 => "1 match".into(),
        n if n >= MOST => format!("{MOST}+ matches"),
        n => format!("{n} matches"),
    };
    say(&text, n > 0);
}
unsafe extern "C" fn missing(_: P, _: P) {
    say("No matches", false);
}
unsafe extern "C" fn changed(entry: P, _: P) {
    finish();
    say("", false);
    let text = string(gtk_entry_get_text(entry));
    let Some(view) = front() else { return };
    if text.is_empty() {
        return;
    }
    let find = webkit_web_view_get_find_controller(view);
    let a = g_signal_connect_data(find, c"counted-matches".as_ptr(), counted as P, NIL, NIL, 0);
    let b = g_signal_connect_data(find, c"failed-to-find-text".as_ptr(), missing as P, NIL, NIL, 0);
    FOUND.set((g_object_ref(view), a, b));
    webkit_find_controller_count_matches(find, c(&text).as_ptr(), OPTIONS, MOST);
    webkit_find_controller_search(find, c(&text).as_ptr(), OPTIONS, MOST);
}
unsafe extern "C" fn next(_: P, _: P) {
    let view = FOUND.get().0;
    if !view.is_null() {
        webkit_find_controller_search_next(webkit_web_view_get_find_controller(view));
    }
}
unsafe extern "C" fn previous(_: P, _: P) {
    let view = FOUND.get().0;
    if !view.is_null() {
        webkit_find_controller_search_previous(webkit_web_view_get_find_controller(view));
    }
}

// ---- Reading mode
type Done = Box<dyn FnOnce(String)>;
unsafe extern "C" fn answered(view: P, result: P, data: P) {
    let done = Box::from_raw(data as *mut Done);
    let value = webkit_web_view_call_async_javascript_function_finish(view, result, NIL);
    let mut text = String::new();
    if !value.is_null() {
        let raw = jsc_value_to_string(value);
        text = string(raw);
        g_free(raw.cast());
        g_object_unref(value);
    }
    done(text);
}
// Loads code into a world of its own inside the page, where the page cannot reach it.
unsafe fn load(view: P, code: &str) {
    // WebKit forgets a world, and all that was loaded into it, unless something holds it.
    let manager = webkit_web_view_get_user_content_manager(view);
    if HELD.with_borrow_mut(|held| held.insert(manager as usize)) {
        webkit_user_content_manager_register_script_message_handler_in_world(manager, c"vzread".as_ptr(), c(WORLD).as_ptr());
    }
    ask(view, code, |_| {});
}
unsafe fn ask(view: P, body: &str, done: impl FnOnce(String) + 'static) {
    ask_in(view, c(WORLD).as_ptr(), body, done);
}
unsafe fn ask_in(view: P, world: Str, body: &str, done: impl FnOnce(String) + 'static) {
    let data = Box::into_raw(Box::new(Box::new(done) as Done));
    webkit_web_view_call_async_javascript_function(view, c(body).as_ptr(), -1, NIL, world, std::ptr::null(), NIL, answered, data.cast());
}
unsafe fn prepare(view: P) {
    // Asked from `globalThis`: the scripts declare these names inside this function too.
    load(view, concat!(
        "if (typeof globalThis.vzPage == 'undefined') {\n",
        include_str!("reader.js"),
        "\n",
        include_str!("../assets/mozilla/Readability-readerable.js"),
        "\nglobalThis.vzPage = vzPage; globalThis.isProbablyReaderable = isProbablyReaderable;\n}"
    ));
}
// The text size and the colour theme of the reading view.
fn setting() -> (i64, i64) {
    let text = std::fs::read_to_string(settings()).unwrap_or_default();
    let mut values = text.split_whitespace().filter_map(|v| v.parse().ok());
    let size: i64 = values.next().unwrap_or(20);
    let theme: i64 = values.next().unwrap_or(0);
    (size.clamp(14, 32), theme.clamp(0, 2))
}
fn settings() -> std::path::PathBuf {
    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_get_user_data_dir() -> Str;
    }
    // Asked from GLib, so that each profile has its own.
    std::path::PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/reading.txt")
}
unsafe fn read() {
    let Some(view) = front() else { return };
    prepare(view);
    // The article finder is only loaded when it is used.
    load(view, concat!(
        "if (typeof globalThis.Readability == 'undefined') {\n",
        include_str!("../assets/mozilla/Readability.js"),
        "\nglobalThis.Readability = Readability;\n}"
    ));
    let (size, theme) = setting();
    g_object_ref(view);
    ask(view, &format!("const open = vzPage.open(), now = vzPage.read({size},{theme}); return open ? 'closed' : String(now);"), move |open| unsafe {
        if open == "true" {
            gtk_widget_grab_focus(view);
            listen(view);
        } else {
            if open == "false" {
                extra::no_article();
            }
            g_object_unref(view);
        }
    });
}
// Keeps the size and colours that were chosen in the reading view.
unsafe fn listen(view: P) {
    ask(view, "const v = await vzPage.heard(); return [v.open, v.size, v.theme].join(' ');", move |heard| unsafe {
        let v: Vec<&str> = heard.split(' ').collect();
        if let [open, size, theme] = v[..] {
            if !size.is_empty() && !theme.is_empty() && !private() {
                let file = settings();
                if let Some(folder) = file.parent() {
                    let _ = std::fs::create_dir_all(folder);
                }
                let _ = std::fs::write(file, format!("{size} {theme}"));
            }
            if open == "true" {
                return listen(view);
            }
        }
        g_object_unref(view);
    });
}
unsafe extern "C" fn read_clicked(_: P, _: P) {
    read();
}
// Follows the page in front: closes the search on another tab, and shows the reading button.
unsafe extern "C" fn watch(_: P) -> i32 {
    let view = front();
    let searched = FOUND.get().0;
    if gtk_widget_get_visible(BAR.get()[0]) != 0 && (view.is_none() || (!searched.is_null() && view != Some(searched))) {
        shut(NIL, NIL);
    }
    let Some(view) = view else {
        gtk_widget_hide(BUTTON.get());
        translate::hide_button();
        LOOKED.with_borrow_mut(|l| *l = (0, String::new()));
        return 1;
    };
    if webkit_web_view_is_loading(view) != 0 {
        return 1;
    }
    let now = (view as usize, string(webkit_web_view_get_uri(view)));
    if LOOKED.with_borrow(|l| *l != now) {
        LOOKED.set(now);
        gtk_widget_hide(BUTTON.get());
        translate::hide_button();
        prepare(view);
        g_object_ref(view);
        ask(view, "return JSON.stringify(vzPage.look());", move |found| unsafe {
            let found: serde_json::Value = serde_json::from_str(&found).unwrap_or_default();
            if front() == Some(view) {
                if found["read"] == true {
                    gtk_widget_show(BUTTON.get());
                }
                translate::seen(view, found["lang"].as_str().unwrap_or_default(), found["on"] == true);
            }
            g_object_unref(view);
        });
    }
    1
}

// The keys of this file. `true` when the key was used.
pub unsafe fn key(k: u32, ctrl: bool, shift: bool) -> bool {
    let [bar, entry, _] = BAR.get();
    let searching = gtk_widget_get_visible(bar) != 0;
    match k {
        // Ctrl+F
        0x46 | 0x66 if ctrl => open(),
        // F3 and Ctrl+G
        0xffc0 | 0x47 | 0x67 if ctrl || k == 0xffc0 => {
            if !searching {
                open()
            } else if shift {
                previous(NIL, NIL)
            } else {
                next(NIL, NIL)
            }
        }
        // Escape
        0xff1b if searching => shut(NIL, NIL),
        // Enter in the search box
        0xff0d | 0xff8d if searching && gtk_widget_is_focus(entry) != 0 => {
            if shift {
                previous(NIL, NIL)
            } else {
                next(NIL, NIL)
            }
        }
        // F9
        0xffc6 => read(),
        // Ctrl+Shift+J opens the developer tools, which hold the console.
        0x4a | 0x6a if ctrl && shift => extra::tool(4),
        _ => return false,
    }
    true
}
