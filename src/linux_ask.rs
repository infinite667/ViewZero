// The questions and messages of the browser, in the same style as question.rs on Windows.
use super::*;
use std::time::Instant;
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    // Enter agrees.
    Plain,
    // Enter refuses, because the answer opens something up.
    Careful,
    // Enter refuses, and the button is red.
    Danger,
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_dialog_new() -> P;
    fn gtk_dialog_response(d: P, id: i32);
    fn gtk_dialog_get_content_area(d: P) -> P;
    fn gtk_window_set_transient_for(w: P, parent: P);
    fn gtk_window_set_modal(w: P, on: i32);
    fn gtk_window_set_resizable(w: P, on: i32);
    fn gtk_window_set_position(w: P, position: i32);
    fn gtk_label_set_line_wrap(l: P, on: i32);
    fn gtk_label_set_line_wrap_mode(l: P, mode: i32);
    fn gtk_label_set_max_width_chars(l: P, n: i32);
    fn gtk_widget_set_app_paintable(w: P, on: i32);
    fn gtk_widget_set_visual(w: P, visual: P);
    fn gtk_window_move(w: P, x: i32, y: i32);
    fn gtk_widget_get_window(w: P) -> P;
    fn gtk_widget_get_allocated_width(w: P) -> i32;
    fn gtk_widget_get_allocated_height(w: P) -> i32;
    fn gtk_widget_get_preferred_size(w: P, minimum: P, natural: P);
    fn gtk_widget_translate_coordinates(from: P, to: P, x: i32, y: i32, to_x: *mut i32, to_y: *mut i32) -> i32;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_screen_get_rgba_visual(screen: P) -> P;
    fn gdk_screen_is_composited(screen: P) -> i32;
    fn gdk_window_get_origin(w: P, x: *mut i32, y: *mut i32) -> i32;
}
thread_local! {
    pub static ADDRESS: Cell<P> = const { Cell::new(NIL) };
    static TYPED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
}
// The first paragraph is the question, and the rest explains it.
fn parts(text: &str) -> (&str, &str) {
    let (a, b) = text.split_once("\n\n").or_else(|| text.split_once('\n')).unwrap_or((text, ""));
    (a.trim(), b.trim())
}
unsafe extern "C" fn answer(button: P, data: P) {
    // A click that was meant for the page must not agree.
    let (dialog, code) = *(data as *const (P, i32));
    let _ = button;
    if code == -8 && SINCE.get().is_some_and(|s| s.elapsed().as_millis() < 350) {
        return;
    }
    gtk_dialog_response(dialog, code);
}
unsafe fn words(into: P, text: &str, name: &str, top: i32) {
    let l = gtk_label_new(c(text).as_ptr());
    gtk_widget_set_name(l, c(name).as_ptr());
    gtk_label_set_line_wrap(l, 1);
    // A long address breaks anywhere, so that no part of it is hidden.
    gtk_label_set_line_wrap_mode(l, 2);
    gtk_label_set_max_width_chars(l, 46);
    gtk_label_set_xalign(l, 0.0);
    gtk_widget_set_margin_top(l, top);
    gtk_box_pack_start(into, l, 0, 0, 0);
}
// Round corners need a window that can be see-through. Says whether this one can.
pub unsafe fn round(d: P) -> bool {
    let visual = gdk_screen_get_rgba_visual(gdk_screen_get_default());
    let round = !visual.is_null() && gdk_screen_is_composited(gdk_screen_get_default()) != 0;
    if round {
        gtk_widget_set_app_paintable(d, 1);
        gtk_widget_set_visual(d, visual);
    }
    round
}
// A question from a page is under the address, where the site is named.
unsafe fn under_address(d: P) {
    let (bar, main) = (ADDRESS.get(), WIN.get());
    let (mut x, mut y, mut left, mut top, mut size) = (0, 0, 0, 0, [0; 2]);
    if bar.is_null() || gtk_widget_get_window(main).is_null() {
        gtk_window_set_position(d, 4);
        return;
    }
    gtk_widget_get_preferred_size(d, NIL, (&mut size as *mut [i32; 2]).cast());
    gdk_window_get_origin(gtk_widget_get_window(main), &mut left, &mut top);
    gtk_widget_translate_coordinates(bar, main, gtk_widget_get_allocated_width(bar) / 2, gtk_widget_get_allocated_height(bar), &mut x, &mut y);
    gtk_window_move(d, (left + x - size[0] / 2).max(0), top + y + 8);
}
// The first button agrees. A message has only that one.
unsafe fn run(text: &str, buttons: &[&str], kind: Kind, field: P) -> bool {
    let (title, body) = parts(text);
    let d = gtk_dialog_new();
    gtk_widget_set_name(d, c"ask".as_ptr());
    // The name of the window is what a screen reader says.
    gtk_window_set_title(d, c(title).as_ptr());
    gtk_window_set_decorated(d, 0);
    gtk_window_set_resizable(d, 0);
    gtk_window_set_modal(d, 1);
    gtk_window_set_transient_for(d, WIN.get());
    // What the settings ask stays in the middle, over them.
    let page = !vault::page::open();
    gtk_window_set_position(d, if page { 0 } else { 4 });
    let round = round(d);
    let card = gtk_box_new(1, 0);
    gtk_widget_set_name(card, if round { c"askcard".as_ptr() } else { c"asksquare".as_ptr() });
    gtk_widget_set_size_request(card, 420, -1);
    words(card, title, "asktitle", 0);
    if !body.is_empty() {
        words(card, body, "askbody", 10);
    }
    if !field.is_null() {
        gtk_widget_set_margin_top(field, 14);
        gtk_box_pack_start(card, field, 0, 0, 0);
    }
    let row = gtk_box_new(0, 10);
    gtk_widget_set_halign(row, 2);
    gtk_widget_set_margin_top(row, 20);
    let mut data = vec![];
    let mut widgets = vec![];
    for i in 0..buttons.len() {
        // -8 is yes and -9 is no.
        data.push(Box::new((d, if i == 0 { -8 } else { -9 })));
    }
    for (i, label) in buttons.iter().enumerate() {
        let b = gtk_button_new_with_label(c(label).as_ptr());
        let name = match (i, kind) {
            (0, Kind::Danger) => c"askdanger",
            (0, _) => c"askyes",
            _ => c"askno",
        };
        gtk_widget_set_name(b, name.as_ptr());
        gtk_widget_set_size_request(b, 116, 38);
        on(b, "clicked", answer as P, &*data[i] as *const (P, i32) as usize);
        gtk_box_pack_start(row, b, 0, 0, 0);
        widgets.push(b);
    }
    gtk_box_pack_start(card, row, 0, 0, 0);
    // Enter in the text field agrees.
    if !field.is_null() {
        on(field, "activate", answer as P, &*data[0] as *const (P, i32) as usize);
    }
    gtk_box_pack_start(gtk_dialog_get_content_area(d), card, 0, 0, 0);
    gtk_widget_show_all(card);
    if page {
        under_address(d);
    }
    gtk_widget_show_all(d);
    gtk_widget_grab_focus(if field.is_null() { widgets[if kind == Kind::Plain { 0 } else { widgets.len() - 1 }] } else { field });
    let before = SINCE.replace((buttons.len() > 1).then(Instant::now));
    // Escape and closing the window come back as another number, which means no.
    let yes = gtk_dialog_run(d) == -8;
    SINCE.set(before);
    // Read by the caller after the window is gone.
    if !field.is_null() {
        TYPED.set(string(gtk_entry_get_text(field)));
    }
    gtk_widget_destroy(d);
    yes
}
pub unsafe fn tell(text: &str) {
    run(text, &["OK"], Kind::Plain, NIL);
}
pub unsafe fn ask(text: &str, yes: &str, no: &str, kind: Kind) -> bool {
    run(text, &[yes, no], kind, NIL)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_the_question_from_the_rest() {
        assert_eq!(parts("Open?\n\nWhy."), ("Open?", "Why."));
        assert_eq!(parts("Only this."), ("Only this.", ""));
    }
}
