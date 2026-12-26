// The Vault window, the question after a sign-in, and the link to the page. The page script
// is the one Windows uses, and runs in a world of its own that the page cannot reach.
use super::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use store::{Entry, Fault, Vault};
use zeroize::Zeroizing;

#[path = "linux_vault_store.rs"]
pub mod store;
#[path = "linux_vault_page.rs"]
pub mod page;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> P;
    fn gtk_dialog_add_button(d: P, text: Str, response: i32) -> P;
    fn gtk_dialog_get_content_area(d: P) -> P;
    fn gtk_dialog_set_default_response(d: P, response: i32);
    fn gtk_window_set_transient_for(w: P, parent: P);
    fn gtk_window_set_modal(w: P, on: i32);
    fn gtk_widget_get_visible(w: P) -> i32;
    fn gtk_entry_set_visibility(e: P, on: i32);
    fn gtk_entry_set_activates_default(e: P, on: i32);
    fn gtk_scrolled_window_new(h: P, v: P) -> P;
    fn gtk_label_set_line_wrap(l: P, on: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
    fn gtk_file_chooser_native_new(title: Str, parent: P, action: i32, accept: Str, cancel: Str) -> P;
    fn gtk_native_dialog_run(d: P) -> i32;
    fn gtk_file_chooser_get_filename(d: P) -> *mut c_char;
    fn gtk_file_chooser_set_current_name(d: P, name: Str);
    fn gtk_file_chooser_set_do_overwrite_confirmation(d: P, on: i32);
    fn gtk_clipboard_get(selection: P) -> P;
    fn gtk_clipboard_set_text(board: P, text: Str, length: i32);
    fn gtk_clipboard_wait_for_text(board: P) -> *mut c_char;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_atom_intern_static_string(name: Str) -> P;
}
#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_view_call_async_javascript_function(
        w: P,
        body: Str,
        length: isize,
        arguments: P,
        world: Str,
        source: Str,
        cancel: P,
        done: unsafe extern "C" fn(P, P, P),
        data: P,
    );
    fn webkit_web_view_call_async_javascript_function_finish(w: P, result: P, error: P) -> P;
    fn webkit_user_content_manager_register_script_message_handler_in_world(m: P, name: Str, world: Str) -> i32;
    fn webkit_user_script_new_for_world(source: Str, frames: i32, time: i32, world: Str, allow: P, block: P) -> P;
    fn webkit_user_content_manager_add_script(m: P, script: P);
    fn webkit_user_script_unref(script: P);
    fn webkit_javascript_result_get_js_value(r: P) -> P;
}
#[link(name = "javascriptcoregtk-4.1")]
extern "C" {
    fn jsc_value_is_string(v: P) -> i32;
    fn jsc_value_to_string(v: P) -> *mut c_char;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
}

const WORLD: &str = "ViewZero";
const CANCEL: i32 = -6;
const OK: i32 = -5;
// The Vault closes itself after this many seconds without use.
const IDLE: u64 = 600;
const MINIMUM: usize = 10;

// Hands each report over at once, so nothing is lost when the form sends the page away.
const PUMP: &str = ";(function pump() { window.vzNext?.().then((t) => { window.webkit.messageHandlers.vz.postMessage(t); pump(); }); })();";

// Kept for each content manager. A pop-up shares the one of the page that opened it.
#[derive(Default)]
struct Page {
    // From the first step of a sign-in with two steps.
    user: Option<(String, String, Instant)>,
    // The site and kind of the last sign-in form: 2 has a password field, 1 only a name.
    form: Option<(String, u64)>,
    typed: Option<(String, String, Zeroizing<String>, Instant)>,
}
thread_local! {
    static PAGES: RefCell<HashMap<usize, Page>> = RefCell::default();
    static OPEN: RefCell<Option<(Rc<Vault>, Instant)>> = const { RefCell::new(None) };
    // One question at a time.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

fn path() -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero/passwords.vault")
}
fn explain(f: Fault) -> &'static str {
    match f {
        Fault::Wrong => "That master password is not right, or the file is damaged.",
        Fault::Account => "This Vault belongs to another PC or user, or its secret file is missing. Restore a backup instead.",
        Fault::Stale => "The Vault was changed by another window. Open it again.",
        Fault::Disk => "The Vault could not be read or written.",
    }
}
fn unlocked() -> Option<Rc<Vault>> {
    OPEN.with_borrow_mut(|o| {
        if o.as_ref().is_some_and(|(_, used)| used.elapsed().as_secs() > IDLE) {
            *o = None;
        }
        o.as_mut().map(|(v, used)| {
            *used = Instant::now();
            v.clone()
        })
    })
}
fn keep(v: Vault) -> Rc<Vault> {
    let v = Rc::new(v);
    OPEN.set(Some((v.clone(), Instant::now())));
    v
}

