// The pictures of the Windows version, drawn as SVG with the same shapes and colours.
use super::*;

#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_loader_new() -> P;
    fn gdk_pixbuf_loader_write(l: P, data: *const u8, n: usize, error: P) -> i32;
    fn gdk_pixbuf_loader_close(l: P, error: P) -> i32;
    fn gdk_pixbuf_loader_get_pixbuf(l: P) -> P;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_image_new_from_pixbuf(p: P) -> P;
}

pub unsafe fn image(w: u32, h: u32, body: &str) -> P {
    let body = &super::panels::themed(body);
    // Drawn at the final size, so the lines stay sharp.
    let (wide, high) = (sc(w as i32), sc(h as i32));
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{wide}" height="{high}" viewBox="0 0 {w} {h}">{body}</svg>"#);
    let loader = gdk_pixbuf_loader_new();
    gdk_pixbuf_loader_write(loader, svg.as_ptr(), svg.len(), NIL);
    gdk_pixbuf_loader_close(loader, NIL);
    let pixels = gdk_pixbuf_loader_get_pixbuf(loader);
    let image = gtk_image_new_from_pixbuf(pixels);
    g_object_unref(loader);
    image
}
// A photo in a circle, for the About page.
pub unsafe fn portrait(photo: &[u8]) -> P {
    let data = crate::addons::base64(photo);
    image(58, 58, &format!(r##"<defs><clipPath id="c"><circle cx="29" cy="29" r="26"/></clipPath></defs><circle cx="29" cy="29" r="29" fill="#fff" fill-opacity="0.4"/><image x="3" y="3" width="52" height="52" clip-path="url(#c)" xlink:href="data:image/jpeg;base64,{data}"/>"##))
}
// Toolbar icons: thin lines, like the Segoe icons on Windows.
pub unsafe fn icon(name: &str) -> P {
    let path = match name {
        "back" => "M16 9H2.5M8 3.500L2.500 9 8 14.500",
        "forward" => "M2 9h13.500M10 3.500L15.500 9 10 14.500",
        "reload" => "M6 3.200a6.500 6.500 0 1 0 6 0M6.500 7.200v-4h-4",
        "home" => "M2.500 8L9 2.500 15.500 8v8h-4.500v-5H7v5H2.500z",
        "star" | "starred" => "M9 2l2.100 4.500 4.900.6-3.600 3.400.9 4.900L9 13l-4.300 2.400.9-4.900L2 7.100l4.900-.6z",
        "key" => "M6 8.500a3.500 3.500 0 1 0 0 7 3.500 3.500 0 0 0 0-7zM8.500 9.500L15.500 2.500M13 5l2.500 2.500M11 7l2 2",
        "puzzle" => "M3 5h3.500V4a2 2 0 0 1 4 0v1H13v3h1a2 2 0 0 1 0 4h-1v4H9.500v-1.500a1.500 1.500 0 0 0-3 0V16H3v-3.500h1a1.750 1.750 0 0 0 0-3.500H3z",
        "camera" => "M3.500 5H5l1.200-2h5.600L13 5h1.500A1.500 1.500 0 0 1 16 6.500v7a1.500 1.500 0 0 1-1.500 1.500h-11A1.500 1.500 0 0 1 2 13.500v-7A1.500 1.500 0 0 1 3.500 5zM9 6.800a3 3 0 1 0 .1 0z",
        "video" => "M3 5h7.500A1.500 1.500 0 0 1 12 6.500v5a1.500 1.500 0 0 1-1.500 1.500H3a1.500 1.500 0 0 1-1.500-1.500v-5A1.500 1.500 0 0 1 3 5zM12 8l4.500-2.500v7L12 10",
        "download" => "M9 2v11M4.500 8.500L9 13l4.500-4.500M3.500 16h11",
        "unlock" => "M5 7.500h8a1.500 1.500 0 0 1 1.500 1.500v5.500A1.500 1.500 0 0 1 13 16H5a1.500 1.500 0 0 1-1.500-1.500V9A1.500 1.500 0 0 1 5 7.500zM6 7.500V5a3 3 0 0 1 5.800-1",
        "cookie" => "M9 2a7 7 0 1 0 7 7 3 3 0 0 1-3.500-3.500A3 3 0 0 1 9 2zM6.500 7.500h.1M7 12h.1M11.500 11.500h.1",
        "search" => "M8 3a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM11.700 11.700L15.500 15.500",
        "clock" => "M9 2.500a6.500 6.500 0 1 0 .1 0zM9 5.500V9l2.500 1.500",
        "globe" => "M9 2.500a6.500 6.500 0 1 0 .1 0zM2.500 9h13M9 2.500c-3.500 3.500-3.500 9.500 0 13M9 2.500c3.500 3.500 3.500 9.500 0 13",
        "gear" => "M9 6.500a2.500 2.500 0 1 0 .1 0zM9 2v2M9 14v2M2 9h2M14 9h2M4 4l1.500 1.500M12.500 12.500L14 14M4 14l1.500-1.500M12.500 5.500L14 4",
        "trash" => "M3 5h12M7 5V3h4v2M4.500 5l.8 11h7.400l.8-11M7.500 8v5M10.500 8v5",
        "lock" => "M5 7.500h8a1.500 1.500 0 0 1 1.500 1.500v5.500A1.500 1.500 0 0 1 13 16H5a1.500 1.500 0 0 1-1.500-1.500V9A1.500 1.500 0 0 1 5 7.500zM6 7.500V5a3 3 0 0 1 6 0v2.500M9 11v1.500",
        "menu" => "M2 4h14M2 9h14M2 14h14",
        "plus" => "M9 3v12M3 9h12",
        "close" => "M5 5l8 8M13 5l-8 8",
        "shield" => "M9 1.800c2 1.300 4 1.900 6 2v5c0 3.600-2.700 6-6 7.400-3.300-1.400-6-3.800-6-7.400v-5c2-.100 4-.700 6-2z",
        _ => "",
    };
    let colour = if name == "shield" { "#af86ff" } else { "#f8f7ff" };
    // A saved page has a full star.
    let fill = if name == "starred" { colour } else { "none" };
    image(18, 18, &format!(r#"<path d="{path}" fill="{fill}" stroke="{colour}" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>"#))
}
pub unsafe fn mark() -> P {
    image(18, 18, r##"<path fill="#c298ff" d="M0 3h4l5 13H5z"/><path fill="#9456ff" d="M10 3h4L9 16H5z"/><circle cx="13.5" cy="3" r="2" fill="none" stroke="#f8f7ff" stroke-width="1.2"/>"##)
}
pub unsafe fn google() -> P {
    image(20, 20, r##"<g fill="none" stroke-width="4"><path stroke="#ea4335" d="M3.1 6A8 8 0 0 1 15.4 4.1"/><path stroke="#fbbc05" d="M3.1 14A8 8 0 0 1 3.1 6"/><path stroke="#34a853" d="M16 15.700A8 8 0 0 1 3.1 14"/><path stroke="#4285f4" d="M10 10h8A8 8 0 0 1 16 15.700"/></g>"##)
}
pub unsafe fn arrow() -> P {
    image(18, 18, r##"<path d="M2 9h13M10 4l5 5-5 5" fill="none" stroke="#fff" stroke-width="1.5"/>"##)
}
// The home screen tiles, in the order of LINKS.
pub unsafe fn site(i: usize) -> P {
    let body = match i {
        0 => r##"<path fill="#f65448" d="M1 5h5l8 6 8-6h5v19h-5V12l-8 6-8-6v12H1z"/><rect x="1" y="9" width="5" height="15" fill="#4386fa"/><rect x="22" y="9" width="5" height="15" fill="#39b578"/><path fill="#ffbd18" d="M22 5h5v4l-5 3z"/>"##,
        1 => r##"<circle cx="14" cy="14" r="13" fill="#f8f7ff"/><path fill="#211e2a" d="M6 6l5 2h6l5-2v5l1 3-2 4-4 2 1 7h-8l1-7-4-2-2-4 1-3z"/>"##,
        2 => r##"<rect y="4" width="28" height="20" rx="6" fill="#ff1631"/><path fill="#fff" d="M11 9l9 5-9 5z"/>"##,
        3 => r##"<circle cx="14" cy="14" r="13" fill="#ff5313"/><ellipse cx="14" cy="15" rx="9" ry="6" fill="#fff"/><path d="M14 9V6h4" fill="none" stroke="#fff" stroke-width="1.5"/><circle cx="19" cy="6" r="2" fill="#fff"/><g fill="#e04b10"><circle cx="10.5" cy="14.5" r="1.7"/><circle cx="17.5" cy="14.5" r="1.7"/></g><path d="M11 18q3 2 6 0" fill="none" stroke="#e04b10"/>"##,
        _ => r##"<text x="14" y="23" text-anchor="middle" font-family="Times New Roman,DejaVu Serif,serif" font-size="27" fill="#f8f7ff">W</text>"##,
    };
    image(28, 28, body)
}
