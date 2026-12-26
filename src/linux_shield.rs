// The Shield on Linux: what each page may load, what was stopped on it, and the panel that shows
// it. The web engine itself blocks with the filter from linux_lists.rs. It does not say what it
// blocked, so scripts report what did not load, and the lists tell which of that was an advert.
use super::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
};
#[path = "linux_lists.rs"]
pub mod lists;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_popdown(p: P);
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_content_manager_remove_all_filters(m: P);
    fn webkit_user_content_manager_register_script_message_handler_in_world(m: P, name: Str, world: Str) -> i32;
    fn webkit_user_content_manager_register_script_message_handler_with_reply(m: P, name: Str, world: Str) -> i32;
    fn webkit_script_message_reply_return_value(reply: P, value: P);
    fn webkit_user_script_new(source: Str, frames: i32, time: i32, allow: P, block: P) -> P;
    fn webkit_user_script_new_for_world(source: Str, frames: i32, time: i32, world: Str, allow: P, block: P) -> P;
    fn webkit_user_content_manager_add_script(m: P, script: P);
    fn webkit_user_content_manager_remove_script(m: P, script: P);
    fn webkit_user_script_unref(script: P);
    fn webkit_javascript_result_get_js_value(r: P) -> P;
    fn webkit_web_view_get_settings(w: P) -> P;
    fn webkit_settings_set_enable_javascript(s: P, on: i32);
    fn webkit_settings_set_auto_load_images(s: P, on: i32);
}
#[link(name = "javascriptcoregtk-4.1")]
extern "C" {
    fn jsc_value_is_string(v: P) -> i32;
    fn jsc_value_to_string(v: P) -> *mut c_char;
    fn jsc_value_get_context(v: P) -> P;
    fn jsc_value_new_string(context: P, s: Str) -> P;
}
// What a content manager has been given.
#[derive(Clone, Copy, PartialEq, Default)]
struct Gear {
    filter: usize,
    near: bool,
    script: usize,
}
struct Guard {
    view: P,
    url: String,
    host: String,
    log: BTreeMap<(String, String), u32>,
    // Rules that hide boxes on this page.
    hidden: HashSet<String>,
    // The person silenced this tab.
    muted: bool,
    gear: Gear,
}
thread_local! {
    // By content manager. Each view has its own.
    static GUARDS: RefCell<HashMap<usize, Guard>> = RefCell::default();
    // Hosts for which the person turned the Shield off. Kept until ViewZero closes.
    static FREE: RefCell<HashSet<String>> = RefCell::default();
    // The full filter, the small one that stands in for it, and the one for the local network.
    static FULL: Cell<P> = const { Cell::new(NIL) };
    static SMALL: Cell<P> = const { Cell::new(NIL) };
    static NEAR: Cell<P> = const { Cell::new(NIL) };
    static PREPARING: Cell<bool> = const { Cell::new(false) };
    // Reports that came before the lists were ready: view, page, address and kind.
    static EARLY: RefCell<Vec<(usize, String, String, String)>> = const { RefCell::new(vec![]) };
    // Pages that wait for the first filter.
    static WAITING: RefCell<Vec<u64>> = const { RefCell::new(vec![]) };
    static SCRIPT: Cell<P> = const { Cell::new(NIL) };
    // New for each start, so the small changes to pictures differ between starts.
    static SECRET: String = {
        let bytes = vault::store::random::<16>().unwrap_or_default();
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    };
    static PANEL: Cell<P> = const { Cell::new(NIL) };
    pub static COUNT: Cell<P> = const { Cell::new(NIL) };
}
unsafe fn manager_of(view: P) -> usize {
    webkit_web_view_get_user_content_manager(view) as usize
}