// ---- Small windows
unsafe fn dialog(title: &str) -> (P, P) {
    let d = gtk_dialog_new();
    gtk_window_set_title(d, c(title).as_ptr());
    gtk_window_set_transient_for(d, WIN.get());
    gtk_window_set_modal(d, 1);
    gtk_window_set_default_size(d, 460, -1);
    let area = gtk_dialog_get_content_area(d);
    gtk_container_set_border_width(area, 14);
    (d, area)
}
unsafe fn text(into: P, s: &str) {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_label_set_line_wrap(l, 1);
    gtk_label_set_max_width_chars(l, 52);
    gtk_box_pack_start(into, l, 0, 0, 4);
}
unsafe fn field(into: P, hint: &str, hidden: bool) -> P {
    let e = gtk_entry_new();
    gtk_entry_set_placeholder_text(e, c(hint).as_ptr());
    gtk_entry_set_visibility(e, !hidden as i32);
    gtk_entry_set_activates_default(e, 1);
    gtk_box_pack_start(into, e, 0, 0, 4);
    e
}
unsafe fn buttons(d: P, accept: &str) {
    gtk_dialog_add_button(d, c"Cancel".as_ptr(), CANCEL);
    gtk_dialog_add_button(d, c(accept).as_ptr(), OK);
    gtk_dialog_set_default_response(d, OK);
}
unsafe fn typed(e: P) -> Zeroizing<String> {
    Zeroizing::new(string(gtk_entry_get_text(e)))
}
unsafe fn choose_file(save: bool) -> Option<PathBuf> {
    let title = if save { c"Save a backup of the Vault" } else { c"Choose a Vault backup" };
    let f = gtk_file_chooser_native_new(title.as_ptr(), WIN.get(), save as i32, c"Choose".as_ptr(), c"Cancel".as_ptr());
    if save {
        gtk_file_chooser_set_current_name(f, c"ViewZero-backup.vault".as_ptr());
        gtk_file_chooser_set_do_overwrite_confirmation(f, 1);
    }
    let mut chosen = None;
    if gtk_native_dialog_run(f) == -3 {
        let name = gtk_file_chooser_get_filename(f);
        chosen = Some(PathBuf::from(string(name)));
        g_free(name.cast());
    }
    g_object_unref(f);
    chosen
}
// Creates, restores or unlocks the Vault. `why` says what it is needed for.
unsafe fn unlock(why: &str) -> Option<Rc<Vault>> {
    if let Some(v) = unlocked() {
        return Some(v);
    }
    let new = !path().exists();
    let mut problem = String::new();
    loop {
        let (d, area) = dialog(if new { "Create your Vault" } else { "Unlock the Vault" });
        text(area, why);
        if new {
            text(area, "Choose a master password of at least 10 characters. It cannot be recovered if you forget it.");
        }
        if !problem.is_empty() {
            text(area, &problem);
        }
        let first = field(area, "Master password", true);
        let again = if new { field(area, "Master password again", true) } else { NIL };
        if new {
            gtk_dialog_add_button(d, c"Restore a backup…".as_ptr(), 1);
        }
        buttons(d, if new { "Create" } else { "Unlock" });
        gtk_widget_show_all(d);
        let answer = gtk_dialog_run(d);
        let master = typed(first);
        let repeated = if new { typed(again) } else { master.clone() };
        gtk_widget_destroy(d);
        let result = match answer {
            1 => {
                if master.is_empty() {
                    problem = "Type the backup's master password first, then choose Restore.".into();
                    continue;
                }
                match choose_file(false) {
                    Some(file) => Vault::restore(&file, &path(), &master),
                    None => continue,
                }
            }
            OK if new && master.chars().count() < MINIMUM => {
                problem = "Use at least 10 characters.".into();
                continue;
            }
            OK if *master != *repeated => {
                problem = "The two passwords are different.".into();
                continue;
            }
            OK if new => Vault::create(&path(), &master),
            OK => Vault::open(&path(), &master),
            _ => return None,
        };
        match result {
            Ok(v) => return Some(keep(v)),
            Err(f) => problem = explain(f).into(),
        }
    }
}

