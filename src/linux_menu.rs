// The menu and Extensions panels, laid out as on Windows.
// The menu lies over the window like on Windows: at the right edge and without an arrow.
use super::*;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_popover_new(relative: P) -> P;
    fn gtk_widget_get_visible(w: P) -> i32;
    fn gtk_label_set_ellipsize(l: P, how: i32);
    fn gtk_popover_popdown(p: P);
    fn gtk_popover_set_position(p: P, position: i32);
    fn gtk_separator_new(orientation: i32) -> P;
    fn gtk_event_box_new() -> P;
    fn gtk_event_box_set_visible_window(b: P, visible: i32);
    fn gtk_scrolled_window_new(horizontal: P, vertical: P) -> P;
    fn gtk_scrolled_window_set_policy(s: P, horizontal: i32, vertical: i32);
    fn gtk_scrolled_window_set_propagate_natural_height(s: P, on: i32);
    fn gtk_scrolled_window_set_max_content_height(s: P, height: i32);
    fn gtk_widget_set_margin_end(w: P, n: i32);
    fn gtk_widget_set_margin_start(w: P, n: i32);
}

thread_local! {
    static MENU: Cell<P> = const { Cell::new(NIL) };
    static STORE: Cell<P> = const { Cell::new(NIL) };
    static UNDER: Cell<P> = const { Cell::new(NIL) };
    pub static PUZZLE: Cell<P> = const { Cell::new(NIL) };
    static OFFER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static ZOOM: Cell<P> = const { Cell::new(NIL) };
}
unsafe fn glyph(path: &str) -> P {
    art::image(18, 18, &format!(r##"<path d="{path}" fill="none" stroke="#f8f7ff" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>"##))
}
unsafe fn text(into: P, s: &str, name: &str, grow: i32) -> P {
    let l = gtk_label_new(c(s).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_xalign(l, 0.0);
    gtk_box_pack_start(into, l, grow, grow, 0);
    l
}
unsafe fn item(into: P, path: &str, label: &str, keys: &str, code: usize) -> P {
    let b = gtk_button_new();
    gtk_widget_set_name(b, c"item".as_ptr());
    let row = gtk_box_new(0, 12);
    gtk_box_pack_start(row, glyph(path), 0, 0, 0);
    text(row, label, "what", 1);
    let k = text(row, keys, "keys", 0);
    // The shortcuts are centred in one column, as on Windows.
    if keys.starts_with("Ctrl") || keys.starts_with("Alt") {
        gtk_label_set_xalign(k, 0.5);
        gtk_widget_set_size_request(k, 98, -1);
    }
    gtk_container_add(b, row);
    on(b, "clicked", act as P, code);
    gtk_box_pack_start(into, b, 0, 0, 0);
    b
}
unsafe fn line(into: P) {
    gtk_box_pack_start(into, gtk_separator_new(0), 0, 0, 3);
}
unsafe fn panel(under: P, width: i32) -> (P, P) {
    let pop = gtk_popover_new(under);
    gtk_widget_set_name(pop, c"panel".as_ptr());
    gtk_popover_set_position(pop, 3);
    let list = gtk_box_new(1, 0);
    gtk_widget_set_size_request(list, width, -1);
    gtk_container_add(pop, list);
    (pop, list)
}

// The menu button opens the menu, and a second click closes it.
pub unsafe fn attach(button: P) {
    on(button, "clicked", toggle as P, 0);
}
unsafe extern "C" fn toggle(_: P, _: P) {
    if !close() {
        open();
    }
}
// Closes the menu. Says whether it was open.
pub unsafe fn close() -> bool {
    let shown = MENU.replace(NIL);
    if shown.is_null() {
        return false;
    }
    gtk_widget_destroy(shown);
    extra::redraw();
    true
}
unsafe extern "C" fn outside(_: P, _: P, _: P) -> i32 {
    close();
    1
}
// Clicks between the rows stay in the menu.
unsafe extern "C" fn inside(_: P, _: P, _: P) -> i32 {
    1
}
unsafe fn event_box() -> P {
    let b = gtk_event_box_new();
    gtk_event_box_set_visible_window(b, 0);
    b
}
unsafe fn open() {
    let layer = vault::page::LAYER.get();
    // Covers the window below the tabs, so a click beside the menu closes it.
    let cover = event_box();
    on(cover, "button-press-event", outside as P, 0);
    let holder = event_box();
    on(holder, "button-press-event", inside as P, 0);
    gtk_widget_set_halign(holder, 2);
    gtk_widget_set_valign(holder, 1);
    gtk_widget_set_margin_top(holder, 48);
    gtk_widget_set_margin_end(holder, sc(10));
    let frame = gtk_box_new(1, 0);
    gtk_widget_set_name(frame, c"drop".as_ptr());
    // A small window scrolls the menu, as on Windows.
    let scroll = gtk_scrolled_window_new(NIL, NIL);
    gtk_scrolled_window_set_policy(scroll, 2, 1);
    gtk_scrolled_window_set_propagate_natural_height(scroll, 1);
    gtk_scrolled_window_set_max_content_height(scroll, (gtk_widget_get_allocated_height(layer) - sc(80)).max(sc(120)));
    let list = gtk_box_new(1, 1);
    gtk_widget_set_size_request(list, 296, -1);
    item(list, "M9 3v12M3 9h12", "New tab", "Ctrl+T", 1);
    item(list, "M4 7h7a4 4 0 0 1 0 8H7M7 4L4 7l3 3", "Reopen closed tab", "Ctrl+Shift+T", 2);
    item(list, "M3 4h12v10H3zM9 7v4M7 9h4", "New window", "Ctrl+N", 3);
    item(list, "M2 9c4-6 10-6 14 0M9 8a2.5 2.5 0 1 0 .1 0z", "New private window", "Ctrl+Shift+N", 4);
    line(list);
    item(list, "M3 9a6 6 0 1 0 2-4.500M3 3v3h3M9 6v3l2 2", "History", "Ctrl+H", 10);
    item(list, "M9 2l2 4.500 5 .500-3.500 3.500 1 5L9 13l-4.500 2.500 1-5L2 7l5-.500z", "Bookmarks", "Ctrl+Shift+B", 11);
    item(list, "M9 2v10M5 8l4 4 4-4M3 16h12", "Downloads", "Ctrl+J", 12);
    item(list, "M6 2h6v10H6zM9 12v4M5 16h8", "Torrents", "", 13);
    item(list, "M3 3h12v12H3zM9 3v12M3 9h12", "Open tabs", "", 14);
    item(list, "M9 3a3 3 0 1 0 .1 0zM3 16c0-7 12-7 12 0", "Profiles", "", 15);
    item(list, "M9 2l6 2v5c0 4-3 6-6 7-3-1-6-3-6-7V4z", "Shields", "", 16);
    line(list);
    let zoom = gtk_box_new(0, 5);
    gtk_widget_set_name(zoom, c"zoom".as_ptr());
    gtk_box_pack_start(zoom, glyph("M8 3a5 5 0 1 0 .1 0zM12 12l4 4"), 0, 0, 9);
    let what = text(zoom, "Zoom", "what", 1);
    // The same distance from the icon as in the other rows.
    gtk_widget_set_margin_start(what, sc(1));
    for (label, code, width) in [("−", 20, 39), ("100%", 21, 70), ("+", 22, 39)] {
        let b = gtk_button_new_with_label(c(label).as_ptr());
        gtk_widget_set_size_request(b, width, 30);
        gtk_widget_set_valign(b, 3);
        on(b, "clicked", act as P, code);
        gtk_box_pack_start(zoom, b, 0, 0, 0);
        if code == 21 {
            ZOOM.set(gtk_bin_get_child(b));
        }
    }
    gtk_box_pack_start(list, zoom, 0, 0, 0);
    item(list, "M2 5h3l1.500-2h5L13 5h3v10H2zM9 7a3 3 0 1 0 .1 0z", "Take screenshot", "Ctrl+Shift+S", 30);
    item(list, "M2 5h10v8H2zM12 8l4-2.500v7L12 10", "Record this page", "Ctrl+Shift+E", 31);
    item(list, "M5 7V2h8v5M3 7h12v7H3zM6 11h6v5H6z", "Print", "Ctrl+P", 32);
    item(list, "M3 3h12v12H3zM5 11l3-3 2 2 3-4", "Performance", "", 17);
    line(list);
    item(list, "M3 5h12M7 5V3h4v2M5 5l1 11h6l1-11", "Delete browsing data", "Ctrl+Shift+Del", 18);
    item(list, "M4 14l1-4 8-8 3 3-8 8zM3 16h12", "Settings", "Ctrl+,", 19);
    item(list, "M4 4l10 10M14 4L4 14", "Exit window", "Alt+F4", 33);
    // Linux has no other place to ask for an update, so it stays at the end.
    item(list, "M9 2v10M5 8l4 4 4-4M3 16h12", "Check for updates", "", 0);
    gtk_container_add(scroll, list);
    gtk_box_pack_start(frame, scroll, 0, 0, 0);
    gtk_container_add(holder, frame);
    gtk_container_add(cover, holder);
    gtk_overlay_add_overlay(layer, cover);
    MENU.set(cover);
    show_zoom();
    gtk_widget_show_all(cover);
}
unsafe fn show_zoom() {
    let level = extra::front_view().map_or(1.0, |v| webkit_web_view_get_zoom_level(v));
    gtk_label_set_text(ZOOM.get(), c(&format!("{:.0}%", level * 100.)).as_ptr());
}

// Under the puzzle button, built anew each time so that it shows what is installed.
// Something was added or updated while the panel was open.
pub unsafe fn extensions_changed() {
    let pop = STORE.get();
    if !pop.is_null() && gtk_widget_get_visible(pop) != 0 {
        extensions(UNDER.get(), NIL);
    }
}
pub unsafe fn dot(on: bool) {
    if !PUZZLE.get().is_null() {
        gtk_widget_set_name(PUZZLE.get(), if on { c"dotted".as_ptr() } else { c"flat".as_ptr() });
    }
}
pub unsafe extern "C" fn extensions(under: P, _: P) {
    UNDER.set(under);
    let old = STORE.replace(NIL);
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    let (pop, list) = panel(under, 370);
    STORE.set(pop);
    let head = gtk_box_new(0, 12);
    let puzzle = art::image(24, 24, r##"<path transform="scale(1.3)" d="M3 5h3.500V4a2 2 0 0 1 4 0v1H13v3h1a2 2 0 0 1 0 4h-1v4H9.500v-1.500a1.500 1.500 0 0 0-3 0V16H3v-3.500h1a1.750 1.750 0 0 0 0-3.500H3z" fill="none" stroke="#af86ff" stroke-width="1.1"/>"##);
    gtk_box_pack_start(head, puzzle, 0, 0, 6);
    text(head, "Extensions", "heading", 1);
    let done = gtk_button_new_with_label(c"Done".as_ptr());
    on(done, "clicked", act as P, 40);
    gtk_box_pack_start(head, done, 0, 0, 0);
    gtk_box_pack_start(list, head, 0, 0, 8);
    if private() {
        text(list, "Extensions do not run in private windows.", "keys", 0);
        gtk_widget_show_all(list);
        extra::show_panel(pop);
        return;
    }
    let offer = extra::front_view().and_then(|v| ext::offered(&string(webkit_web_view_get_uri(v))));
    let all = ext::list();
    if let Some(id) = offer.filter(|id| !all.iter().any(|e| e.id == *id)) {
        OFFER.set(id);
        let b = gtk_button_new_with_label(c"Add this extension to ViewZero".as_ptr());
        gtk_widget_set_name(b, c"main".as_ptr());
        on(b, "clicked", act as P, 42);
        gtk_box_pack_start(list, b, 0, 0, 6);
    }
    let note = ext::note();
    if !note.is_empty() {
        text(list, &note, "keys", 0);
    }
    if all.is_empty() {
        text(list, "No extensions yet. Open one in the store,", "keys", 0);
        text(list, "then press \"Add to ViewZero\" there.", "keys", 0);
    }
    // A long list scrolls inside the panel.
    let cards = gtk_box_new(1, 0);
    if all.len() > 5 {
        let scroll = gtk_scrolled_window_new(NIL, NIL);
        gtk_scrolled_window_set_policy(scroll, 2, 1);
        gtk_widget_set_size_request(scroll, -1, 400);
        gtk_container_add(scroll, cards);
        gtk_box_pack_start(list, scroll, 0, 0, 0);
    } else {
        gtk_box_pack_start(list, cards, 0, 0, 0);
    }
    for (i, e) in all.iter().enumerate() {
        let card = gtk_box_new(1, 6);
        gtk_widget_set_name(card, c"card".as_ptr());
        let row = gtk_box_new(0, 8);
        let title = text(row, &e.name, "strong", 1);
        gtk_label_set_ellipsize(title, 3);
        let small = |into: P, label: &str, what: usize| {
            let b = gtk_button_new_with_label(c(label).as_ptr());
            on(b, "clicked", act as P, 100 + i * 4 + what);
            gtk_box_pack_start(into, b, 0, 0, 0);
            b
        };
        let switch = small(row, if e.on { "On" } else { "Off" }, 0);
        gtk_widget_set_name(switch, if e.on { c"main".as_ptr() } else { c"soft".as_ptr() });
        gtk_box_pack_start(card, row, 0, 0, 0);
        let row = gtk_box_new(0, 7);
        if e.on && e.opens {
            small(row, "Open", 2);
        }
        if e.on && e.options.is_some() {
            small(row, "Settings", 3);
        }
        small(row, "Remove", 1);
        text(row, &format!("Version {}", e.version), "keys", 0);
        gtk_box_pack_start(card, row, 0, 0, 0);
        gtk_box_pack_start(cards, card, 0, 0, 3);
    }
    line(list);
    item(list, "M3 6h12v10H3zM6 6V3h6v3", "Open Extension Store", "›", 41);
    if !all.is_empty() {
        let label = match ext::waiting() {
            0 => "Look for updates".to_owned(),
            1 => "Update 1 extension".to_owned(),
            n => format!("Update {n} extensions"),
        };
        item(list, "M9 2v10M5 8l4 4 4-4M3 16h12", &label, "", 43);
    }
    gtk_widget_show_all(list);
    extra::show_panel(pop);
}

unsafe extern "C" fn act(_: P, code: P) {
    let code = code as usize;
    // The zoom buttons keep the menu open.
    if (20..=22).contains(&code) {
        if let Some(view) = extra::front_view() {
            let now = webkit_web_view_get_zoom_level(view);
            let level = match code {
                20 => (now - 0.1).max(0.5),
                22 => (now + 0.1).min(3.0),
                _ => 1.0,
            };
            webkit_web_view_set_zoom_level(view, level);
            show_zoom();
        }
        return;
    }
    if code >= 100 {
        gtk_popover_popdown(STORE.get());
        if let Some(e) = ext::list().get((code - 100) / 4) {
            match (code - 100) % 4 {
                0 => ext::toggle(&e.id),
                2 => ext::run::click(&e.id, UNDER.get()),
                3 => ext::run::window(&e.id, e.options.as_deref().unwrap_or("")),
                _ => {
                    if ask::ask(&format!("Remove {}?\n\nIts saved settings are deleted too.", e.name), "Remove", "Cancel", ask::Kind::Danger) {
                        ext::remove(&e.id);
                    }
                }
            }
        }
        return;
    }
    if code == 43 {
        ext::update();
        extensions(UNDER.get(), NIL);
        return;
    }
    if code == 42 {
        gtk_popover_popdown(STORE.get());
        ext::add(&OFFER.take());
        return;
    }
    if code == 40 || code == 41 {
        gtk_popover_popdown(STORE.get());
        if code == 41 {
            dispatch(Event::Open("https://chromewebstore.google.com/category/extensions".into()));
        }
        return;
    }
    close();
    match code {
        0 => {
            vault::page::go("About");
            update::check(true);
        }
        1 => command(New),
        2 => command(Reopen),
        3 => command(WindowMode(false)),
        4 => command(WindowMode(true)),
        18 => clear::open(),
        10..=19 => {
            let page = ["History", "Bookmarks", "Downloads", "Torrents", "Open tabs", "Profiles", "Shields", "Performance", "Privacy", "Appearance"];
            vault::page::go(page[code - 10]);
        }
        30 => extra::tool(1),
        31 => extra::tool(2),
        33 => {
            if may_close() {
                quit()
            }
        }
        32 => {
            if let Some(view) = extra::front_view() {
                let job = webkit_print_operation_new(view);
                webkit_print_operation_run_dialog(job, WIN.get());
                g_object_unref(job);
            }
        }
        _ => {}
    }
}