// ---- Filters
pub fn ready() -> bool {
    !NEAR.get().is_null() && !(FULL.get().is_null() && SMALL.get().is_null())
}
// Makes the filters if that has not begun. `id` is a page that waits for them.
pub unsafe fn prepare(id: Option<u64>) {
    WAITING.with_borrow_mut(|w| w.extend(id));
    if !PREPARING.replace(true) {
        lists::load();
    }
}
unsafe fn compile(name: &str, rules: &str, done: unsafe extern "C" fn(P, P, P)) {
    let path = format!("{}/viewzero/rules", string(g_get_user_cache_dir()));
    let store = webkit_user_content_filter_store_new(c(&path).as_ptr());
    let bytes = g_bytes_new(rules.as_ptr(), rules.len());
    webkit_user_content_filter_store_save(store, c(name).as_ptr(), bytes, NIL, done, NIL);
    g_bytes_unref(bytes);
    g_object_unref(store);
}
unsafe extern "C" fn small(store: P, result: P, _: P) {
    SMALL.set(webkit_user_content_filter_store_save_finish(store, result, NIL));
    next();
}
unsafe extern "C" fn near(store: P, result: P, _: P) {
    NEAR.set(webkit_user_content_filter_store_save_finish(store, result, NIL));
    next();
}
// From linux_lists.rs: the full filter, or nothing while it is still being made.
pub unsafe fn arrived(filter: P) {
    if !filter.is_null() {
        catch_up();
        // The old one stays in memory for as long as a page uses it.
        let old = FULL.replace(filter);
        arrange_all();
        if !old.is_null() {
            webkit_user_content_filter_unref(old);
        }
    }
    next();
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_user_content_filter_unref(f: P);
}
unsafe fn next() {
    thread_local!(static TRIED: Cell<(bool, bool)> = const { Cell::new((false, false)) });
    let (a, b) = TRIED.get();
    if FULL.get().is_null() && SMALL.get().is_null() && !a {
        TRIED.set((true, b));
        return compile("shield", &crate::shield::webkit_rules(), small);
    }
    if NEAR.get().is_null() && !b {
        TRIED.set((a, true));
        return compile("near", &sites::nearby_rules(), near);
    }
    let waiting = WAITING.with_borrow_mut(std::mem::take);
    if !ready() {
        // Never opens a page without protection.
        for id in waiting {
            dispatch(Event::Failed(id));
        }
        return;
    }
    start_engine();
    for id in waiting {
        make_view(id);
    }
}