// ---- Saved logins
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
// Adds a login, or replaces the password of the same name on the same site.
fn remember(v: &Vault, site: &str, user: &str, pass: &str) -> Result<(), Fault> {
    v.change(|list| {
        let id = list.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        match list.iter_mut().find(|e| e.site == site && e.user == user) {
            Some(e) => (e.pass, e.changed) = (pass.into(), now()),
            None => list.push(Entry { id, site: site.into(), user: user.into(), pass: pass.into(), changed: now() }),
        }
    })
}
// The page in front, when it may receive a password.
unsafe fn front() -> Option<(P, String)> {
    let view = panels::VIEWS.with_borrow(|v| v.iter().copied().find(|&w| gtk_widget_get_visible(w) != 0))?;
    if gtk_widget_get_visible(HOME.get()) != 0 {
        return None;
    }
    let site = crate::rules::origin(&string(webkit_web_view_get_uri(view)))?;
    Some((view, site))
}
unsafe extern "C" fn generate(_: P, entry: P) {
    gtk_entry_set_text(entry, c(&store::suggest()).as_ptr());
    gtk_entry_set_visibility(entry, 1);
}
unsafe extern "C" fn clear(data: P) -> i32 {
    // Only if the password is still there.
    let secret = Box::from_raw(data as *mut Zeroizing<String>);
    let board = gtk_clipboard_get(gdk_atom_intern_static_string(c"CLIPBOARD".as_ptr()));
    let held = gtk_clipboard_wait_for_text(board);
    if !held.is_null() {
        if string(held) == **secret {
            gtk_clipboard_set_text(board, c"".as_ptr(), 0);
        }
        g_free(held.cast());
    }
    0
}
unsafe fn copy(pass: &str) {
    let board = gtk_clipboard_get(gdk_atom_intern_static_string(c"CLIPBOARD".as_ptr()));
    gtk_clipboard_set_text(board, c(pass).as_ptr(), -1);
    let secret = Box::new(Zeroizing::new(pass.to_owned()));
    g_timeout_add_seconds(30, clear, Box::into_raw(secret).cast());
}
// Whether the address bar shows the key, by the same rules as on Windows.
pub unsafe fn key() -> bool {
    let Some((view, site)) = front() else { return false };
    let manager = webkit_web_view_get_user_content_manager(view);
    let form = PAGES.with_borrow(|p| p.get(&(manager as usize))?.form.clone());
    match form.filter(|f| f.0 == site).map_or(0, |f| f.1) {
        2 => true,
        1 => path().exists(),
        _ => unlocked().and_then(|v| v.list().ok()).is_some_and(|l| l.iter().any(|e| e.site == site)),
    }
}
unsafe fn fill(view: P, site: &str, user: &str, pass: &str) {
    // The page may have closed while the window was open.
    if !panels::VIEWS.with_borrow(|v| v.contains(&view)) {
        return;
    }
    let args = Zeroizing::new(serde_json::json!([site, user, pass]).to_string());
    let body = Zeroizing::new(format!("return window.vzFill ? window.vzFill(...{}) : false;", *args));
    evaluate(view, &body, ignore, NIL);
    gtk_widget_grab_focus(view);
}
// ---- The question after a sign-in
unsafe fn offer(site: String, user: String, pass: Zeroizing<String>) {
    if BUSY.replace(true) {
        return;
    }
    // Say nothing when this is already saved.
    let known = unlocked().and_then(|v| v.list().ok()).and_then(|l| {
        l.iter().find(|e| e.site == site && e.user == user).map(|e| e.pass == *pass)
    });
    if known != Some(true) {
        let verb = if known.is_some() { "Update the saved" } else { "Save the" };
        let name = if user.is_empty() { String::new() } else { format!(" of {user}") };
        let question = format!("{verb} password{name} for {site}?");
        if ask::ask(&question, "Save", "Not now", Kind::Careful) {
            if let Some(v) = unlock(&question) {
                match remember(&v, &site, &user, &pass) {
                    Ok(()) => {}
                    Err(f) => extra::alert(explain(f)),
                }
            }
        }
    }
    BUSY.set(false);
}

