// The settings pages beside the Vault: history, bookmarks, privacy and the rest.
use super::*;
use std::{cell::RefCell, path::PathBuf};

#[link(name = "webkit2gtk-4.1")]
extern "C" {
    fn webkit_web_context_get_website_data_manager(c: P) -> P;
    fn webkit_website_data_manager_set_itp_enabled(m: P, on: i32);
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_entry_new() -> P;
    fn gtk_entry_set_max_length(entry: P, max: i32);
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
    clear::record(url);
    files::change("history.txt", |old| add_visit(old, url, title));
}
// The same lines as under the titles on Windows.
// Opens in a new tab, so ViewZero sees nothing of the payment.
const DONATE: &str = "https://www.paypal.com/paypalme/muratox667";
// The people on the About page, from the right: their page, their name and their picture.
const AUTHORS: [(&str, &str, &[u8]); 2] = [
    ("https://github.com/sara-neziri-dev", "Sara Neziri", include_bytes!("../assets/sara.jpg")),
    ("https://github.com/infinite667", "Murat Mehmeti", include_bytes!("../assets/author.jpg")),
];
// At the right end of the About heading.
pub unsafe fn people(into: P) {
    let b = gtk_button_new_with_label(c"Donate to the developers".as_ptr());
    gtk_widget_set_name(b, c"donate".as_ptr());
    gtk_widget_set_valign(b, 3);
    on(b, "clicked", act as P, 79);
    gtk_box_pack_start(into, b, 0, 0, 10);
    for (i, (_, name, photo)) in AUTHORS.iter().enumerate().rev() {
        let b = gtk_button_new();
        gtk_widget_set_name(b, c"face".as_ptr());
        gtk_widget_set_valign(b, 3);
        gtk_container_add(b, art::portrait(photo));
        gtk_widget_set_tooltip_text(b, c(name).as_ptr());
        on(b, "clicked", act as P, 80 + i);
        gtk_box_pack_start(into, b, 0, 0, 4);
    }
}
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
    if code >= FILE {
        on(b, "clicked", file_act as P, code - FILE);
    } else if code >= TORRENT {
        on(b, "clicked", torrent_act as P, code - TORRENT);
    } else if code >= SITE {
        on(b, "clicked", site_act as P, code - SITE);
    } else if code >= IMPORT {
        on(b, "clicked", import_act as P, code - IMPORT);
    } else if code >= PEOPLE {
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
pub unsafe fn toggle(into: P, title: &str, detail: &str, on: bool, code: usize) {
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
// Then the place in the list of languages.
const LANGUAGE: usize = 400_000;
// The twelve colours, then the buttons of the form, and from 100 on four for each profile.
const PEOPLE: usize = 500_000;
thread_local! {
    // Which profile the form is for. None inside makes a new one.
    static PERSON: std::cell::Cell<Option<(Option<u32>, usize)>> = const { std::cell::Cell::new(None) };
    static PERSON_NAME: RefCell<Option<String>> = const { RefCell::new(None) };
    static PERSON_FIELD: std::cell::Cell<P> = const { std::cell::Cell::new(NIL) };
}
const IMPORT: usize = 1_000_000;
const SITE: usize = 2_000_000;
// Then twice the number of a torrent for pause or resume, and one more to remove it.
const TORRENT: usize = 3_000_000;
// From here on, the finished ones by their place in the list.
const DONE: usize = 500_000;
// Then twice the number of a download to show it, and one more to take it off the list.
const FILE: usize = 4_000_000;
thread_local! {
    static FILES: RefCell<Vec<(String, Option<String>)>> = const { RefCell::new(vec![]) };
}
unsafe extern "C" fn file_act(_: P, code: P) {
    let n = code as usize;
    let Some((path, line)) = FILES.with_borrow(|f| f.get(n / 2).cloned()) else { return };
    match line {
        Some(line) if n % 2 == 1 => {
            downloads::drop_line(&line);
            go("Downloads");
        }
        _ => downloads::reveal(&path),
    }
}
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
        n if n >= DONE => {
            if let (Some(folder), Some(name)) = (torrent::folder(), torrent::finished().get(n - DONE)) {
                downloads::reveal(&folder.join(name).to_string_lossy());
            }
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
thread_local! {
    // What the buttons for a site do.
    static ACTS: std::cell::RefCell<Vec<Option<sites::Act>>> = const { std::cell::RefCell::new(vec![]) };
}
unsafe extern "C" fn site_act(_: P, code: P) {
    let act = ACTS.with_borrow_mut(|a| a.get_mut(code as usize).and_then(Option::take));
    if let Some(act) = act {
        sites::act(act);
        go("Privacy");
    }
}
// Opens the settings of the site that the menu at the left of the address shows.
pub unsafe fn manage() {
    MANAGING.set(true);
    go("Privacy");
}
thread_local! {
    // Whether the profiles page is being drawn, and whether Privacy shows another list.
    static MANAGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static IMPORTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
pub unsafe fn write_flag(key: &str, start: bool) {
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
        files::write("tabs.txt", &written(session));
    }
}
pub fn saved_tabs() -> Session {
    if !pref("restore", false) {
        return Session::default();
    }
    read(&files::read("tabs.txt"))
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
    if name != "Profiles" {
        PERSON.set(None);
    }
    if name != "Privacy" {
        IMPORTING.set(false);
        MANAGING.set(false);
    }
    match name {
        "Privacy" if MANAGING.get() => {
            option(body, &sites::heading(), "What sites may do and what they store on this PC.", "Back", false, 65);
            ACTS.with_borrow_mut(Vec::clear);
            for row in sites::rows() {
                let buttons: Vec<_> = row.buttons.into_iter().map(|(label, on, act)| {
                    let n = ACTS.with_borrow_mut(|a| {
                        a.push(Some(act));
                        a.len() - 1
                    });
                    (label, on, SITE + n)
                }).collect();
                card(body, &row.title, &row.detail, &buttons);
            }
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
            if !private() {
                toggle(body, "Reopen tabs on launch", "Bring back the tabs of this profile from last time. Only the one in front loads.", pref("restore", false), 40);
            }
            caption("New tab");
            toggle(body, "Mountain wallpaper", "Turn off for a solid dark background.", panels::wallpaper(), 15);
            toggle(body, "Developer tools at the side", "Off opens them in a window of their own.", pref("tools_side", true), 49);
            toggle(body, "Clock and greeting", "Show local time and date in place of the wordmark.", clock, 1);
            toggle(body, "Site shortcuts", "Show quick links below the search field.", shortcuts, 2);
        }
        "Performance" => {
            option(body, &format!("{} MB memory", memory()), "ViewZero and its web processes, read when this page opens.", "Unload tabs", false, 5);
            option(body, "Suspend inactive pages", "The Linux engine has no switch for this. It already slows pages you are not looking at.", "Automatic", false, SOON);
            toggle(body, "Unload tabs after 30 minutes", "Keeps tabs that play audio or hold typed text. Reopening reloads the page.", pref("unload", true), 90);
            toggle(body, "Start the engine while typing", "Start the engine on this PC before you submit an address. No prefetch.", pref("warm", true), 91);
            caption("How memory is managed");
            info("The home screen runs without starting the web engine.");
            info("Unloading discards page state. Select an unloaded tab to fetch it again.");
        }
        "Shields" => {
            caption("Ad and tracker protection");
            option(body, "Network filters", "Use the shield in the address bar to inspect or pause blocking.", "View shield", false, 41);
            toggle(body, "Hide page elements", "Remove the boxes that adverts leave behind, as soon as they appear.", pref("hide", true), 70);
            toggle(body, "Make this PC hard to recognise", "Sites get slightly different pictures and sounds, so they cannot follow you without cookies.", pref("fingers", false), 71);
            toggle(body, "Strict tracking prevention", "Limit cross-site tracking by known trackers.", pref("strict", false), 42);
            caption("Filter lists");
            let (v, status) = shield::lists::inspect();
            info(&format!("EasyList    {}          EasyPrivacy    {}", v[0], v[1]));
            if private() {
                info("Private windows read saved lists and skip network updates.");
            } else {
                toggle(body, "Automatic updates", "Check easylist.to every four days while the browser is running.", pref("lists", true), 72);
                option(body, "List status", &status, "Update now", true, 73);
            }
            info("Engine by Brave Software. Filter data by the EasyList authors.");
        }
        "Privacy" => {
            let engine = if pref("brave", false) { "Brave" } else if pref("duck", false) { "DuckDuckGo" } else { "Google" };
            option(body, "Search engine", "Google, DuckDuckGo or Brave Search. A click changes it.", engine, true, 43);
            toggle(body, "Search suggestions", "Sends searches to your search engine as you type. Never in private windows.", pref("suggest", true), 92);
            toggle(body, "Always use secure connections", "Try HTTPS first and ask before opening a site without it.", pref("secure", true), 66);
            toggle(body, "Let sites ask for access", "Camera, microphone, location and more. Off blocks every question.", pref("ask", true), 44);
            option(body, "Site permissions", "Sites with choices of their own.", "Manage", false, 64);
            if !private() {
                toggle(body, "Save browsing history", "Up to 2,000 recent addresses, encrypted on this PC.", pref("history", true), 45);
                toggle(body, "Ask where to save downloads", "When off, files go to your Downloads folder.", pref("confirm", false), 46);
                option(body, "Import from another browser", "Bring your bookmarks and history from Brave, Chrome, Firefox and others.", "Import", false, 62);
            }
            option(body, "Timed private window", "Automatically closes after 15 minutes. Unsaved forms will be lost.", "Open", false, 47);
            option(body, "Clear browsing data", "Choose what to delete now, or every time you close ViewZero.", "Choose", false, 8);
            caption("Privacy defaults");
            info("Access is granted per site. You can change it at the left of the address.");
            info("Notifications are blocked unless you allow them for a site.");
            info("DNS resolution is managed by the operating system.");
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
                for (i, name) in done.iter().enumerate() {
                    let there = torrent::folder().is_some_and(|f| f.join(name).exists());
                    let about = if there { "Saved in the torrents folder" } else { "Deleted or moved" };
                    let show = [("Open folder", false, TORRENT + DONE + i)];
                    card(body, name, about, if there { &show } else { &[] });
                }
                option(body, "Finished list", "The files stay on this PC.", "Clear", false, TORRENT + 1);
            }
        }
        "Translation" => {
            option(body, "Your language", "Pages in other languages can be translated to this one.", tools::translate::mine_name(), false, 93);
            toggle(body, "Offer to translate", "Show a button on pages in another language.", pref("translate", true), 94);
            caption("Languages on this PC");
            let list = tools::translate::installed();
            if list.is_empty() {
                info("None yet. A language is downloaded when you translate from it for the first time.");
            }
            for (i, (_, name, size)) in list.iter().enumerate() {
                option(body, name, &format!("{} MB, from Mozilla", (size >> 20).max(1)), "Remove", false, LANGUAGE + i);
            }
            info("Translation runs on this PC. The engine and each language are downloaded once from Mozilla.");
        }
        "Profiles" => {
            let all = persons::all();
            if let Some((id, color)) = PERSON.get() {
                caption(if id.is_some() { "Change this profile" } else { "New profile" });
                let name = match id {
                    Some(id) => all.list.iter().find(|p| p.id == id).map_or(String::new(), |p| p.name.clone()),
                    None => persons::suggested(&all),
                };
                words(body, "label", "Name");
                let field = gtk_entry_new();
                gtk_entry_set_text(field, c(&PERSON_NAME.with_borrow(|n| n.clone().unwrap_or(name))).as_ptr());
                gtk_entry_set_max_length(field, 30);
                on(field, "activate", profile_act as P, PEOPLE + 13);
                gtk_box_pack_start(body, field, 0, 0, 0);
                PERSON_FIELD.set(field);
                words(body, "label", "Color");
                let line = gtk_box_new(0, 6);
                for (i, (name, light, _)) in panels::THEMES.iter().enumerate() {
                    let b = gtk_button_new();
                    gtk_widget_set_name(b, if i == color { c"chosen".as_ptr() } else { c"theme".as_ptr() });
                    gtk_widget_set_tooltip_text(b, c(name).as_ptr());
                    let dot = format!(r##"<circle cx="11" cy="11" r="11" fill="rgb({},{},{})"/>"##, light >> 16, light >> 8 & 255, light & 255);
                    gtk_container_add(b, art::image(22, 22, &dot));
                    on(b, "clicked", profile_act as P, PEOPLE + i);
                    gtk_box_pack_start(line, b, 0, 0, 0);
                }
                gtk_box_pack_start(body, line, 0, 0, 4);
                if id.is_none() {
                    info("It starts empty, with its own history, bookmarks, Vault, extensions and settings.");
                }
                let line = gtk_box_new(0, 10);
                button(line, if id.is_some() { "Save" } else { "Create" }, "main", 150, PEOPLE + 13);
                button(line, "Cancel", "soft", 120, PEOPLE + 14);
                gtk_box_pack_start(body, line, 0, 0, 4);
                return;
            }
            for p in &all.list {
                let here = p.id == persons::id();
                let code = PEOPLE + 100 + p.id as usize * 4;
                let mut buttons = vec![];
                if !here {
                    buttons.push(("Open", true, code));
                }
                buttons.push(("Edit", false, code + 1));
                if !here && p.id != 0 {
                    buttons.push(("Delete", false, code + 2));
                }
                let about = match (here, p.id) {
                    (true, _) => "This window",
                    (_, 0) => "The first profile",
                    _ => "On this PC",
                };
                let row = card(body, &p.name, about, &buttons);
                let face = persons::face(p, 40);
                gtk_box_pack_start(row, face, 0, 0, 0);
                gtk_box_reorder_child(row, face, 0);
            }
            option(body, "Another profile", "For work, school or someone else on this PC.", "Create new", true, PEOPLE + 15);
            option(body, "Guest mode", "A window that starts empty and keeps nothing.", "Open", false, 48);
            if all.list.len() > 1 {
                toggle(body, "Ask at the start", "Off opens the profile that you used last.", all.ask, PEOPLE + 16);
            }
            info("Each profile has its own history, bookmarks, Vault, sign-ins, extensions and settings.");
            info("They are stored only on this PC. No account and no online service is involved.");
        }
        "Downloads" => {
            option(body, "Downloads folder", "Where your files are saved.", "Open", false, 9);
            let list = downloads::list();
            if list.is_empty() {
                info("Nothing here yet.");
            }
            FILES.with_borrow_mut(Vec::clear);
            for (i, e) in list.into_iter().enumerate() {
                let mut buttons = vec![];
                if !e.gone && !e.path.is_empty() {
                    buttons.push(("Open folder", false, FILE + i * 2));
                }
                if e.line.is_some() {
                    buttons.push(("Remove", false, FILE + i * 2 + 1));
                }
                card(body, &e.name, if e.gone { downloads::GONE } else { &e.detail }, &buttons);
                FILES.with_borrow_mut(|f| f.push((e.path, e.line)));
            }
        }
        "History" if private() => info("Private windows do not save this list."),
        "History" => {
            filter(body, "Clear list", 7);
            let text = files::read("history.txt");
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
            for url in extra::marks() {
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
            if private() {
                info("Private windows do not look for updates.");
            } else {
                let (title, about, label, install) = update::row();
                option(body, &title, &about, label, install, if install { 74 } else { 10 });
                toggle(body, "Look for updates at launch", "Asks GitHub for the latest version. Nothing installs without your OK.", pref("app_updates", true), 75);
                toggle(body, "Look for extension updates at launch", "Asks the Chrome Web Store. A dot on the Extensions button shows what it found.", pref("ext_updates", true), 76);
            }
            option(body, "What's new", "The changes in every version of ViewZero.", "Show", false, 77);
            if !private() {
                let ours = is_default();
                option(body, "Default browser", if ours { "Links from other apps open in ViewZero." } else { "Open links from other apps in ViewZero." }, if ours { "Default" } else { "Make default" }, false, if ours { SOON } else { 78 });
            }
            option(body, "EasyList and EasyPrivacy", "The EasyList authors • CC BY-SA 3.0", "Licenses", false, 12);
            option(body, "adblock-rust", "Brave Software • MPL 2.0", "Source", false, 13);
        }
        other => info(&format!("{other} is not available on Linux yet.")),
    }
    LINKED.with_borrow_mut(|l| *l = linked);
}
unsafe extern "C" fn profile_act(_: P, code: P) {
    let n = code as usize - PEOPLE;
    let id = (n.saturating_sub(100) / 4) as u32;
    let all = persons::all();
    match n {
        0..=11 => {
            // The name that is being typed stays.
            PERSON_NAME.set(Some(string(gtk_entry_get_text(PERSON_FIELD.get()))));
            PERSON.set(PERSON.get().map(|p| (p.0, n)));
        }
        13 => {
            let Some((id, color)) = PERSON.get() else { return };
            let name = string(gtk_entry_get_text(PERSON_FIELD.get()));
            let done = match id {
                Some(id) => persons::edit(id, &name, color),
                None => persons::create(&name, color).is_some(),
            };
            if !done {
                extra::alert("The profile could not be saved on this PC.");
            }
            PERSON.set(None);
        }
        14 => PERSON.set(None),
        15 if all.list.len() >= persons::MOST => extra::alert("There is no room for another profile.\n\nDelete one that you no longer need."),
        15 => person(None, persons::free_color(&all)),
        16 => persons::ask_at_start(!all.ask),
        _ => match (n - 100) % 4 {
            0 => {
                if !persons::open(id) {
                    extra::alert("The new window could not be opened.");
                }
            }
            1 => {
                if let Some(p) = all.list.iter().find(|p| p.id == id) {
                    person(Some(id), p.color);
                }
            }
            _ => persons::remove(id),
        },
    }
    go("Profiles");
    if PERSON.get().is_some() {
        gtk_widget_grab_focus(PERSON_FIELD.get());
    }
}
fn person(id: Option<u32>, color: usize) {
    PERSON_NAME.set(None);
    PERSON.set(Some((id, color)));
}
// A profile that was made in the start window gets its name here.
pub unsafe fn name_profile() {
    if std::env::var_os("VIEWZERO_NAME").is_some() {
        std::env::remove_var("VIEWZERO_NAME");
        if let Some(p) = persons::current() {
            person(Some(p.id), p.color);
            go("Profiles");
        }
    }
}
unsafe extern "C" fn import_act(_: P, code: P) {
    let n = code as usize;
    let list = importer::sources();
    let Some(source) = list.get(n / 2) else { return };
    let (what, added) = if n % 2 == 0 {
        let added = importer::take_bookmarks(source);
        extra::bookmarks_changed();
        ("bookmarks", added)
    } else {
        ("history pages", importer::take_history(source))
    };
    extra::alert(&match added {
        Some(count) => format!("Imported {count} new {what} from {}.", source.name),
        None => format!("{} could not be read. Close that browser and try again.", source.name),
    });
}
fn is_default() -> bool {
    std::process::Command::new("xdg-settings").args(["get", "default-web-browser"]).output().is_ok_and(|o| o.stdout.starts_with(b"viewzero.desktop"))
}
unsafe extern "C" fn act(pressed: P, code: P) {
    let code = code as usize;
    let name = NAV[STATE.with_borrow(|s| s.section)].0;
    if code >= LANGUAGE {
        if let Some(l) = tools::translate::installed().get(code - LANGUAGE) {
            tools::translate::remove_language(&l.0);
        }
        return go(name);
    }
    if code >= 100 {
        let (row, what) = ((code - 100) / 10, (code - 100) % 10);
        let url = LINKED.with_borrow(|l| l.get(row).cloned());
        match (what, url) {
            (0, Some(url)) => {
                close();
                dispatch(Event::Input(url));
            }
            (1, Some(url)) => {
                if !extra::mark(&url) {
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
        7 => {
            if ask::ask("Delete the whole history?\n\nThis cannot be undone.", "Delete", "Cancel", Kind::Danger) {
                files::remove("history.txt");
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
        91 => flip("warm", true, name),
        92 => flip("suggest", true, name),
        49 => flip("tools_side", true, name),
        41 => shield::panel(pressed, NIL),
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
        62 => {
            IMPORTING.set(true);
            go("Privacy");
        }
        63 => {
            IMPORTING.set(false);
            go("Privacy");
        }
        64 | 65 => {
            // From one site back to the list, and from the list to the privacy settings.
            let list = code == 64 || sites::close();
            MANAGING.set(list);
            go("Privacy");
        }
        66 => flip("secure", true, name),
        70 => flip("hide", true, name),
        74 => update::install_found(),
        75 => flip("app_updates", true, name),
        76 => flip("ext_updates", true, name),
        77 => update::news(),
        78 => {
            // The desktop keeps this choice. Any other browser can take it back.
            let done = std::process::Command::new("xdg-settings").args(["set", "default-web-browser", "viewzero.desktop"]).status().is_ok_and(|s| s.success());
            if !done || !is_default() {
                extra::alert("The default browser could not be changed here.\n\nChoose ViewZero in the settings of your desktop.");
            }
            go(name);
        }
        71 => {
            flip("fingers", false, name);
            shield::renew_script();
        }
        72 => flip("lists", true, name),
        73 => {
            shield::lists::update(true);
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
                files::remove("bookmarks.txt");
                files::remove("bookmark-titles.txt");
                extra::bookmarks_changed();
                go(name);
            }
        }
        12 | 13 | 79..=81 => {
            close();
            let url = match code {
                12 => "https://easylist.to/pages/licence.html",
                13 => "https://github.com/brave/adblock-rust",
                79 => DONATE,
                _ => AUTHORS[code as usize - 80].0,
            };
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