// ---- What each page gets
pub fn enabled(host: &str) -> bool {
    FREE.with_borrow(|f| !f.contains(host))
}
// Whether the Shield is on for the page in this view.
pub unsafe fn guards(view: P) -> bool {
    let manager = manager_of(view);
    GUARDS.with_borrow(|all| all.get(&manager).is_none_or(|g| enabled(&g.host)))
}
// The page script of Windows, which takes the adverts out of YouTube, with a part for Linux.
unsafe fn script() -> P {
    if SCRIPT.get().is_null() {
        let fingers = if vault::page::pref("fingers", false) { "true" } else { "false" };
        let code = include_str!("start.js")
            .replace("// LINUX", include_str!("linux_start.js"))
            .replace("SECRET", &SECRET.with(Clone::clone))
            .replace("FINGERS", fingers)
            .replace("EXEMPT", "[]");
        SCRIPT.set(webkit_user_script_new(c(&code).as_ptr(), 0, 0, NIL, NIL));
    }
    SCRIPT.get()
}
// Gives a view what its address needs. Called when a page starts to load, before anything on it.
unsafe fn arrange(manager: usize) {
    let Some((view, url, host, muted, now)) = GUARDS.with_borrow(|all| all.get(&manager).map(|g| (g.view, g.url.clone(), g.host.clone(), g.muted, g.gear))) else { return };
    let on = enabled(&host);
    let filter = if !on { NIL } else if FULL.get().is_null() { SMALL.get() } else { FULL.get() };
    let gear = Gear {
        filter: filter as usize,
        near: !sites::nearby(&host) && sites::of(&url, "network") != Some(true),
        script: if on { script() as usize } else { 0 },
    };
    let m = manager as P;
    if (gear.filter, gear.near) != (now.filter, now.near) {
        webkit_user_content_manager_remove_all_filters(m);
        if gear.filter != 0 {
            webkit_user_content_manager_add_filter(m, filter);
        }
        if gear.near && !NEAR.get().is_null() {
            webkit_user_content_manager_add_filter(m, NEAR.get());
        }
    }
    if gear.script != now.script {
        if now.script != 0 {
            webkit_user_content_manager_remove_script(m, now.script as P);
        }
        if gear.script != 0 {
            webkit_user_content_manager_add_script(m, gear.script as P);
        }
    }
    GUARDS.with_borrow_mut(|all| all.get_mut(&manager).map(|g| g.gear = gear));
    let settings = webkit_web_view_get_settings(view);
    webkit_settings_set_enable_javascript(settings, (sites::of(&url, "javascript") != Some(false)) as i32);
    webkit_settings_set_auto_load_images(settings, (sites::of(&url, "images") != Some(false)) as i32);
    webkit_web_view_set_is_muted(view, (muted || sites::of(&url, "sound") == Some(false)) as i32);
}
pub unsafe fn arrange_all() {
    for manager in GUARDS.with_borrow(|all| all.keys().copied().collect::<Vec<_>>()) {
        arrange(manager);
    }
}
pub fn mute(view: P, on: bool) {
    let manager = unsafe { manager_of(view) };
    GUARDS.with_borrow_mut(|all| all.get_mut(&manager).map(|g| g.muted = on));
    unsafe { arrange(manager) };
}
// The address a view is about to show. An empty tab keeps what it was given.
unsafe fn place(manager: usize, url: &str) {
    if allowed(url) {
        GUARDS.with_borrow_mut(|all| {
            if let Some(g) = all.get_mut(&manager) {
                (g.url, g.host) = (url.into(), crate::rules::hostname(url));
            }
        });
        arrange(manager);
    }
}
unsafe extern "C" fn loading(view: P, event: i32, _: P) {
    ext::run::loading(view, event);
    let manager = manager_of(view);
    if event == 0 {
        // A new page starts from zero.
        GUARDS.with_borrow_mut(|all| {
            if let Some(g) = all.get_mut(&manager) {
                g.log.clear();
                g.hidden.clear();
            }
        });
        show_count();
    }
    if event < 3 {
        place(manager, &string(webkit_web_view_get_uri(view)));
    }
}
// Builds the page script again after a switch changed. It takes effect on the next page.
pub unsafe fn renew_script() {
    let old = SCRIPT.replace(NIL);
    arrange_all();
    if !old.is_null() {
        webkit_user_script_unref(old);
    }
}
// Scripts and styles of extensions.
pub unsafe fn refresh() {
    for manager in GUARDS.with_borrow(|all| all.keys().copied().collect::<Vec<_>>()) {
        ext::apply(manager as P);
    }
}
const WORLD: &std::ffi::CStr = c"ViewZeroShield";
unsafe fn add(manager: P, source: &str, time: i32) {
    let script = webkit_user_script_new_for_world(c(source).as_ptr(), 0, time, WORLD.as_ptr(), NIL, NIL);
    webkit_user_content_manager_add_script(manager, script);
    webkit_user_script_unref(script);
}
// Called for each new view, with the address that explains it.
pub unsafe fn watch(view: P, url: &str) {
    let m = webkit_web_view_get_user_content_manager(view);
    GUARDS.with_borrow_mut(|all| {
        all.insert(m as usize, Guard { view, url: String::new(), host: String::new(), log: BTreeMap::new(), hidden: HashSet::new(), muted: false, gear: Gear::default() })
    });
    on(view, "load-changed", loading as P, 0);
    for (name, f) in [("vzshield", reported as P), ("vzclick", clicked as P)] {
        on(m, &format!("script-message-received::{name}"), f, 0);
        webkit_user_content_manager_register_script_message_handler_in_world(m, c(name).as_ptr(), WORLD.as_ptr());
    }
    on(m, "script-message-with-reply-received::vzboxes", boxes as P, 0);
    webkit_user_content_manager_register_script_message_handler_with_reply(m, c"vzboxes".as_ptr(), WORLD.as_ptr());
    add(m, &include_str!("linux_report.js").replace("SECRET", &SECRET.with(Clone::clone)), 0);
    add(m, include_str!("linux_clicks.js"), 0);
    add(m, &format!("{}\n{}", include_str!("boxes.js"), include_str!("linux_boxes.js")), 0);
    ext::apply(m);
    arrange(m as usize);
    place(m as usize, url);
}
pub unsafe fn forget(view: P) {
    let manager = manager_of(view);
    GUARDS.with_borrow_mut(|all| all.remove(&manager));
    ext::run::forget(view, manager as P);
}