// ---- The page
unsafe fn evaluate(view: P, body: &str, done: unsafe extern "C" fn(P, P, P), data: P) {
    webkit_web_view_call_async_javascript_function(
        view,
        c(body).as_ptr(),
        -1,
        NIL,
        c(WORLD).as_ptr(),
        std::ptr::null(),
        NIL,
        done,
        data,
    );
}
unsafe extern "C" fn ignore(view: P, result: P, _: P) {
    let value = webkit_web_view_call_async_javascript_function_finish(view, result, NIL);
    if !value.is_null() {
        g_object_unref(value);
    }
}
unsafe extern "C" fn heard(manager: P, result: P, _: P) {
    let value = webkit_javascript_result_get_js_value(result);
    if value.is_null() || jsc_value_is_string(value) == 0 {
        return;
    }
    let p = jsc_value_to_string(value);
    let reports = Zeroizing::new(string(p));
    g_free(p.cast());
    let list: Vec<serde_json::Value> = serde_json::from_str(&reports).unwrap_or_default();
    let mut ready = None;
    let mut shown = false;
    PAGES.with_borrow_mut(|all| {
        let Some(p) = all.get_mut(&(manager as usize)) else { return };
        for v in &list {
            let part = |k: &str| v[k].as_str().unwrap_or_default().chars().take(1000).collect::<String>();
            let site = part("o");
            match v["k"].as_str().unwrap_or_default() {
                "form" => {
                    p.form = Some((site, v["f"].as_u64().unwrap_or(0)));
                    shown = true;
                }
                "page" => {
                    p.typed.take_if(|t| t.3.elapsed().as_secs() > 90);
                }
                "user" => p.user = Some((site, part("u"), Instant::now())),
                "try" if crate::rules::origin(&site).is_some() && !part("p").is_empty() => {
                    let mut user = part("u");
                    if user.is_empty() {
                        let known = p.user.as_ref().filter(|u| u.0 == site && u.2.elapsed().as_secs() < 600);
                        user = known.map_or(String::new(), |u| u.1.clone());
                    }
                    p.typed = Some((site, user, Zeroizing::new(part("p")), Instant::now()));
                }
                // The form went away, so the site most likely accepted it.
                "gone" => ready = p.typed.take(),
                "settled" if v["f"].as_u64() != Some(2) => ready = p.typed.take(),
                _ => {}
            }
        }
    });
    if shown {
        dispatch(Event::Refresh);
    }
    if let Some((site, user, pass, _)) = ready {
        if !private() {
            offer(site, user, pass);
        }
    }
}
// Called before the view loads its first page.
pub unsafe fn watch(view: P) {
    let manager = webkit_web_view_get_user_content_manager(view);
    let known = PAGES.with_borrow_mut(|p| {
        let known = p.contains_key(&(manager as usize));
        p.entry(manager as usize).or_default();
        known
    });
    if known {
        return;
    }
    on(manager, "script-message-received::vz", heard as P, 0);
    webkit_user_content_manager_register_script_message_handler_in_world(manager, c"vz".as_ptr(), c(WORLD).as_ptr());
    let source = c(&format!("{}{PUMP}", include_str!("login.js")));
    let script = webkit_user_script_new_for_world(source.as_ptr(), 1, 0, c(WORLD).as_ptr(), NIL, NIL);
    webkit_user_content_manager_add_script(manager, script);
    webkit_user_script_unref(script);
}
pub unsafe fn forget(view: P) {
    let manager = webkit_web_view_get_user_content_manager(view);
    let shared = panels::VIEWS.with_borrow(|v| {
        v.iter().any(|&w| w != view && webkit_web_view_get_user_content_manager(w) == manager)
    });
    if !shared {
        PAGES.with_borrow_mut(|p| p.remove(&(manager as usize)));
    }
}
