// What each site may do, what it stores on this PC, and its certificate, as in permit.rs on
// Windows. Private windows keep their choices in memory.
use super::*;
use std::{cell::RefCell, collections::HashMap, time::Instant};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_get_visible(w: P) -> i32;
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_popdown(p: P);
    fn gtk_label_set_line_wrap(l: P, on: i32);
    fn gtk_label_set_line_wrap_mode(l: P, mode: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
    fn gtk_label_set_selectable(l: P, on: i32);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_get(p: P, name: Str, ...);
    fn g_object_ref(p: P) -> P;
    fn g_type_check_instance_is_a(p: P, kind: usize) -> i32;
}
#[repr(C)]
struct List {
    data: P,
    next: *mut List,
    prev: *mut List,
}
#[repr(C)]
struct Bytes {
    data: *const u8,
    len: u32,
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_list_free(l: *mut List);
    fn g_list_length(l: *mut List) -> u32;
    fn g_list_free_full(l: *mut List, free: unsafe extern "C" fn(P));
    fn g_list_append(l: *mut List, data: P) -> *mut List;
    fn g_byte_array_unref(b: *mut Bytes);
    fn g_compute_checksum_for_data(kind: i32, data: *const u8, n: usize) -> *mut c_char;
    fn g_idle_add(f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
#[link(name = "soup-3.0")]
extern "C" {
    fn soup_cookie_free(c: P);
}
extern "C" {
    fn dlsym(library: P, name: Str) -> P;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_get_website_data_manager(c: P) -> P;
    fn webkit_website_data_manager_fetch(m: P, types: u32, cancel: P, cb: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_website_data_manager_fetch_finish(m: P, r: P, e: P) -> *mut List;
    fn webkit_website_data_manager_remove(m: P, types: u32, list: *mut List, cancel: P, cb: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_website_data_get_name(d: P) -> Str;
    fn webkit_website_data_get_size(d: P, types: u32) -> u64;
    fn webkit_website_data_unref(d: P);
    fn webkit_cookie_manager_get_cookies(m: P, uri: Str, cancel: P, cb: unsafe extern "C" fn(P, P, P), data: P);
    fn webkit_cookie_manager_get_cookies_finish(m: P, r: P, e: P) -> *mut List;
    fn webkit_web_view_get_tls_info(w: P, certificate: *mut P, errors: *mut u32) -> i32;
    fn webkit_permission_request_allow(p: P);
    fn webkit_geolocation_permission_request_get_type() -> usize;
    fn webkit_notification_permission_request_get_type() -> usize;
    fn webkit_pointer_lock_permission_request_get_type() -> usize;
    fn webkit_device_info_permission_request_get_type() -> usize;
    fn webkit_user_media_permission_request_get_type() -> usize;
    fn webkit_user_media_permission_is_for_audio_device(p: P) -> i32;
    fn webkit_user_media_permission_is_for_video_device(p: P) -> i32;
    fn webkit_user_media_permission_is_for_display_device(p: P) -> i32;
}
pub struct Kind {
    pub key: &'static str,
    pub label: &'static str,
    // What happens without a choice.
    pub usual: &'static str,
    // How a question about it is worded. Empty when it is never asked.
    ask: &'static str,
}
const fn kind(key: &'static str, label: &'static str, usual: &'static str, ask: &'static str) -> Kind {
    Kind { key, label, usual, ask }
}
// The kinds of Windows that this web engine has. It has no way for a site to change files, move
// windows, use MIDI devices, list fonts, read motion sensors or reach programs on this PC.
pub const KINDS: [Kind; 13] = [
    kind("location", "Location", "Ask", "know your location"),
    kind("camera", "Camera", "Ask", "use your camera"),
    kind("microphone", "Microphone", "Ask", "use your microphone"),
    kind("screen", "Screen sharing", "Ask", "record your screen"),
    kind("clipboard", "Clipboard", "Ask", "read your clipboard"),
    kind("downloads", "Automatic downloads", "Ask", "download several files"),
    kind("network", "Local network", "Ask", "connect to devices on your network, such as your router"),
    kind("notifications", "Notifications", "Block", ""),
    kind("autoplay", "Autoplay", "Block", ""),
    kind("javascript", "JavaScript", "Allow", ""),
    kind("images", "Images", "Allow", ""),
    kind("sound", "Sound", "Allow", ""),
    kind("popups", "Pop-ups", "Automatic", ""),
];

// ---- Choices, one "site, kind, yes or no" per line.
type Choices = HashMap<(String, String), bool>;
thread_local! {
    static CHOICES: RefCell<Option<Choices>> = const { RefCell::new(None) };
}
fn parse(text: &str) -> Choices {
    let mut out = Choices::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(site), Some(what), Some(answer)) = (parts.next(), parts.next(), parts.next()) else { continue };
        // Before 0.5.8 the words of the question were kept, and one answer could hold two.
        for what in what.split(" and ") {
            if what == "password" {
                out.insert((site.into(), what.into()), answer == "yes");
            } else if let Some(k) = KINDS.iter().find(|k| k.key == what || !k.ask.is_empty() && k.ask == what) {
                out.insert((site.into(), k.key.into()), answer == "yes");
            }
        }
    }
    out
}
fn text_of(all: &Choices) -> String {
    let mut lines: Vec<String> = all.iter().map(|((s, k), yes)| format!("{s}\t{k}\t{}\n", if *yes { "yes" } else { "no" })).collect();
    lines.sort();
    lines.concat()
}
fn with<T>(f: impl FnOnce(&Choices) -> T) -> T {
    CHOICES.with_borrow_mut(|c| f(c.get_or_insert_with(|| if private() { Choices::new() } else { parse(&files::read("permissions.txt")) })))
}
// The scheme, host and port that a choice belongs to.
pub fn site(url: &str) -> Option<String> {
    allowed(url).then(|| url::Url::parse(url).ok())?.map(|u| u.origin().ascii_serialization())
}
pub fn name(site: &str) -> &str {
    site.split_once("://").map_or(site, |s| s.1)
}
pub fn choice(site: &str, key: &str) -> Option<bool> {
    with(|all| all.get(&(site.to_owned(), key.to_owned())).copied())
}
pub fn of(url: &str, key: &str) -> Option<bool> {
    choice(&site(url)?, key)
}
fn edit(f: impl Fn(&mut Choices)) {
    if private() {
        with(|_| ());
        CHOICES.with_borrow_mut(|c| c.as_mut().map(f));
        return;
    }
    // Another window may have changed the file meanwhile.
    files::change("permissions.txt", |old| {
        let mut all = parse(old);
        f(&mut all);
        let text = text_of(&all);
        CHOICES.set(Some(all));
        text
    });
}
pub fn choose(site: &str, key: &str, answer: Option<bool>) {
    edit(|all| {
        let at = (site.to_owned(), key.to_owned());
        match answer {
            Some(yes) => all.insert(at, yes),
            None => all.remove(&at),
        };
    });
    unsafe { shield::arrange_all() };
}
pub fn forget() {
    edit(|all| all.clear());
    unsafe { shield::arrange_all() };
}
pub fn count() -> usize {
    with(|all| all.len())
}
fn listed() -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = vec![];
    with(|all| {
        for (site, _) in all.keys() {
            match out.iter_mut().find(|o| o.0 == *site) {
                Some(o) => o.1 += 1,
                None => out.push((site.clone(), 1)),
            }
        }
    });
    out.sort();
    out
}

// ---- Questions
// Asks once and remembers. `keys` can be the camera and the microphone together.
unsafe fn settle(site: &str, keys: &[&'static str]) -> bool {
    let kinds: Vec<&Kind> = keys.iter().filter_map(|k| KINDS.iter().find(|x| x.key == *k)).collect();
    let open: Vec<&&Kind> = kinds.iter().filter(|k| choice(site, k.key).is_none()).collect();
    if kinds.iter().any(|k| choice(site, k.key) == Some(false)) || kinds.is_empty() {
        return false;
    }
    if open.is_empty() {
        return true;
    }
    if open.iter().any(|k| k.ask.is_empty()) || !vault::page::pref("ask", true) {
        return false;
    }
    let what: Vec<&str> = open.iter().map(|k| k.ask).collect();
    let yes = ask::ask(
        &format!("Allow {} to {}?\n\nViewZero remembers your answer. You can change it with the button at the left of the address.", name(site), what.join(" and ")),
        "Allow",
        "Block",
        ask::Kind::Careful,
    );
    for k in open {
        choose(site, k.key, Some(yes));
    }
    yes
}
thread_local! {
    static ASKING: RefCell<Vec<(P, P, Vec<&'static str>)>> = const { RefCell::new(vec![]) };
    // Sites whose requests to the local network were stopped.
    static NEARBY: RefCell<Vec<(P, String)>> = const { RefCell::new(vec![]) };
}
unsafe fn is(r: P, kind: usize) -> bool {
    g_type_check_instance_is_a(r, kind) != 0
}
pub unsafe extern "C" fn permission(w: P, r: P, _: P) -> i32 {
    let url = string(webkit_web_view_get_uri(w));
    let known = |key: &str| of(&url, key) == Some(true);
    let mut keys = vec![];
    // Not in every version of the web engine that ViewZero runs on.
    let clipboard = dlsym(NIL, c"webkit_clipboard_permission_request_get_type".as_ptr());
    if is(r, webkit_geolocation_permission_request_get_type()) {
        keys.push("location");
    } else if is(r, webkit_user_media_permission_request_get_type()) {
        if webkit_user_media_permission_is_for_display_device(r) != 0 {
            keys.push("screen");
        } else {
            if webkit_user_media_permission_is_for_video_device(r) != 0 {
                keys.push("camera");
            }
            if webkit_user_media_permission_is_for_audio_device(r) != 0 {
                keys.push("microphone");
            }
        }
    } else if is(r, webkit_notification_permission_request_get_type()) {
        keys.push("notifications");
    } else if !clipboard.is_null() && is(r, std::mem::transmute::<P, unsafe extern "C" fn() -> usize>(clipboard)()) {
        keys.push("clipboard");
    } else if is(r, webkit_pointer_lock_permission_request_get_type()) && extra::front_view() == Some(w)
        || is(r, webkit_device_info_permission_request_get_type()) && (known("camera") || known("microphone"))
    {
        // Games hold the mouse, and Escape gives it back. Names of devices follow the devices.
        webkit_permission_request_allow(r);
        return 1;
    }
    if keys.is_empty() || extra::front_view() != Some(w) {
        webkit_permission_request_deny(r);
        return 1;
    }
    // Ask outside this callback, because a dialog runs its own event loop.
    ASKING.with_borrow_mut(|q| q.push((g_object_ref(r), g_object_ref(w), keys)));
    g_idle_add(answer, NIL);
    1
}
unsafe extern "C" fn answer(_: P) -> i32 {
    for (request, w, keys) in ASKING.take() {
        // Only a page that nobody on the way can change may ask.
        let yes = extra::front_view() == Some(w) && crate::rules::origin(&string(webkit_web_view_get_uri(w))).is_some_and(|s| settle(&s, &keys));
        if yes {
            webkit_permission_request_allow(request);
        } else {
            webkit_permission_request_deny(request);
        }
        g_object_unref(request);
        g_object_unref(w);
    }
    for (w, s) in NEARBY.take() {
        let here = |w| extra::front_view() == Some(w) && site(&string(webkit_web_view_get_uri(w))).as_deref() == Some(&s);
        if here(w) && choice(&s, "network").is_none() && settle(&s, &["network"]) && here(w) {
            webkit_web_view_reload(w);
        }
    }
    0
}
// Addresses of this PC and of devices in the same network.
pub fn nearby(host: &str) -> bool {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(a) = bare.parse::<Ipv4Addr>() {
        return a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified();
    }
    if let Ok(a) = bare.parse::<Ipv6Addr>() {
        let first = a.segments()[0];
        return a.is_loopback() || a.is_unspecified() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80;
    }
    host == "localhost" || [".localhost", ".local", ".home.arpa"].iter().any(|s| host.ends_with(s))
}
// The same addresses as a filter for the web engine. The page itself may be any address.
pub fn nearby_rules() -> String {
    const PLACES: [&str; 13] = [
        "127\\\\.[0-9]+\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "10\\\\.[0-9]+\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "192\\\\.168\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "169\\\\.254\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "172\\\\.1[6-9]\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "172\\\\.2[0-9]\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "172\\\\.3[01]\\\\.[0-9]+\\\\.[0-9]+[:/]",
        "0\\\\.0\\\\.0\\\\.0[:/]",
        "localhost[:/]",
        "[^/:]+\\\\.localhost[:/]",
        "[^/:]+\\\\.local[:/]",
        "[^/:]+\\\\.home\\\\.arpa[:/]",
        "\\\\[(::1?|f[cd][0-9a-f]+:[0-9a-f:]*|fe[89ab][0-9a-f]:[0-9a-f:]*)\\\\]",
    ];
    let mut rules = vec![];
    for place in PLACES {
        // The web engine does not know the sign for "one of these".
        let forms: Vec<String> = match place.split_once('(') {
            Some((start, rest)) => {
                let (middle, end) = rest.split_once(')').unwrap_or((rest, ""));
                middle.split('|').map(|m| format!("{start}{m}{end}")).collect()
            }
            None => vec![place.into()],
        };
        for form in forms {
            for only in [
                r#""resource-type":["image","style-sheet","script","font","raw","svg-document","media"]"#,
                r#""resource-type":["document"],"load-context":["child-frame"]"#,
            ] {
                rules.push(format!(r#"{{"trigger":{{"url-filter":"^[a-z]+://{form}",{only}}},"action":{{"type":"block"}}}}"#));
            }
        }
    }
    format!("[{}]", rules.join(","))
}
// A page of the internet tried to reach something near, and the web engine stopped it.
pub unsafe fn stopped(w: P, url: &str) {
    let Some(s) = site(url) else { return };
    if choice(&s, "network").is_some() || !vault::page::pref("ask", true) || extra::front_view() != Some(w) {
        return;
    }
    let new = NEARBY.with_borrow_mut(|n| {
        let new = !n.iter().any(|x| x.1 == s);
        if new {
            n.push((w, s));
        }
        new
    });
    if new {
        g_idle_add(answer, NIL);
    }
}

// ---- Automatic downloads
thread_local! {
    // When each page last saved a file without a new click.
    static SAVED: RefCell<HashMap<usize, Instant>> = RefCell::default();
}
// One file for each click is free. More of them need the person's word.
pub unsafe fn may_download(w: P, clicked: Option<Instant>) -> bool {
    let Some(s) = site(&string(webkit_web_view_get_uri(w))) else { return true };
    let last = SAVED.with_borrow_mut(|all| all.insert(w as usize, Instant::now()));
    match (choice(&s, "downloads"), last) {
        (Some(answer), _) => answer,
        (None, None) => true,
        (None, Some(last)) if clicked.is_some_and(|c| c > last) => true,
        _ => settle(&s, &["downloads"]),
    }
}
pub fn closed(w: P) {
    SAVED.with_borrow_mut(|all| all.remove(&(w as usize)));
}

// ---- What a site keeps on this PC
#[derive(Clone, Default)]
struct Usage {
    cookies: Option<u32>,
    bytes: Option<u64>,
}
thread_local! {
    // The site whose settings are open, and what is known about it.
    static SITE: RefCell<Option<String>> = const { RefCell::new(None) };
    static USAGE: RefCell<Usage> = RefCell::default();
}
// Storage of pages, cookies, device ids, workers and their caches. Then the disk cache.
const KEPT: u32 = 16 | 32 | 64 | 256 | 512 | 4096 | 8192;
const DISK: u32 = 2;
unsafe fn manager() -> P {
    let context = if CONTEXT.get().is_null() { webkit_web_context_get_default() } else { CONTEXT.get() };
    webkit_web_context_get_website_data_manager(context)
}
fn mine(host: &str, name: &str) -> bool {
    !name.is_empty() && (host == name || host.strip_suffix(name).is_some_and(|r| r.ends_with('.')))
}
fn host() -> String {
    SITE.with_borrow(|s| s.as_deref().map(crate::rules::hostname)).unwrap_or_default()
}
unsafe fn each(list: *mut List, mut f: impl FnMut(P)) {
    let mut at = list;
    while !at.is_null() {
        f((*at).data);
        at = (*at).next;
    }
}
unsafe extern "C" fn fetched(m: P, r: P, remove: P) {
    let all = webkit_website_data_manager_fetch_finish(m, r, NIL);
    let host = host();
    let mut bytes = 0;
    let mut chosen: *mut List = std::ptr::null_mut();
    each(all, |d| {
        if mine(&host, &string(webkit_website_data_get_name(d))) {
            bytes += webkit_website_data_get_size(d, KEPT | DISK);
            chosen = g_list_append(chosen, d);
        }
    });
    if remove.is_null() {
        USAGE.with_borrow_mut(|u| u.bytes = Some(bytes));
        shown();
    } else if chosen.is_null() {
        measure();
    } else {
        webkit_website_data_manager_remove(m, KEPT | DISK, chosen, NIL, removed, NIL);
    }
    g_list_free(chosen);
    g_list_free_full(all, webkit_website_data_unref);
}
unsafe extern "C" fn removed(_: P, _: P, _: P) {
    measure();
}
unsafe extern "C" fn counted(m: P, r: P, _: P) {
    let list = webkit_cookie_manager_get_cookies_finish(m, r, NIL);
    USAGE.with_borrow_mut(|u| u.cookies = Some(g_list_length(list)));
    g_list_free_full(list, soup_cookie_free);
    shown();
}
unsafe fn measure() {
    let Some(s) = SITE.with_borrow(Clone::clone) else { return };
    webkit_website_data_manager_fetch(manager(), KEPT | DISK, NIL, fetched, NIL);
    let context = if CONTEXT.get().is_null() { webkit_web_context_get_default() } else { CONTEXT.get() };
    webkit_cookie_manager_get_cookies(webkit_web_context_get_cookie_manager(context), c(&s).as_ptr(), NIL, counted, NIL);
}
unsafe fn shown() {
    vault::page::redraw("Privacy");
    if TAB.get() == 2 && !MENU.get().is_null() && gtk_widget_get_visible(MENU.get()) != 0 {
        fill(2);
    }
}
unsafe fn look(site: Option<String>) {
    SITE.set(site);
    USAGE.take();
    measure();
}
unsafe fn delete() {
    webkit_website_data_manager_fetch(manager(), KEPT | DISK, NIL, fetched, 1 as P);
}
fn size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} bytes"),
        1000..=999_999 => format!("{:.1} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}
fn used() -> String {
    let u = USAGE.with_borrow(Clone::clone);
    let cookies = |n| if n == 1 { "1 cookie".into() } else { format!("{n} cookies") };
    match (u.cookies, u.bytes) {
        (Some(n), Some(b)) if b > 0 => format!("{}   ·   {} of other data", cookies(n), size(b)),
        (Some(n), _) => cookies(n),
        _ => "Counting…".into(),
    }
}

// ---- The page "Site settings"
pub enum Act {
    Open(Option<String>),
    Set(&'static str, Option<bool>),
    Reset,
    Delete,
}
pub struct Row {
    pub title: String,
    pub detail: String,
    pub buttons: Vec<(&'static str, bool, Act)>,
}
pub fn heading() -> String {
    SITE.with_borrow(|s| s.as_deref().map_or("Site permissions".into(), |s| name(s).to_owned()))
}
// Leaves the settings of one site. False when the list of sites was open.
pub fn close() -> bool {
    SITE.take().is_some()
}
pub fn rows() -> Vec<Row> {
    let row = |title: &str, detail: String, buttons| Row { title: title.into(), detail, buttons };
    let Some(site) = SITE.with_borrow(Clone::clone) else {
        let mut out: Vec<Row> = listed()
            .into_iter()
            .map(|(s, n)| row(name(&s), format!("{n} {}", if n == 1 { "choice" } else { "choices" }), vec![("Open", false, Act::Open(Some(s.clone())))]))
            .collect();
        if out.is_empty() {
            out.push(row("No site has settings of its own yet", "Open one with the button at the left of the address.".into(), vec![]));
        }
        return out;
    };
    let mut out = vec![
        row("Cookies and site data", used(), vec![("Delete data", false, Act::Delete)]),
        row("Permissions", "Changes to JavaScript and images apply after you reload the page.".into(), vec![("Reset all", false, Act::Reset)]),
    ];
    for k in &KINDS {
        let now = choice(&site, k.key);
        // A usual value that is also a choice does not need a button of its own.
        let usual = match k.usual {
            "Allow" => Some(true),
            "Block" => Some(false),
            _ => None,
        };
        let buttons = [(None, k.usual), (Some(true), "Allow"), (Some(false), "Block")]
            .into_iter()
            .filter(|(c, _)| c.is_some() || usual.is_none())
            .map(|(c, label)| (label, now == c || now.is_none() && c == usual, Act::Set(k.key, if c == usual { None } else { c })))
            .collect();
        out.push(row(k.label, String::new(), buttons));
    }
    out
}
pub unsafe fn act(a: Act) {
    let site = SITE.with_borrow(Clone::clone);
    match (a, site) {
        (Act::Open(s), _) => look(s),
        (Act::Set(key, c), Some(s)) => choose(&s, key, c),
        (Act::Reset, Some(s)) => {
            edit(|all| all.retain(|k, _| k.0 != s));
            shield::arrange_all();
        }
        (Act::Delete, Some(_)) => delete(),
        _ => {}
    }
}

// ---- The menu at the left of the address
thread_local! {
    static BUTTON: Cell<P> = const { Cell::new(NIL) };
    static SECURE: Cell<Option<bool>> = const { Cell::new(None) };
    static MENU: Cell<P> = const { Cell::new(NIL) };
    static BODY: Cell<P> = const { Cell::new(NIL) };
    static TAB: Cell<usize> = const { Cell::new(0) };
}
pub unsafe fn button(address: P) {
    let b = gtk_button_new();
    gtk_widget_set_name(b, c"flat".as_ptr());
    gtk_widget_set_tooltip_text(b, c"About this site".as_ptr());
    gtk_widget_set_valign(b, 3);
    gtk_widget_set_no_show_all(b, 1);
    on(b, "clicked", open as P, 0);
    gtk_box_pack_start(address, b, 0, 0, 0);
    BUTTON.set(b);
}
pub unsafe fn mark(url: &str, page: bool) {
    let secure = url.starts_with("https:");
    if SECURE.replace(Some(secure)) != Some(secure) {
        let image = art::icon(if secure { "lock" } else { "unlock" });
        gtk_widget_set_visible(image, 1);
        gtk_button_set_image(BUTTON.get(), image);
    }
    gtk_widget_set_visible(BUTTON.get(), page as i32);
}
unsafe extern "C" fn open(button: P, _: P) {
    let Some(s) = extra::front_view().and_then(|w| site(&string(webkit_web_view_get_uri(w)))) else { return };
    if MENU.get().is_null() {
        let menu = gtk_popover_new(button);
        gtk_widget_set_name(menu, c"panel".as_ptr());
        MENU.set(menu);
    }
    look(Some(s));
    fill(0);
    extra::show_panel(MENU.get());
}
unsafe fn words(into: P, s: &str, name: &str) -> P {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_label_set_line_wrap(l, 1);
    // An address or a fingerprint breaks anywhere.
    gtk_label_set_line_wrap_mode(l, 2);
    gtk_label_set_max_width_chars(l, 40);
    gtk_box_pack_start(into, l, 0, 0, 0);
    l
}
unsafe fn entry(into: P, icon: &str, label: &str, code: usize) {
    let b = gtk_button_new();
    gtk_widget_set_name(b, c"item".as_ptr());
    let line = gtk_box_new(0, 12);
    if !icon.is_empty() {
        gtk_box_pack_start(line, art::icon(icon), 0, 0, 0);
    }
    let l = gtk_label_new(c(label).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_box_pack_start(line, l, 1, 1, 0);
    gtk_container_add(b, line);
    on(b, "clicked", pressed as P, code);
    gtk_box_pack_start(into, b, 0, 0, 0);
}
const DELETE: usize = 10;
const MANAGE: usize = 11;
const CLOSE: usize = 12;
unsafe extern "C" fn pressed(_: P, code: P) {
    match code as usize {
        DELETE => delete(),
        MANAGE => {
            gtk_popover_popdown(MENU.get());
            vault::page::manage_site();
        }
        CLOSE => gtk_popover_popdown(MENU.get()),
        tab => {
            // The pressed button goes away with the old page of the menu.
            g_idle_add(turn, tab as P);
        }
    }
}
unsafe extern "C" fn turn(tab: P) -> i32 {
    fill(tab as usize);
    0
}
unsafe fn fill(tab: usize) {
    extra::redraw();
    let Some(s) = SITE.with_borrow(Clone::clone) else { return };
    TAB.set(tab);
    if !BODY.get().is_null() {
        gtk_widget_destroy(BODY.get());
    }
    let body = gtk_box_new(1, 6);
    BODY.set(body);
    gtk_widget_set_size_request(body, 330, -1);
    let head = gtk_box_new(0, 8);
    if tab > 0 {
        let back = gtk_button_new();
        gtk_button_set_image(back, art::icon("back"));
        gtk_widget_set_name(back, c"flat".as_ptr());
        on(back, "clicked", pressed as P, if tab == 3 { 1 } else { 0 });
        gtk_box_pack_start(head, back, 0, 0, 0);
    }
    let titles = gtk_box_new(1, 0);
    words(titles, ["", "Security", "Cookies and site data", "Certificate"].get(tab).filter(|t| !t.is_empty()).unwrap_or(&name(&s)), "heading");
    if tab > 0 {
        words(titles, name(&s), "keys");
    }
    gtk_box_pack_start(head, titles, 1, 1, 0);
    let done = gtk_button_new();
    gtk_button_set_image(done, art::icon("close"));
    gtk_widget_set_name(done, c"flat".as_ptr());
    gtk_widget_set_valign(done, 1);
    on(done, "clicked", pressed as P, CLOSE);
    gtk_box_pack_end(head, done, 0, 0, 0);
    gtk_box_pack_start(body, head, 0, 0, 0);
    let secure = s.starts_with("https:");
    let lock = if secure { "lock" } else { "unlock" };
    let state = if secure { "Connection is secure" } else { "Connection is not secure" };
    match tab {
        0 => {
            entry(body, lock, state, 1);
            entry(body, "cookie", "Cookies and site data", 2);
            entry(body, "gear", "Site settings", MANAGE);
        }
        1 => {
            words(body, state, "strong");
            words(
                body,
                if secure {
                    "What you send to this site, such as passwords or card numbers, is private on the way."
                } else {
                    "Others on the network can read or change what you send here. Do not enter passwords."
                },
                "keys",
            );
            if secure {
                entry(body, "key", "Certificate details", 3);
            }
        }
        2 => {
            words(body, &used(), "strong");
            entry(body, "trash", "Delete the data of this site", DELETE);
            entry(body, "gear", "Manage", MANAGE);
        }
        _ => {
            let rows = certificate();
            if rows.is_empty() {
                words(body, "Reload the page to see its certificate.", "keys");
            }
            for (name, value) in rows {
                words(body, name, "keys");
                gtk_label_set_selectable(words(body, &value, "strong"), 1);
            }
        }
    }
    gtk_container_add(MENU.get(), body);
    gtk_widget_show_all(body);
}
unsafe fn certificate() -> Vec<(&'static str, String)> {
    let Some(w) = extra::front_view() else { return vec![] };
    let (mut cert, mut errors) = (NIL, 0);
    if webkit_web_view_get_tls_info(w, &mut cert, &mut errors) == 0 || cert.is_null() {
        return vec![];
    }
    let text = |key: &str| {
        let mut p: *mut c_char = std::ptr::null_mut();
        g_object_get(cert, c(key).as_ptr(), &mut p as *mut *mut c_char, NIL);
        let s = string(p);
        g_free(p.cast());
        // "CN=example.com,O=Example" is shown by its name.
        let named = |k: &str| s.split(',').find_map(|part| part.trim().strip_prefix(k).map(str::to_owned));
        named("CN=").or_else(|| named("O=")).unwrap_or(s)
    };
    let day = |key: &str| {
        let mut t = NIL;
        g_object_get(cert, c(key).as_ptr(), &mut t as *mut P, NIL);
        if t.is_null() {
            return "Unknown".into();
        }
        let p = g_date_time_format(t, c"%-d %B %Y".as_ptr());
        let s = string(p);
        g_free(p.cast());
        g_date_time_unref(t);
        s
    };
    let mut raw: *mut Bytes = std::ptr::null_mut();
    g_object_get(cert, c"certificate".as_ptr(), &mut raw as *mut *mut Bytes, NIL);
    let mut hash = String::new();
    if !raw.is_null() {
        let p = g_compute_checksum_for_data(2, (*raw).data, (*raw).len as usize);
        hash = string(p);
        g_free(p.cast());
        g_byte_array_unref(raw);
    }
    vec![
        ("Issued to", text("subject-name")),
        ("Issued by", text("issuer-name")),
        ("Valid from", day("not-valid-before")),
        ("Valid until", day("not-valid-after")),
        ("SHA-256", hash),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choices_are_kept_and_old_answers_are_read() {
        let all = parse("https://a.example\tuse your camera and use your microphone\tyes\nhttps://a.example\tjavascript\tno\nhttps://b.example\tfly\tyes\n");
        assert_eq!(all.len(), 3);
        assert_eq!(all[&("https://a.example".into(), "microphone".into())], true);
        assert_eq!(parse(&text_of(&all)), all);
        assert_eq!(site("https://Example.com:444/a?b").unwrap(), "https://example.com:444");
        assert!(site("about:blank").is_none());
    }
    #[test]
    fn knows_the_local_network() {
        for host in ["localhost", "127.0.0.1", "10.1.2.3", "192.168.1.1", "172.20.0.1", "[::1]", "[fd00::1]", "nas.local"] {
            assert!(nearby(host), "{host}");
        }
        for host in ["example.com", "8.8.8.8", "172.32.0.1", "10.example.com", "[2606:4700::1]"] {
            assert!(!nearby(host), "{host}");
        }
        let rules: serde_json::Value = serde_json::from_str(&nearby_rules()).unwrap();
        assert_eq!(rules.as_array().unwrap().len(), 30);
        assert_eq!(rules[0]["trigger"]["url-filter"], r"^[a-z]+://127\.[0-9]+\.[0-9]+\.[0-9]+[:/]");
    }
}