// ---- Reports from pages
unsafe fn message(value: P) -> Option<String> {
    if value.is_null() || jsc_value_is_string(value) == 0 {
        return None;
    }
    let p = jsc_value_to_string(value);
    let s = string(p);
    g_free(p.cast());
    Some(s)
}
unsafe extern "C" fn reported(manager: P, result: P, _: P) {
    let Some(text) = message(webkit_javascript_result_get_js_value(result)) else { return };
    let Ok((url, kind)) = serde_json::from_str::<(String, String)>(&text) else { return };
    let Some((view, page, host)) = GUARDS.with_borrow(|all| all.get(&(manager as usize)).map(|g| (g.view, g.url.clone(), g.host.clone()))) else { return };
    let target = crate::rules::hostname(&url);
    if sites::nearby(&target) && !sites::nearby(&host) {
        // Frames report when they load, too, and then nothing was stopped.
        if sites::of(&page, "network").is_none() {
            sites::stopped(view, &page);
        }
    } else if !lists::ready() {
        EARLY.with_borrow_mut(|e| {
            if e.len() < 500 {
                e.push((manager as usize, page, url, kind));
            }
        });
    } else if enabled(&host) && lists::matches(&url, &page, &kind) {
        count(manager as usize, target, &kind);
    }
}
// Counts what was reported before the lists were ready.
fn catch_up() {
    for (manager, page, url, kind) in EARLY.take() {
        let same = GUARDS.with_borrow(|all| all.get(&manager).is_some_and(|g| g.url == page && enabled(&g.host)));
        if same && lists::matches(&url, &page, &kind) {
            count(manager, crate::rules::hostname(&url), &kind);
        }
    }
}
fn count(manager: usize, host: String, kind: &str) {
    if host.is_empty() {
        return;
    }
    GUARDS.with_borrow_mut(|all| {
        if let Some(g) = all.get_mut(&manager) {
            let mut key = (host, kind.to_owned());
            if g.log.len() >= 200 && !g.log.contains_key(&key) {
                key = ("Other domains".into(), "other".into());
            }
            *g.log.entry(key).or_default() += 1;
        }
    });
    unsafe { show_count() };
}
// Counts a new tab that was stopped.
pub unsafe fn note(view: P, url: &str) {
    count(manager_of(view), crate::rules::hostname(url), "popup");
}
unsafe extern "C" fn clicked(manager: P, result: P, _: P) {
    if let Some(report) = message(webkit_javascript_result_get_js_value(result)) {
        extra::page_click(manager, &report);
    }
}
// Names of boxes from a page. The answer is the rules that hide them, or nothing to stop looking.
unsafe extern "C" fn boxes(manager: P, value: P, reply: P, _: P) -> i32 {
    if !lists::ready() {
        let v = jsc_value_new_string(jsc_value_get_context(value), c"wait".as_ptr());
        webkit_script_message_reply_return_value(reply, v);
        g_object_unref(v);
        return 1;
    }
    let answer = (|| {
        let (url, classes, ids) = serde_json::from_str::<(String, Vec<String>, Vec<String>)>(&message(value)?).ok()?;
        let on = GUARDS.with_borrow(|all| all.get(&(manager as usize)).is_some_and(|g| enabled(&g.host)));
        if !on || !vault::page::pref("hide", true) {
            return None;
        }
        let rules = lists::selectors(&url, &classes, &ids);
        GUARDS.with_borrow_mut(|all| all.get_mut(&(manager as usize)).map(|g| g.hidden.extend(rules.iter().cloned())));
        serde_json::to_string(&rules).ok()
    })()
    .unwrap_or_default();
    let v = jsc_value_new_string(jsc_value_get_context(value), c(&answer).as_ptr());
    webkit_script_message_reply_return_value(reply, v);
    g_object_unref(v);
    1
}

