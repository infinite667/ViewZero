// The settings pages beside the Vault: history, bookmarks, privacy and the rest.
use super::*;
use std::{cell::RefCell, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_get_website_data_manager(c: P) -> P;
    fn webkit_website_data_manager_set_itp_enabled(m: P, on: i32);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_entry_new() -> P;
    fn gtk_entry_get_text(entry: P) -> Str;
    fn gtk_entry_set_placeholder_text(entry: P, text: Str);
    fn gtk_widget_set_visible(widget: P, visible: i32);
    fn gtk_box_set_homogeneous(b: P, on: i32);
    fn gtk_widget_set_sensitive(widget: P, on: i32);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_get_user_data_dir() -> Str;
}

// How many visits are kept, and how many are listed.
const KEPT: usize = 2000;
const LISTED: usize = 150;

thread_local! {
    // The list rows and their lowercase text, for the filter.
    static ROWS: RefCell<Vec<(P, String)>> = const { RefCell::new(vec![]) };
    // The addresses behind the buttons of the page on screen.
    static LINKED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}

fn data(name: &str) -> PathBuf {
    PathBuf::from(unsafe { string(g_get_user_data_dir()) }).join("viewzero").join(name)
}
// One visit per line: address, a tab, then the title.
fn add_visit(old: &str, url: &str, title: &str) -> String {
    // A visit without a title keeps the one it had.
    let known = old.lines().find_map(|l| l.split_once('\t').filter(|v| v.0 == url)).map_or("", |v| v.1);
    let title = if title.is_empty() { known } else { title };
    let title: String = title.chars().filter(|c| !c.is_control()).take(120).collect();
    let mut lines: Vec<&str> = old.lines().filter(|l| l.split('\t').next() != Some(url)).collect();
    let new = format!("{url}\t{title}");
    lines.push(&new);
    let from = lines.len().saturating_sub(KEPT);
    lines[from..].join("\n") + "\n"
}
pub fn visited(url: &str, title: &str) {
    if !pref("history", true) {
        return;
    }
    let path = data("history.txt");
    let Some(folder) = path.parent() else { return };
    let _ = std::fs::create_dir_all(folder);
    clear::record(url);
    let text = add_visit(&std::fs::read_to_string(&path).unwrap_or_default(), url, title);
    let file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(path);
    if let Ok(mut file) = file {
        let _ = file.write_all(text.as_bytes());
    }
}
// The same lines as under the titles on Windows.
pub fn about_page(name: &str) -> &'static str {
    match name {
        "Vault" => "Your passwords, encrypted on this PC",
        "Appearance" => "Theme, wallpaper and new tab",
        "Performance" => "Memory use and sleeping tabs",
        "Shields" => "Local ad and tracker blocking",
        "Privacy" => "Site data, history and search",
        "Downloads" => "Transfer progress and saved files",
        "Torrents" => "Torrent progress and finished torrents",
        "History" => "Recently visited pages",
        "Bookmarks" => "Saved sites",
        "Translation" => "Translated on this PC. No page text is sent anywhere",
        "Profiles" => "Separate browsing, stored only on this PC",
        "Open tabs" => "Switch between pages",
        "Shortcuts" => "Keyboard controls",
        _ => "ViewZero for Linux",
    }
}
unsafe fn button(into: P, label: &str, name: &str, width: i32, code: usize) {
    let b = gtk_button_new_with_label(c(label).as_ptr());
    gtk_widget_set_name(b, c(name).as_ptr());
    gtk_widget_set_size_request(b, width, -1);
    gtk_widget_set_valign(b, 3);
    if code >= TORRENT {
        on(b, "clicked", torrent_act as P, code - TORRENT);
    } else if code >= SITE {
        on(b, "clicked", site_act as P, code - SITE);
    } else if code >= IMPORT {
        on(b, "clicked", import_act as P, code - IMPORT);
    } else if code >= 1000 && on_profiles() {
        on(b, "clicked", profile_act as P, code);
    } else {
        on(b, "clicked", act as P, code);
    }
    if code == SOON {
        gtk_widget_set_sensitive(b, 0);
    }
    gtk_box_pack_start(into, b, 0, 0, 0);
}
// A Windows settings card: a title, what it does, and one button at the right.
unsafe fn option(into: P, title: &str, detail: &str, label: &str, active: bool, code: usize) -> P {
    card(into, title, detail, &[(label, active, code)])
}
unsafe fn card(into: P, title: &str, detail: &str, buttons: &[(&str, bool, usize)]) -> P {
    let card = named(gtk_box_new(0, 8), "card");
    let text = gtk_box_new(1, 2);
    gtk_widget_set_valign(text, 3);
    let short = |s: &str| s.chars().take(90).collect::<String>();
    let head = words(text, "site", &short(title));
    gtk_label_set_max_width_chars(head, 50);
    if !detail.is_empty() {
        let l = words(text, "detail", &short(detail));
        gtk_label_set_max_width_chars(l, 50);
        DETAIL.set(l);
    }
    gtk_box_pack_start(card, text, 1, 1, 0);
    for &(label, active, code) in buttons {
        button(card, label, if active { "main" } else { "soft" }, 111, code);
    }
    gtk_box_pack_start(into, card, 0, 0, 0);
    card
}
unsafe fn toggle(into: P, title: &str, detail: &str, on: bool, code: usize) {
    option(into, title, detail, if on { "On" } else { "Off" }, on, code);
}
// Two rows of six accent colours.
unsafe fn swatches(into: P) {
    let mut line = NIL;
    for (i, (name, light, deep)) in panels::THEMES.iter().enumerate() {
        if i % 6 == 0 {
            line = gtk_box_new(0, 8);
            gtk_box_set_homogeneous(line, 1);
            gtk_box_pack_start(into, line, 0, 0, 0);
        }
        let b = gtk_button_new_with_label(c("").as_ptr());
        gtk_container_foreach(b, remove, NIL);
        gtk_widget_set_name(b, c(if i == panels::theme() { "chosen" } else { "theme" }).as_ptr());
        let inside = gtk_box_new(1, 6);
        // Drawn with marks in place of # so the chosen colour does not replace these.
        let art = format!(
            r##"<defs><linearGradient id="g"><stop stop-color="rgb({},{},{})"/><stop offset="1" stop-color="rgb({},{},{})"/></linearGradient></defs><rect width="90" height="30" rx="8" fill="url(#g)"/><rect x="8" y="10" width="74" height="9" rx="4" fill="rgb({},{},{})"/>"##,
            deep >> 16, deep >> 8 & 255, deep & 255, light >> 16, light >> 8 & 255, light & 255, light >> 16, light >> 8 & 255, light & 255
        );
        let swatch = art::image(90, 30, &art);
        gtk_widget_set_halign(swatch, 3);
        gtk_box_pack_start(inside, swatch, 0, 0, 0);
        let text = gtk_label_new(c(name).as_ptr());
        gtk_box_pack_start(inside, text, 0, 0, 0);
        gtk_container_add(b, inside);
        on(b, "clicked", act as P, 20 + i);
        gtk_box_pack_start(line, b, 1, 1, 0);
    }
}
// A row that Windows has and Linux does not yet: shown, but it cannot be pressed.
const SOON: usize = 99;
const IMPORT: usize = 1_000_000;
const SITE: usize = 2_000_000;
// Then twice the number of a torrent for pause or resume, and one more to remove it.
const TORRENT: usize = 3_000_000;
thread_local! {
    // The second line of the card made last, so a torrent can update its progress.
    static DETAIL: Cell<P> = const { Cell::new(NIL) };
}
unsafe extern "C" fn torrent_act(_: P, code: P) {
    match code as usize {
        0 => torrent::open_folder(),
        1 => {
            torrent::clear_finished();
            go("Torrents");
        }
        n => {
            if n % 2 == 0 {
                torrent::press(n as u64 / 2);
            } else {
                torrent::cancel(n as u64 / 2);
            }
            go("Torrents");
        }
    }
}
// The answers given to sites, one "site, access, yes or no" per line.
pub fn answers() -> Vec<(String, String, bool)> {
    let text = std::fs::read_to_string(data("permissions.txt")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            Some((p.next()?.to_owned(), p.next()?.to_owned(), p.next()? == "yes"))
        })
        .collect()
}
pub fn answer(site: &str, what: &str) -> Option<bool> {
    answers().into_iter().find(|a| a.0 == site && a.1 == what).map(|a| a.2)
}
fn save_answers(list: &[(String, String, bool)]) -> bool {
    let text: String = list.iter().map(|(s, w, yes)| format!("{s}\t{w}\t{}\n", if *yes { "yes" } else { "no" })).collect();
    let path = data("permissions.txt");
    path.parent().is_some_and(|f| std::fs::create_dir_all(f).is_ok()) && std::fs::write(path, text).is_ok()
}
pub fn keep_answer(site: &str, what: &str, yes: bool) {
    let mut list = answers();
    list.retain(|a| a.0 != site || a.1 != what);
    list.push((site.into(), what.into(), yes));
    save_answers(&list);
}
unsafe extern "C" fn site_act(_: P, code: P) {
    let mut list = answers();
    if (code as usize) < list.len() {
        list.remove(code as usize);
        if !save_answers(&list) {
            extra::alert("The permission could not be changed.");
        }
    }
    go("Privacy");
}
thread_local! {
    // Whether the profiles page is being drawn, and whether Privacy shows another list.
    static MANAGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PROFILES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static IMPORTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn on_profiles() -> bool {
    PROFILES.get()
}
// The switches of these pages, one "name=on" per line.
fn flag(text: &str, key: &str, start: bool) -> bool {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map_or(start, |v| v == "on")
}
pub fn pref(key: &str, start: bool) -> bool {
    flag(&std::fs::read_to_string(data("flags.txt")).unwrap_or_default(), key, start)
}
// Changes a switch and leaves the page on screen as it is.
pub unsafe fn flip_pref(key: &str) {
    write_flag(key, false);
}
unsafe fn flip(key: &str, start: bool, page: &str) {
    write_flag(key, start);
    go(page);
}
unsafe fn write_flag(key: &str, start: bool) {
    let on = !pref(key, start);
    let path = data("flags.txt");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = old.lines().filter(|l| l.split('=').next() != Some(key)).map(String::from).collect();
    lines.push(format!("{key}={}", if on { "on" } else { "off" }));
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if std::fs::write(path, lines.join("\n")).is_err() {
        extra::alert("The setting could not be saved.");
    }
}
pub unsafe fn apply_strict() {
    let context = if CONTEXT.get().is_null() { webkit_web_context_get_default() } else { CONTEXT.get() };
    webkit_website_data_manager_set_itp_enabled(webkit_web_context_get_website_data_manager(context), pref("strict", false) as i32);
}
// Resident memory of this process and its children. Shared pages count in each.
fn memory() -> u64 {
    let own = std::process::id().to_string();
    let Ok(all) = std::fs::read_dir("/proc") else { return 0 };
    let mut kb = 0;
    for entry in all.flatten() {
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else { continue };
        let field = |name: &str| status.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
        if field("Pid:") == Some(own.as_str()) || field("PPid:") == Some(own.as_str()) {
            kb += field("VmRSS:").and_then(|v| v.split(' ').next()?.parse::<u64>().ok()).unwrap_or(0);
        }
    }
    kb / 1024
}
// The tabs to open again at the next start, with pinned tabs and groups.
pub fn save_tabs(session: &Session) {
    if pref("restore", false) {
        let _ = std::fs::write(data("tabs.txt"), written(session));
    }
}
pub fn saved_tabs() -> Session {
    if !pref("restore", false) {
        return Session::default();
    }
    read(&std::fs::read_to_string(data("tabs.txt")).unwrap_or_default())
}
fn written(s: &Session) -> String {
    let mut at = 0;
    let mut tabs = vec![];
    for (i, t) in s.tabs.iter().enumerate().filter(|(_, t)| t.0.starts_with("http")).take(60) {
        if i <= s.at {
            at = tabs.len();
        }
        tabs.push(serde_json::json!([t.0, t.1, t.2, t.3]));
    }
    let groups: Vec<_> = s.groups.iter().map(|g| serde_json::json!([g.id, g.name, g.color, g.folded])).collect();
    serde_json::json!({ "at": at, "tabs": tabs, "groups": groups }).to_string()
}
fn read(text: &str) -> Session {
    let mut s = Session::default();
    let Ok(all) = serde_json::from_str::<serde_json::Value>(text) else {
        // Older versions saved one address on each line.
        s.tabs = text.lines().filter(|l| l.starts_with("http")).map(|l| (l.into(), String::new(), false, 0)).collect();
        return s;
    };
    let words = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let number = |v: &serde_json::Value| v.as_u64().unwrap_or(0);
    s.at = number(&all["at"]) as usize;
    for t in all["tabs"].as_array().into_iter().flatten() {
        s.tabs.push((words(&t[0]), words(&t[1]), t[2] == true, number(&t[3]) as u32));
    }
    for g in all["groups"].as_array().into_iter().flatten() {
        s.groups.push(Group { id: number(&g[0]) as u32, name: words(&g[1]), color: number(&g[2]) as u8, folded: g[3] == true });
    }
    s
}
#[cfg(test)]
mod session_tests {
    use super::*;
    #[test]
    fn tabs_and_groups_return() {
        let mut s = Session {
            tabs: vec![
                ("https://a.example/".into(), "A".into(), true, 0),
                ("file:///x".into(), String::new(), false, 0),
                ("https://b.example/".into(), "B".into(), false, 2),
            ],
            groups: vec![Group { id: 2, name: "Read".into(), color: 3, folded: true }],
            at: 2,
        };
        let back = read(&written(&s));
        s.tabs.remove(1);
        s.at = 1;
        assert_eq!(back, s);
        assert_eq!(read("https://c.example/\n").tabs.len(), 1);
    }
}
// The filter field and the clear button above a list.
unsafe fn filter(into: P, label: &str, code: usize) {
    let bar = gtk_box_new(0, 12);
    let entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(entry, c("Type to filter this list…").as_ptr());
    on(entry, "changed", narrow as P, 0);
    gtk_box_pack_start(bar, entry, 1, 1, 0);
    // History and bookmarks can be imported, as on Windows.
    if code == 7 || code == 11 {
        button(bar, "Import", "soft", 115, 62);
    }
    button(bar, label, "soft", 115, code);
    gtk_box_pack_start(into, bar, 0, 0, 0);
}
unsafe extern "C" fn narrow(entry: P, _: P) {
    let query = string(gtk_entry_get_text(entry)).to_lowercase();
    ROWS.with_borrow(|rows| {
        for (row, text) in rows {
            gtk_widget_set_visible(*row, text.contains(&query) as i32);
        }
    });
}
fn listed(row: P, title: &str, url: &str) {
    ROWS.with_borrow_mut(|r| r.push((row, format!("{title} {url}").to_lowercase())));
}
// Codes below 100 are page actions. From 100 on they belong to one row: 100 + row * 10 + what.
pub unsafe fn draw(name: &str, body: P) {
    let mut linked = vec![];
    ROWS.with_borrow_mut(Vec::clear);
    let caption = |s: &str| {
        words(body, "caption", s);
    };
    let info = |s: &str| {
        words(body, "info", s);
    };
    PROFILES.set(name == "Profiles");
    if name != "Privacy" {
        IMPORTING.set(false);
        MANAGING.set(false);
    }
    match name {
        "Privacy" if MANAGING.get() => {
            caption("Site permissions");
            let list = answers();
            if list.is_empty() {
                info("No site has a saved choice.");
            }
            for (i, (site, what, yes)) in list.iter().enumerate() {
                card(body, site, &format!("{}: {what}", if *yes { "Allowed to" } else { "Blocked from trying to" }), &[("Reset", false, SITE + i)]);
            }
            option(body, "Done", "Back to privacy settings.", "Back", false, 65);
        }
        "Privacy" if IMPORTING.get() => {
            caption("Import from another browser");
            let found = importer::sources();
            if found.is_empty() {
                info("No other browser with bookmarks or history was found.");
            }
            for (i, source) in found.iter().enumerate() {
                card(body, &source.name, "Adds what ViewZero does not have yet.", &[("Bookmarks", false, IMPORT + i * 2), ("History", false, IMPORT + i * 2 + 1)]);
            }
            option(body, "Done importing", "Back to privacy settings.", "Back", false, 63);
        }
        "Appearance" => {
            let (clock, shortcuts) = panels::choices();
            caption("Accent color");
            swatches(body);
            caption("Window");
            toggle(body, "Vertical tabs", "Show the tabs as a list at the left side.", panels::vertical(), 14);
            caption("New tab");
            toggle(body, "Mountain wallpaper", "Turn off for a solid dark background.", panels::wallpaper(), 15);
            toggle(body, "Developer tools at the side", "Off opens them in a window of their own.", pref("tools_side", true), 49);
            toggle(body, "Clock and greeting", "Show local time and date in place of the wordmark.", clock, 1);
            toggle(body, "Site shortcuts", "Show quick links below the search field.", shortcuts, 2);
        }
        "Performance" => {
            option(body, &format!("{} MB memory", memory()), "ViewZero and its web processes, read when this page opens.", "Unload tabs", false, 5);
            option(body, "Suspend inactive pages", "The Linux engine has no switch for this. It already slows pages you are not looking at.", "Automatic", false, SOON);
            toggle(body, "Unload tabs after 30 minutes", "Keeps tabs that play audio or hold typed text.", pref("unload", true), 90);
            toggle(body, "Start the engine while typing", "Start the engine before you submit an address.", pref("warm", true), 91);
            if !private() {
                toggle(body, "Restore tabs on launch", "Save up to 60 addresses and open them next time.", pref("restore", false), 40);
            }
            caption("How memory is managed");
            info("Unloading discards page state. Select an unloaded tab to fetch it again.");
        }
        "Shields" => {
            caption("Ad and tracker protection");
            option(body, "Network filters", "Inspect or pause blocking.", "View shield", false, 41);
            toggle(body, "Hide page elements", "Remove the boxes that adverts leave behind.", pref("hide", true), 70);
            toggle(body, "Make this PC hard to recognise", "Slightly different pictures and sounds. Needs blocking on.", pref("fingers", false), 71);
            toggle(body, "Strict tracking prevention", "Limit cross-site tracking by known trackers.", pref("strict", false), 42);
            caption("Filter lists");
            toggle(body, "Automatic updates", "Check easylist.to every four days.", pref("lists", true), 72);
            option(body, "List status", &panels::hide::status(), "Update now", true, 73);
            info("Engine by Brave Software. Filter data by the EasyList authors.");
        }
        "Privacy" => {
            let engine = if pref("brave", false) { "Brave" } else if pref("duck", false) { "DuckDuckGo" } else { "Google" };
            option(body, "Search engine", "Switch between Google, DuckDuckGo and Brave.", engine, true, 43);
            toggle(body, "Search suggestions", "Sends searches to your search engine as you type.", pref("suggest", true), 92);
            toggle(body, "Always use secure connections", "Try HTTPS first and ask before opening a site without it.", pref("secure", true), 66);
            toggle(body, "Let sites ask for access", "Camera, microphone, location and more. Off blocks every question.", pref("ask", true), 44);
            option(body, "Site permissions", "Sites with choices of their own.", "Manage", false, 64);
            if !private() {
                toggle(body, "Save browsing history", "Recent addresses, kept on this PC.", pref("history", true), 45);
                toggle(body, "Ask where to save downloads", "When off, files go to your Downloads folder.", pref("confirm", false), 46);
                option(body, "Import from another browser", "Bring your bookmarks and history.", "Import", false, 62);
            }
            option(body, "Timed private window", "Closes after 15 minutes. Unsaved forms will be lost.", "Open", false, 47);
            option(body, "Clear browsing data", "History, cookies, cache and downloads, now or on exit.", "Choose", false, 8);
            caption("Privacy defaults");
            info("Private windows skip saved history and download records.");
        }
        "Torrents" => {
            option(body, "Torrents folder", "Where finished torrents are saved.", "Open", false, TORRENT);
            torrent::drawing();
            let (list, done) = (torrent::rows(), torrent::finished());
            if list.is_empty() && done.is_empty() {
                info("Nothing here yet. Click a magnet link or download a .torrent file.");
            }
            for row in &list {
                let code = TORRENT + row.key as usize * 2;
                card(body, &row.name, &row.detail(), &[(row.button(), true, code), ("Remove", false, code + 1)]);
                torrent::watch(row.key, DETAIL.get());
            }
            if !done.is_empty() {
                caption("Finished");
                for name in &done {
                    card(body, name, "Saved in the torrents folder", &[]);
                }
                option(body, "Finished list", "The files stay on this PC.", "Clear", false, TORRENT + 1);
            }
        }
        "Translation" => {
            option(body, "Your language", "Pages in other languages can be translated to this one.", tools::translate::mine_name(), false, 93);
            toggle(body, "Offer to translate", "Show a button on pages in another language.", pref("translate", true), 94);
            option(body, "Downloaded languages", "Language files are kept on this PC.", "Remove all", false, 95);
            info("Translation runs on this PC. The engine and each language are downloaded once from Mozilla.");
        }
        "Profiles" => {
            let own = persons::id();
            let list = persons::all();
            let name = list.iter().find(|p| p.0 == own).map_or("Default", |p| &p.1);
            option(body, name, "This window", "Edit", false, 60);
            option(body, "Another profile", "For work, school or someone else on this PC.", "Create new", true, 61);
            for (id, name) in list.iter().filter(|p| p.0 != own) {
                let mut buttons = vec![("Open", false, 1000 + *id as usize * 2)];
                if *id != 0 {
                    buttons.push(("Remove", false, 1001 + *id as usize * 2));
                }
                card(body, name, "Profile on this PC", &buttons);
            }
            option(body, "Guest mode", "A private window that keeps no history.", "Open", false, 48);
            info("Each profile has its own history, bookmarks, Vault, sign-ins and settings.");
            info("They are stored only on this PC. No account and no online service is involved.");
        }
        "Downloads" => {
            option(body, "Downloads folder", "Where your files are saved.", "Open", false, 9);
            let list = downloads::list();
            if list.is_empty() {
                info("Nothing here yet.");
            }
            for (file, state) in list {
                card(body, &file, &state, &[]);
            }
        }
        "History" if private() => info("Private windows do not save this list."),
        "History" => {
            filter(body, "Clear list", 7);
            let text = std::fs::read_to_string(data("history.txt")).unwrap_or_default();
            for line in text.lines().rev().take(LISTED) {
                let (url, title) = line.split_once('\t').unwrap_or((line, ""));
                let title = if title.is_empty() { url } else { title };
                let row = card(body, title, url, &[("Open", false, 100 + linked.len() * 10)]);
                listed(row, title, url);
                linked.push(url.to_owned());
            }
            if linked.is_empty() {
                info("Nothing here yet.");
            }
        }
        "Bookmarks" if private() => info("Private windows do not save this list."),
        "Bookmarks" => {
            filter(body, "Clear list", 11);
            for url in crate::rules::bookmarks(&data("bookmarks.txt")) {
                let n = linked.len();
                let title = extra::bookmark_title(&url);
                let (top, under) = if title.is_empty() { (url.as_str(), "") } else { (title.as_str(), url.as_str()) };
                let row = card(body, top, under, &[("Open", false, 100 + n * 10), ("Remove", false, 101 + n * 10)]);
                listed(row, &title, &url);
                linked.push(url);
            }
            if linked.is_empty() {
                info("Nothing here yet. Press Ctrl+D on a page to add one.");
            }
        }
        "Open tabs" => {
            let (tabs, at) = OPEN_TABS.with_borrow(Clone::clone);
            for (i, title) in tabs.iter().enumerate() {
                let label = if i == at { "Current" } else { "Switch" };
                let row = card(body, title, &format!("Tab {}", i + 1), &[(label, i == at, 102 + i * 10), ("Close", false, 103 + i * 10)]);
                tab_icon(row, i);
            }
        }
        "Shortcuts" => {
            for key in [
                "Ctrl+L     Address bar",
                "Ctrl+T     New tab",
                "Ctrl+W     Close tab",
                "Ctrl+Shift+T     Reopen closed tab",
                "F11     Full screen",
                "F9     Reading mode",
                "Ctrl+Tab     Next tab",
                "Ctrl+Shift+N     Private window",
                "Ctrl+D     Bookmark this page",
                "Ctrl+Shift+B     Bookmarks",
                "Ctrl+J     Downloads",
                "Ctrl+H     History",
                "Ctrl+Shift+S     Save visible web page as PNG",
                "Ctrl+P     Print",
                "Ctrl+U     View page source",
                "Ctrl+Shift+J     Console",
                "F12     Developer tools",
                "Ctrl+F     Find in the page",
                "Ctrl+,     Settings",
                "Ctrl + / − / 0     Adjust or reset zoom",
                "Ctrl+Shift+Delete     Clear browsing data",
            ] {
                info(key);
            }
        }
        "About" => {
            caption(concat!("ViewZero ", env!("CARGO_PKG_VERSION"), "   ·   Made by Murat Mehmeti with Sara Neziri"));
            option(body, "ViewZero updates", "Asks GitHub for the latest version. Nothing installs without your OK.", "Check again", false, 10);
            option(body, "EasyList and EasyPrivacy", "The EasyList authors • CC BY-SA 3.0", "Licenses", false, 12);
            option(body, "adblock-rust", "Brave Software • MPL 2.0", "Source", false, 13);
        }
        other => info(&format!("{other} is not available on Linux yet.")),
    }
    LINKED.with_borrow_mut(|l| *l = linked);
}
unsafe extern "C" fn profile_act(_: P, code: P) {
    let n = code as usize - 1000;
    let id = (n / 2) as u32;
    if n % 2 == 0 {
        if !persons::open(id) {
            extra::alert("The profile could not be opened.");
        }
    } else {
        persons::remove(id);
        go("Profiles");
    }
}
unsafe extern "C" fn import_act(_: P, code: P) {
    let n = code as usize;
    let list = importer::sources();
    let Some(source) = list.get(n / 2) else { return };
    let (what, added) = if n % 2 == 0 {
        let added = importer::take_bookmarks(source, &data("bookmarks.txt"));
        extra::bookmarks_changed();
        ("bookmarks", added)
    } else {
        ("history pages", importer::take_history(source, &data("history.txt")))
    };
    extra::alert(&match added {
        Some(count) => format!("Imported {count} new {what} from {}.", source.name),
        None => format!("{} could not be read. Close that browser and try again.", source.name),
    });
}
unsafe extern "C" fn act(pressed: P, code: P) {
    let code = code as usize;
    let name = NAV[STATE.with_borrow(|s| s.section)].0;
    if code >= 100 {
        let (row, what) = ((code - 100) / 10, (code - 100) % 10);
        let url = LINKED.with_borrow(|l| l.get(row).cloned());
        match (what, url) {
            (0, Some(url)) => {
                close();
                dispatch(Event::Input(url));
            }
            (1, Some(url)) => {
                if crate::rules::bookmark(&data("bookmarks.txt"), &url).is_err() {
                    extra::alert("The bookmark could not be removed.");
                }
                extra::bookmarks_changed();
                go(name);
            }
            (2, _) => {
                close();
                command(Select(row));
            }
            (3, _) => {
                command(CloseAt(row));
                go(name);
            }
            _ => {}
        }
        return;
    }
    match code {
        1 => {
            panels::flip_clock();
            go(name);
        }
        2 => {
            panels::flip_shortcuts();
            go(name);
        }
        3 => panels::pick_picture(),
        4 => panels::original_picture(),
        5 => {
            if ask::ask(UNLOAD, "Unload", "Cancel", Kind::Plain) {
                command(Release);
            }
        }
        6 => {
            panels::set_blocking(!panels::blocking());
            go(name);
        }
        7 => {
            if ask::ask("Delete the whole history?\n\nThis cannot be undone.", "Delete", "Cancel", Kind::Danger) {
                let _ = std::fs::remove_file(data("history.txt"));
                go(name);
            }
        }
        8 => clear::open(),
        9 => downloads::open_saved(),
        10 => update::check(true),
        40 => flip("restore", false, name),
        90 => flip("unload", true, name),
        93 => tools::translate::pick_mine(pressed),
        94 => flip("translate", true, name),
        95 => tools::translate::remove_languages(),
        91 => flip("warm", true, name),
        92 => flip("suggest", true, name),
        49 => flip("tools_side", true, name),
        41 => panels::shield(pressed, NIL),
        42 => {
            flip("strict", false, name);
            apply_strict();
        }
        43 => {
            // Google, then DuckDuckGo, then Brave, then Google again.
            if pref("brave", false) {
                flip("brave", false, name);
            } else if pref("duck", false) {
                flip("duck", false, name);
                flip("brave", false, name);
            } else {
                flip("duck", false, name);
            }
        }
        44 => flip("ask", true, name),
        45 => flip("history", true, name),
        46 => flip("confirm", false, name),
        47 => {
            let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--private").env("VIEWZERO_TIMED", "1").spawn());
            if started.is_err() {
                extra::alert("The private window could not be opened.");
            }
        }
        60 => {
            persons::rename(persons::id());
            go(name);
        }
        61 => {
            persons::create();
            go(name);
        }
        62 => {
            IMPORTING.set(true);
            go("Privacy");
        }
        63 => {
            IMPORTING.set(false);
            go("Privacy");
        }
        64 | 65 => {
            MANAGING.set(code == 64);
            go("Privacy");
        }
        66 => flip("secure", true, name),
        70 => {
            flip("hide", true, name);
            panels::hide::refresh();
        }
        71 => {
            flip("fingers", false, name);
            panels::renew_script();
        }
        72 => flip("lists", true, name),
        73 => {
            panels::hide::update(true);
            go(name);
        }
        48 => {
            close();
            command(WindowMode(true));
        }
        14 => {
            panels::flip_vertical();
            dispatch(Event::Refresh);
            go(name);
        }
        15 => {
            panels::flip_wallpaper();
            go(name);
        }
        20..=31 => {
            panels::set_theme(code - 20);
            dispatch(Event::Refresh);
            // Reopened, so the page takes the new colour.
            close();
            go(name);
        }
        11 => {
            if ask::ask("Delete all bookmarks?\n\nThis cannot be undone.", "Delete", "Cancel", Kind::Danger) {
                let _ = std::fs::remove_file(data("bookmarks.txt"));
                let _ = std::fs::remove_file(data("bookmark-titles.txt"));
                extra::bookmarks_changed();
                go(name);
            }
        }
        12 | 13 => {
            close();
            let url = if code == 12 { "https://easylist.to/pages/licence.html" } else { "https://github.com/brave/adblock-rust" };
            dispatch(Event::Input(url.into()));
        }
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_visit_moves_to_the_end() {
        let one = add_visit("", "https://a.example/", "A\tb\n");
        assert_eq!(one, "https://a.example/\tAb\n");
        let two = add_visit(&one, "https://b.example/", "B");
        let again = add_visit(&two, "https://a.example/", "A");
        assert_eq!(again, "https://b.example/\tB\nhttps://a.example/\tA\n");
        assert_eq!(add_visit(&again, "https://b.example/", ""), "https://a.example/\tA\nhttps://b.example/\tB\n");
    }
}
