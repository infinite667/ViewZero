// The row of tabs, or the list at the side, with pinned tabs and tab groups. The rules for
// their order are in groups.rs, which Windows uses too.
use super::*;
use std::cell::RefCell;
// The same colours as on Windows. Capital letters keep the theme from changing them.
const COLORS: [&str; 8] = ["#9EA3B8", "#5B9DFF", "#FF6B6B", "#FFC94D", "#5FD38D", "#FF7AC3", "#AF86FF", "#4FD8E8"];
const SPEAKER: &str = r##"<path d="M3 7h3l4-3v10l-4-3H3z M12.5 6.5q2 2.5 0 5" fill="none" stroke="#f8f7ff" stroke-width="1.4" stroke-linejoin="round"/>"##;
const MUTED: &str = r##"<path d="M3 7h3l4-3v10l-4-3H3z M12.5 7l4 4 M16.5 7l-4 4" fill="none" stroke="#f8f7ff" stroke-width="1.4" stroke-linejoin="round"/>"##;
#[repr(C)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_get_style_context(w: P) -> P;
    fn gtk_style_context_add_class(context: P, name: Str);
    fn gtk_separator_menu_item_new() -> P;
    fn gtk_menu_item_set_submenu(item: P, menu: P);
    fn gtk_menu_popup_at_pointer(menu: P, event: P);
    fn gtk_widget_set_sensitive(w: P, on: i32);
    fn gtk_widget_get_allocated_width(w: P) -> i32;
    fn gtk_widget_translate_coordinates(from: P, to: P, x: i32, y: i32, to_x: *mut i32, to_y: *mut i32) -> i32;
    fn gtk_widget_get_parent(w: P) -> P;
    fn gtk_popover_new(relative_to: P) -> P;
    fn gtk_popover_set_pointing_to(p: P, rect: *const Rect);
    fn gtk_popover_set_position(p: P, position: i32);
    fn gtk_popover_popdown(p: P);
    fn gtk_gesture_drag_new(w: P) -> P;
    fn gtk_scrolled_window_new(horizontal: P, vertical: P) -> P;
    fn gtk_scrolled_window_set_policy(s: P, horizontal: i32, vertical: i32);
    fn gtk_scrolled_window_get_hadjustment(s: P) -> P;
    fn gtk_adjustment_clamp_page(a: P, from: f64, to: f64);
    fn gtk_scrolled_window_set_propagate_natural_width(s: P, on: i32);
    fn gtk_widget_get_preferred_width(w: P, minimum: *mut i32, natural: *mut i32);
    fn gtk_gesture_set_state(gesture: P, state: i32) -> i32;
    fn gtk_event_controller_set_propagation_phase(controller: P, phase: i32);
    fn gtk_event_controller_get_widget(controller: P) -> P;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_set_data_full(object: P, key: Str, data: P, destroy: unsafe extern "C" fn(P));
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_event_get_button(e: P, button: *mut u32) -> i32;
}
#[derive(Clone)]
enum Pick {
    Tab(Do),
    Reopen,
    Turn,
}
thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
    static PICKS: RefCell<Vec<Pick>> = const { RefCell::new(vec![]) };
    static MENU: Cell<P> = const { Cell::new(NIL) };
    static POPOVER: Cell<P> = const { Cell::new(NIL) };
}
// What the strip shows now, for the menus.
#[derive(Default)]
struct Shown {
    // Key, pinned, muted and group of each tab.
    tabs: Vec<(u64, bool, bool, u32)>,
    groups: Vec<Group>,
}
unsafe fn class(w: P, name: &str) {
    gtk_style_context_add_class(gtk_widget_get_style_context(w), c(name).as_ptr());
}
pub fn style() -> String {
    let mut css = String::from(
        r#"#titlebar button.chip, #side button.chip { border:none; border-radius:7px; padding:2px 8px; min-height:20px; min-width:14px; color:#15131c; font-weight:700; font-size:12px; }
        button.chip label { color:#15131c; font-weight:700; font-size:12px; }
        #titlebar button.pin, #side button.pin { padding:0; border:none; }
        popover#group { background-color:#1a1921; border:1px solid #3d3654; border-radius:10px; padding:10px; }
        popover#group box, popover#group label { background-color:transparent; }
        popover#group label.muted { color:#bab5c9; font-weight:600; }
        popover#group entry { background-color:#101016; border:1px solid #46405a; min-height:30px; }
        popover#group entry:focus { border-color:#af86ff; }
        popover#group button.dot { min-width:24px; min-height:24px; padding:0; border:2px solid transparent; border-radius:14px; }
        popover#group button.dot label { color:#15131c; font-weight:700; }
        popover#group button.row { background:transparent; border:none; padding:5px 9px; }
        popover#group button.row:hover { background-color:#3d3654; }
        menu separator { background-color:#353043; min-height:1px; margin:3px 5px; }"#,
    );
    for (i, color) in COLORS.iter().enumerate() {
        css.push_str(&format!(
            "#titlebar button.chip.g{i}, #side button.chip.g{i}, popover#group button.dot.g{i} {{ background-image:none; background-color:{color}; }}
             #titlebar box#tab.g{i} {{ box-shadow:inset 0 -2px {color}; }}
             #titlebar box#front.g{i} {{ background-image:linear-gradient({color},{color}); }}
             #side box#tab.g{i}, #side box#front.g{i} {{ box-shadow:inset 3px 0 {color}; }}"
        ));
    }
    css
}
fn size(n: usize) -> String {
    format!("{n} {}", if n == 1 { "tab" } else { "tabs" })
}
unsafe fn pointed(e: P) -> u32 {
    let mut n = 0;
    gdk_event_get_button(e, &mut n);
    n
}
// The right button opens the menu, and the middle one closes the tab.
unsafe extern "C" fn tab_pressed(_: P, e: P, i: P) -> i32 {
    match pointed(e) {
        2 => command(CloseAt(i as usize)),
        3 => tab_menu(i as usize, e),
        _ => return 0,
    }
    1
}
// The left button belongs to the tab, so the title bar does not move the window with it.
unsafe extern "C" fn held(gesture: P, _: f64, _: f64, _: P) {
    gtk_gesture_set_state(gesture, 1);
}
// A tab that was dragged moves as many places as it was pulled. Otherwise it was a click.
unsafe extern "C" fn let_go(gesture: P, x: f64, y: f64, i: P) {
    let w = gtk_event_controller_get_widget(gesture);
    let vertical = panels::vertical();
    let (moved, aside) = if vertical { (y, x) } else { (x, y) };
    let tab = gtk_widget_get_parent(w);
    let one = f64::from(if vertical { gtk_widget_get_allocated_height(tab) } else { gtk_widget_get_allocated_width(tab) }).max(1.0);
    let places = (moved / one).round() as i32;
    let Some(key) = SHOWN.with_borrow(|s| s.tabs.get(i as usize).map(|t| t.0)) else { return };
    if places == 0 {
        // Nothing happens when the pointer left the tab's row.
        if aside.abs() < 40.0 {
            select(NIL, i);
        }
        return;
    }
    for _ in 0..places.unsigned_abs().min(100) {
        dispatch(Event::Tabs(Do::Step(key, places > 0)));
    }
}
unsafe fn draggable(w: P, i: usize) {
    let gesture = gtk_gesture_drag_new(w);
    // Before the button and the window see the press.
    gtk_event_controller_set_propagation_phase(gesture, 1);
    on(gesture, "drag-begin", held as P, 0);
    on(gesture, "drag-end", let_go as P, i);
    // It goes when the button goes.
    g_object_set_data_full(w, c"viewzero-drag".as_ptr(), gesture, g_object_unref);
}
unsafe extern "C" fn sound(_: P, key: P) {
    dispatch(Event::Tabs(Do::Mute(key as u64)))
}
unsafe extern "C" fn fold(_: P, id: P) {
    vault::page::close();
    dispatch(Event::Tabs(Do::Fold(id as u32)))
}
unsafe extern "C" fn chip_pressed(chip: P, e: P, id: P) -> i32 {
    if pointed(e) != 3 {
        return 0;
    }
    group_menu(chip, id as u32);
    1
}
thread_local! {
    static TITLEBAR: Cell<P> = const { Cell::new(NIL) };
    static WIDTH: Cell<i32> = const { Cell::new(0) };
    static WAITING: Cell<bool> = const { Cell::new(false) };
    // The place of the row and the tab in front.
    static ROOM: Cell<P> = const { Cell::new(NIL) };
    static FRONT: Cell<P> = const { Cell::new(NIL) };
}
unsafe extern "C" fn fit(_: P) -> i32 {
    WAITING.set(false);
    dispatch(Event::Refresh);
    0
}
// The tabs share the new width a moment after the window has another size.
unsafe extern "C" fn sized(bar: P, _: P, _: P) {
    let wide = gtk_widget_get_allocated_width(bar);
    if WIDTH.replace(wide) != wide && !WAITING.replace(true) {
        g_timeout_add(60, fit, NIL);
    }
}
// Holds the row in the title bar. It gets as much room as there is and asks for none.
pub unsafe fn hold(bar: P, strip: P) -> P {
    TITLEBAR.set(bar);
    on(bar, "size-allocate", sized as P, 0);
    let room = gtk_scrolled_window_new(NIL, NIL);
    // 3 is "no bar, but it can be narrower", 2 is never.
    gtk_scrolled_window_set_policy(room, 3, 2);
    gtk_scrolled_window_set_propagate_natural_width(room, 1);
    gtk_container_add(room, strip);
    ROOM.set(room);
    room
}
// With very many tabs, the one in front stays in sight.
unsafe extern "C" fn bring(_: P) -> i32 {
    let (tab, mut x, mut y) = (FRONT.get(), 0, 0);
    if !tab.is_null() && gtk_widget_translate_coordinates(tab, TABS.get(), 0, 0, &mut x, &mut y) != 0 {
        let end = x + gtk_widget_get_allocated_width(tab);
        gtk_adjustment_clamp_page(gtk_scrolled_window_get_hadjustment(ROOM.get()), x.into(), end.into());
    }
    0
}
pub unsafe fn draw(b: &Browser) {
    let vertical = panels::vertical();
    let side = SIDE.get();
    FRONT.set(NIL);
    gtk_container_foreach(side, remove, NIL);
    gtk_container_foreach(TABS.get(), remove, NIL);
    gtk_widget_set_visible(side, vertical as i32);
    let strip = if vertical { side } else { TABS.get() };
    if RESTORED.get() && keeps_session() {
        vault::page::save_tabs(&b.save());
    }
    OPEN_TABS.with_borrow_mut(|o| *o = (b.tabs.iter().map(|t| t.label()).collect(), b.at));
    TAB_VIEWS.set(b.tabs.iter().map(|t| t.view.as_ref().map_or(0, |v| v.0 as usize)).collect());
    ext::run::front_changed();
    SHOWN.with_borrow_mut(|s| {
        s.tabs = b.tabs.iter().map(|t| (t.key, t.pinned, t.muted, t.group)).collect();
        s.groups = b.groups.clone();
    });
    // Tabs share the row, as on Windows.
    let window = (f64::from(WIDTH.get()) / scale()) as i32;
    // The row is empty now, so this is what the buttons beside it need.
    let mut beside = 0;
    gtk_widget_get_preferred_width(TITLEBAR.get(), &mut beside, std::ptr::null_mut());
    let beside = (f64::from(beside) / scale()) as i32 + 46 + 3 * b.tabs.len() as i32;
    let row = if window > 500 { window - beside } else { 900 };
    let pinned = b.tabs.iter().filter(|t| t.pinned).count() as i32;
    let shared = (0..b.tabs.len()).filter(|i| !b.tabs[*i].pinned && !b.folded(*i)).count() as i32;
    let wide = ((row - pinned * 45 - b.groups.len() as i32 * 90) / shared.max(1)).clamp(76, 225);
    let mut last = 0;
    for (i, t) in b.tabs.iter().enumerate() {
        let group = b.groups.iter().find(|g| g.id == t.group && t.group != 0);
        if t.group != last {
            last = t.group;
            if let Some(g) = group {
                let count = b.tabs.iter().filter(|t| t.group == g.id).count();
                let name = if g.name.is_empty() { size(count) } else { g.name.chars().take(18).collect() };
                let chip = gtk_button_new_with_label(c(&format!("{name}  {}", if g.folded { "▸" } else { "▾" })).as_ptr());
                class(chip, "chip");
                class(chip, &format!("g{}", g.color % 8));
                gtk_widget_set_valign(chip, 3);
                gtk_widget_set_halign(chip, 1);
                on(chip, "clicked", fold as P, g.id as usize);
                on(chip, "button-press-event", chip_pressed as P, g.id as usize);
                gtk_box_pack_start(strip, chip, 0, 0, 0);
            }
        }
        if b.folded(i) {
            continue;
        }
        let tab = gtk_box_new(0, 0);
        if i == b.at && !vertical {
            FRONT.set(tab);
        }
        gtk_widget_set_name(tab, if i == b.at { c"front".as_ptr() } else { c"tab".as_ptr() });
        if let Some(g) = group {
            class(tab, &format!("g{}", g.color % 8));
        }
        // 32 high and in the middle of the row, as on Windows.
        if !vertical {
            gtk_widget_set_valign(tab, 3);
        }
        if t.pinned {
            // Only the picture, as on Windows.
            let pin = gtk_button_new();
            gtk_button_set_image(pin, art::mark());
            gtk_widget_set_name(pin, c"flat".as_ptr());
            class(pin, "pin");
            gtk_widget_set_tooltip_text(pin, c(&t.name()).as_ptr());
            gtk_widget_set_size_request(pin, 42, -1);
            on(pin, "clicked", select as P, i);
            on(pin, "button-press-event", tab_pressed as P, i);
            draggable(pin, i);
            gtk_box_pack_start(tab, pin, 1, 1, 0);
            gtk_box_pack_start(strip, tab, 0, 0, 0);
            continue;
        }
        gtk_widget_set_size_request(tab, wide, -1);
        let noisy = t.playing || t.muted;
        let letters = ((wide - if noisy { 72 } else { 44 }) / 8).max(3) as usize;
        let name: String = t.label().chars().take(letters).collect();
        let logo = art::mark();
        gtk_widget_set_valign(logo, 3);
        gtk_box_pack_start(tab, logo, 0, 0, 10);
        let title = gtk_button_new_with_label(c(&name).as_ptr());
        gtk_label_set_xalign(gtk_bin_get_child(title), 0.0);
        gtk_widget_set_name(title, c"flat".as_ptr());
        gtk_widget_set_tooltip_text(title, c(&t.name()).as_ptr());
        // A click made by the keyboard. The pointer is handled by the drag.
        on(title, "clicked", select as P, i);
        on(title, "button-press-event", tab_pressed as P, i);
        draggable(title, i);
        gtk_box_pack_start(tab, title, 1, 1, 0);
        if noisy {
            let speaker = gtk_button_new();
            gtk_button_set_image(speaker, art::image(18, 18, if t.muted { MUTED } else { SPEAKER }));
            gtk_widget_set_name(speaker, c"flat".as_ptr());
            gtk_widget_set_valign(speaker, 3);
            gtk_widget_set_tooltip_text(speaker, if t.muted { c"Unmute tab".as_ptr() } else { c"Mute tab".as_ptr() });
            on(speaker, "clicked", sound as P, t.key as usize);
            gtk_box_pack_start(tab, speaker, 0, 0, 0);
        }
        let x = icon_button("close", "Close tab");
        on(x, "clicked", close_tab as P, i);
        gtk_box_pack_start(tab, x, 0, 0, 0);
        gtk_box_pack_start(strip, tab, 0, 0, 0);
    }
    let new = icon_button("plus", "New tab");
    on(new, "clicked", click as P, 4);
    gtk_box_pack_start(strip, new, 0, 0, 0);
    gtk_widget_show_all(strip);
    g_timeout_add(30, bring, NIL);
}
// ---- The menu of a tab
unsafe extern "C" fn picked(_: P, n: P) {
    let Some(pick) = PICKS.with_borrow(|p| p.get(n as usize).cloned()) else { return };
    match pick {
        Pick::Tab(what) => dispatch(Event::Tabs(what)),
        Pick::Reopen => command(Reopen),
        Pick::Turn => {
            panels::flip_vertical();
            panels::apply();
            dispatch(Event::Refresh);
        }
    }
}
unsafe fn item(menu: P, label: &str, enabled: bool, pick: Pick) {
    let item = gtk_menu_item_new_with_label(c(label).as_ptr());
    gtk_widget_set_sensitive(item, enabled as i32);
    let n = PICKS.with_borrow_mut(|p| {
        p.push(pick);
        p.len() - 1
    });
    on(item, "activate", picked as P, n);
    gtk_menu_shell_append(menu, item);
}
unsafe fn line(menu: P) {
    gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
}
unsafe fn tab_menu(i: usize, event: P) {
    let (tab, groups, counts, last, others) = SHOWN.with_borrow(|s| {
        let loose = |n: &usize| !s.tabs[*n].1;
        let counts: Vec<usize> = s.groups.iter().map(|g| s.tabs.iter().filter(|t| t.3 == g.id).count()).collect();
        (
            s.tabs.get(i).copied(),
            s.groups.clone(),
            counts,
            !(i + 1..s.tabs.len()).any(|n| loose(&n)),
            (0..s.tabs.len()).any(|n| n != i && loose(&n)),
        )
    });
    let Some((k, pinned, muted, group)) = tab else { return };
    let old = MENU.replace(NIL);
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    PICKS.with_borrow_mut(Vec::clear);
    let menu = gtk_menu_new();
    MENU.set(menu);
    let act = |label: &str, enabled: bool, what: Do| unsafe { item(menu, label, enabled, Pick::Tab(what)) };
    act("Reload", true, Do::Reload(k));
    act("Duplicate", true, Do::Copy(k));
    act(if pinned { "Unpin tab" } else { "Pin tab" }, true, Do::Pin(k));
    act(if muted { "Unmute tab" } else { "Mute tab" }, true, Do::Mute(k));
    line(menu);
    if groups.iter().all(|g| g.id == group) {
        act("Add to new group", true, Do::Join(k, 0));
    } else {
        let more = gtk_menu_item_new_with_label(c"Add to group".as_ptr());
        let list = gtk_menu_new();
        item(list, "New group", true, Pick::Tab(Do::Join(k, 0)));
        line(list);
        for (g, count) in groups.iter().zip(counts).filter(|(g, _)| g.id != group) {
            let name = if g.name.is_empty() { format!("Group with {}", size(count)) } else { g.name.clone() };
            item(list, &name, true, Pick::Tab(Do::Join(k, g.id)));
        }
        gtk_menu_item_set_submenu(more, list);
        gtk_menu_shell_append(menu, more);
    }
    if group != 0 {
        act("Remove from group", true, Do::Leave(k));
    }
    line(menu);
    act("Close tab", true, Do::Close(k));
    act("Close other tabs", others, Do::Others(k));
    let upright = panels::vertical();
    act(if upright { "Close tabs below" } else { "Close tabs to the right" }, !last, Do::Right(k));
    item(menu, "Reopen closed tab", true, Pick::Reopen);
    line(menu);
    item(menu, if upright { "Show tabs at the top" } else { "Show tabs at the side" }, true, Pick::Turn);
    gtk_widget_show_all(menu);
    gtk_menu_popup_at_pointer(menu, event);
}
// ---- The menu of a group
fn chosen() -> Option<u32> {
    CHOSEN.get()
}
thread_local! {
    static CHOSEN: Cell<Option<u32>> = const { Cell::new(None) };
    static DOTS: Cell<[P; 8]> = const { Cell::new([NIL; 8]) };
}
unsafe extern "C" fn renamed(entry: P, _: P) {
    if let Some(id) = chosen() {
        dispatch(Event::Tabs(Do::Name(id, string(gtk_entry_get_text(entry)))));
    }
}
unsafe fn close_popover() {
    let p = POPOVER.get();
    if !p.is_null() {
        gtk_popover_popdown(p);
    }
}
unsafe extern "C" fn entered(_: P, _: P) {
    close_popover();
}
unsafe extern "C" fn colored(_: P, n: P) {
    let Some(id) = chosen() else { return };
    for (i, dot) in DOTS.get().into_iter().enumerate() {
        gtk_label_set_text(gtk_bin_get_child(dot), if i == n as usize { c"✓".as_ptr() } else { c" ".as_ptr() });
    }
    dispatch(Event::Tabs(Do::Color(id, n as u8)));
}
unsafe extern "C" fn grouped(_: P, what: P) {
    let Some(id) = chosen() else { return };
    close_popover();
    dispatch(Event::Tabs(match what as usize {
        0 => Do::Add(id),
        1 => Do::Ungroup(id),
        _ => Do::CloseGroup(id),
    }));
}
unsafe fn group_menu(chip: P, id: u32) {
    let Some(group) = SHOWN.with_borrow(|s| s.groups.iter().find(|g| g.id == id).cloned()) else { return };
    let old = POPOVER.replace(NIL);
    if !old.is_null() {
        gtk_widget_destroy(old);
    }
    // It hangs on a part that stays, because the name of the group is drawn again.
    let vertical = panels::vertical();
    let base = if vertical { SIDE.get() } else { TITLEBAR.get() };
    let (mut x, mut y) = (0, 0);
    gtk_widget_translate_coordinates(chip, base, 0, 0, &mut x, &mut y);
    let width = gtk_widget_get_allocated_width(chip);
    let at = Rect { x, y, width, height: gtk_widget_get_allocated_height(chip) };
    let pop = gtk_popover_new(base);
    POPOVER.set(pop);
    CHOSEN.set(Some(id));
    gtk_widget_set_name(pop, c"group".as_ptr());
    gtk_popover_set_pointing_to(pop, &at);
    gtk_popover_set_position(pop, if vertical { 1 } else { 3 });
    let body = gtk_box_new(1, 6);
    let heading = gtk_label_new(c"Group name".as_ptr());
    class(heading, "muted");
    gtk_label_set_xalign(heading, 0.0);
    gtk_box_pack_start(body, heading, 0, 0, 0);
    let name = gtk_entry_new();
    gtk_entry_set_text(name, c(&group.name).as_ptr());
    on(name, "changed", renamed as P, 0);
    on(name, "activate", entered as P, 0);
    gtk_box_pack_start(body, name, 0, 0, 0);
    let colors = gtk_box_new(0, 4);
    let mut dots = [NIL; 8];
    for (i, dot) in dots.iter_mut().enumerate() {
        *dot = gtk_button_new_with_label(if i == group.color as usize % 8 { c"✓".as_ptr() } else { c" ".as_ptr() });
        class(*dot, "dot");
        class(*dot, &format!("g{i}"));
        on(*dot, "clicked", colored as P, i);
        gtk_box_pack_start(colors, *dot, 0, 0, 0);
    }
    DOTS.set(dots);
    gtk_box_pack_start(body, colors, 0, 0, 4);
    for (i, label) in ["New tab in this group", "Ungroup", "Close group"].iter().enumerate() {
        let row = gtk_button_new_with_label(c(label).as_ptr());
        class(row, "row");
        gtk_label_set_xalign(gtk_bin_get_child(row), 0.0);
        on(row, "clicked", grouped as P, i);
        gtk_box_pack_start(body, row, 0, 0, 0);
    }
    gtk_container_add(pop, body);
    gtk_widget_show_all(body);
    extra::show_panel(pop);
}