// ---- The panel
// The blocked domains of the page in front, the most blocked first.
fn front<T>(f: impl FnOnce(&Guard) -> T) -> Option<T> {
    let manager = unsafe { manager_of(extra::front_view()?) };
    GUARDS.with_borrow(|all| all.get(&manager).map(f))
}
pub unsafe fn show_count() {
    let total: u32 = front(|g| g.log.values().sum()).unwrap_or(0);
    if !COUNT.get().is_null() {
        gtk_label_set_text(COUNT.get(), c(&total.to_string()).as_ptr());
    }
}
unsafe extern "C" fn done(_: P, popover: P) {
    gtk_popover_popdown(popover);
}
// Turns the Shield off or on for this site, and loads the page again.
unsafe extern "C" fn toggle(_: P, popover: P) {
    gtk_popover_popdown(popover);
    let Some(view) = extra::front_view() else { return };
    let host = front(|g| g.host.clone()).unwrap_or_default();
    if host.is_empty() {
        return;
    }
    FREE.with_borrow_mut(|f| {
        if !f.remove(&host) {
            f.insert(host);
        }
    });
    arrange_all();
    webkit_web_view_reload(view);
}
unsafe extern "C" fn settings(_: P, popover: P) {
    gtk_popover_popdown(popover);
    vault::page::go("Shields");
}
unsafe fn text(parent: P, words: &str, name: &str) -> P {
    let label = gtk_label_new(c(words).as_ptr());
    gtk_widget_set_name(label, c(name).as_ptr());
    gtk_label_set_xalign(label, 0.0);
    gtk_box_pack_start(parent, label, 0, 0, 0);
    label
}
// The same layout as the Shield panel on Windows.
pub unsafe extern "C" fn panel(button: P, _: P) {
    // The panel is built again each time, so it shows the present state.
    if !PANEL.get().is_null() {
        gtk_widget_destroy(PANEL.get());
    }
    let popover = gtk_popover_new(button);
    PANEL.set(popover);
    gtk_widget_set_name(popover, c"panel".as_ptr());
    let body = gtk_box_new(1, 8);
    gtk_widget_set_size_request(body, 340, -1);
    let head = gtk_box_new(0, 8);
    text(head, "ViewZero Shield", "heading");
    let close = gtk_button_new_with_label(c"Done".as_ptr());
    on(close, "clicked", done as P, popover as usize);
    gtk_box_pack_end(head, close, 0, 0, 0);
    gtk_box_pack_start(body, head, 0, 0, 0);
    let card = gtk_box_new(1, 4);
    gtk_widget_set_name(card, c"card".as_ptr());
    let (host, mut rows, hidden) = front(|g| (g.host.clone(), g.log.iter().map(|(k, n)| (*n, k.0.clone(), k.1.clone())).collect::<Vec<_>>(), g.hidden.len())).unwrap_or_default();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    let total: u32 = rows.iter().map(|r| r.0).sum();
    let on_here = enabled(&host);
    let line = gtk_box_new(0, 8);
    text(line, if host.is_empty() { "Protection ready" } else { &host }, "strong");
    if !host.is_empty() {
        let switch = gtk_button_new_with_label(if on_here { c"On" } else { c"Off" }.as_ptr());
        gtk_widget_set_name(switch, if on_here { c"main" } else { c"soft" }.as_ptr());
        gtk_widget_set_tooltip_text(switch, c"Turn the Shield on or off for this site".as_ptr());
        on(switch, "clicked", toggle as P, popover as usize);
        gtk_box_pack_end(line, switch, 0, 0, 0);
    }
    gtk_box_pack_start(card, line, 0, 0, 0);
    text(card, &format!("{total} blocked"), "big");
    text(card, &format!("Network requests   ·   {hidden} hide rules"), "keys");
    gtk_box_pack_start(body, card, 0, 0, 0);
    text(body, "Blocked domains", "strong");
    if rows.is_empty() {
        text(body, "No blocked requests on this page.", "keys");
    }
    for (n, host, kind) in rows.iter().take(8) {
        let line = gtk_box_new(0, 8);
        text(line, &host.chars().take(34).collect::<String>(), "keys");
        for words in [n.to_string(), kind.clone()] {
            let label = gtk_label_new(c(&words).as_ptr());
            gtk_widget_set_name(label, c"keys".as_ptr());
            gtk_box_pack_end(line, label, 0, 0, 4);
        }
        gtk_box_pack_start(body, line, 0, 0, 0);
    }
    let more = gtk_button_new_with_label(c"Filter lists and settings".as_ptr());
    gtk_widget_set_name(more, c"item".as_ptr());
    on(more, "clicked", settings as P, popover as usize);
    gtk_box_pack_start(body, more, 0, 0, 0);
    gtk_container_add(popover, body);
    gtk_widget_show_all(body);
    extra::show_panel(popover);
}
// "Site and Shields settings" were cleared: the Shield is on everywhere again.
pub fn forget_choices() {
    FREE.with_borrow_mut(HashSet::clear);
    unsafe { arrange_all() };
}
