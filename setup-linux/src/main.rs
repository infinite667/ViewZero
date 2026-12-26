// ViewZero's setup window for Linux, drawn to match the Windows one in setup/src/main.rs.
// The installed copy, named "uninstall", is the uninstaller. Everything belongs to the
// current user. Options: --silent, --no-desktop, --no-menu, --update, --uninstall,
// and --delete-data for the uninstaller.
use std::{
    cell::RefCell,
    ffi::{c_char, c_void, CStr, CString},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
};

type P = *mut c_void;
type S = *const c_char;
const NIL: P = std::ptr::null_mut();

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_init(argc: P, argv: P);
    fn gtk_main();
    fn gtk_main_quit();
    fn gtk_window_new(kind: i32) -> P;
    fn gtk_window_set_title(w: P, s: S);
    fn gtk_window_set_decorated(w: P, on: i32);
    fn gtk_window_set_resizable(w: P, on: i32);
    fn gtk_window_set_position(w: P, at: i32);
    fn gtk_window_set_icon_name(w: P, name: S);
    fn gtk_window_begin_move_drag(w: P, button: i32, x: i32, y: i32, time: u32);
    fn gtk_widget_set_size_request(w: P, x: i32, y: i32);
    fn gtk_widget_set_app_paintable(w: P, on: i32);
    fn gtk_widget_set_visual(w: P, visual: P);
    fn gtk_widget_add_events(w: P, mask: i32);
    fn gtk_widget_show_all(w: P);
    fn gtk_widget_queue_draw(w: P);
    fn gtk_widget_get_window(w: P) -> P;
    fn gtk_widget_get_scale_factor(w: P) -> i32;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_screen_get_default() -> P;
    fn gdk_screen_get_resolution(s: P) -> f64;
    fn gdk_screen_get_rgba_visual(s: P) -> P;
    fn gdk_event_get_coords(e: P, x: *mut f64, y: *mut f64) -> i32;
    fn gdk_event_get_root_coords(e: P, x: *mut f64, y: *mut f64) -> i32;
    fn gdk_event_get_button(e: P, button: *mut u32) -> i32;
    fn gdk_event_get_time(e: P) -> u32;
    fn gdk_event_get_keyval(e: P, key: *mut u32) -> i32;
    fn gdk_event_get_state(e: P, state: *mut u32) -> i32;
    fn gdk_window_get_display(w: P) -> P;
    fn gdk_window_set_cursor(w: P, cursor: P);
    fn gdk_cursor_new_from_name(display: P, name: S) -> P;
    fn gdk_cairo_set_source_pixbuf(cr: P, pixbuf: P, x: f64, y: f64);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_loader_new() -> P;
    fn gdk_pixbuf_loader_write(l: P, data: *const u8, n: usize, e: P) -> i32;
    fn gdk_pixbuf_loader_close(l: P, e: P) -> i32;
    fn gdk_pixbuf_loader_get_pixbuf(l: P) -> P;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_save(c: P);
    fn cairo_restore(c: P);
    fn cairo_scale(c: P, x: f64, y: f64);
    fn cairo_translate(c: P, x: f64, y: f64);
    fn cairo_new_sub_path(c: P);
    fn cairo_close_path(c: P);
    fn cairo_arc(c: P, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_move_to(c: P, x: f64, y: f64);
    fn cairo_line_to(c: P, x: f64, y: f64);
    fn cairo_set_source_rgba(c: P, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_source(c: P, pattern: P);
    fn cairo_pattern_create_linear(x0: f64, y0: f64, x1: f64, y1: f64) -> P;
    fn cairo_pattern_add_color_stop_rgba(p: P, at: f64, r: f64, g: f64, b: f64, a: f64);
    fn cairo_pattern_destroy(p: P);
    fn cairo_fill(c: P);
    fn cairo_stroke(c: P);
    fn cairo_paint(c: P);
    fn cairo_clip(c: P);
    fn cairo_set_line_width(c: P, w: f64);
}
#[link(name = "pango-1.0")]
extern "C" {
    fn pango_font_description_from_string(s: S) -> P;
    fn pango_font_description_set_absolute_size(f: P, size: f64);
    fn pango_font_description_free(f: P);
    fn pango_layout_set_font_description(l: P, f: P);
    fn pango_layout_set_text(l: P, s: S, n: i32);
    fn pango_layout_set_width(l: P, w: i32);
    fn pango_layout_set_alignment(l: P, a: i32);
    fn pango_layout_get_pixel_size(l: P, w: *mut i32, h: *mut i32);
}
#[link(name = "pangocairo-1.0")]
extern "C" {
    fn pango_cairo_create_layout(c: P) -> P;
    fn pango_cairo_show_layout(c: P, l: P);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_signal_connect_data(p: P, name: S, f: P, data: P, destroy: P, flags: i32) -> usize;
    fn g_object_unref(p: P);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add(ms: u32, f: unsafe extern "C" fn(P) -> i32, data: P) -> u32;
    fn g_get_home_dir() -> S;
    fn g_get_user_data_dir() -> S;
    fn g_get_user_cache_dir() -> S;
    fn g_get_user_special_dir(kind: i32) -> S;
    fn g_set_prgname(s: S);
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
static APP: &[u8] = include_bytes!(env!("VZ_APP"));
static TORRENT: &[u8] = include_bytes!(env!("VZ_TORRENT"));
static TORRENT_LICENSES: &[u8] = include_bytes!("../../torrent/LICENSES.txt");
static PHOTO: &[u8] = include_bytes!("../../assets/dusk.jpg");
static ICON: &[u8] = include_bytes!("../../assets/viewzero.svg");
static NOTICE: &[u8] = include_bytes!("../../NOTICE.txt");
const W: f64 = 860.;
const H: f64 = 566.;
const WHITE: u32 = 0xfff8f7ff;
const SOFT: u32 = 0xffd3cde6;
const VIOLET: u32 = 0xff8052ef;
const PINK: u32 = 0xffe783fd;

// ---- Files on this PC
fn dir(p: S) -> Option<PathBuf> {
    if p.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    Some(PathBuf::from(s))
}
struct Places {
    app: PathBuf,
    menu: PathBuf,
    desktop: Option<PathBuf>,
    icon: PathBuf,
    data: [PathBuf; 2],
}
fn places() -> Places {
    let home = dir(unsafe { g_get_home_dir() }).expect("no home folder");
    let share = dir(unsafe { g_get_user_data_dir() }).expect("no data folder");
    let cache = dir(unsafe { g_get_user_cache_dir() }).expect("no cache folder");
    Places {
        // Kept apart from the browsing data, so removing one never takes the other.
        app: home.join(".local/opt/viewzero"),
        menu: share.join("applications/viewzero.desktop"),
        // Without a desktop folder of its own, the system names the home folder.
        desktop: dir(unsafe { g_get_user_special_dir(0) })
            .filter(|d| *d != home)
            .map(|d| d.join("viewzero.desktop")),
        icon: share.join("icons/hicolor/scalable/apps/viewzero.svg"),
        data: [share.join("viewzero"), cache.join("viewzero")],
    }
}
// Write beside the target and swap, so a failed update leaves the old version working.
fn put(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let temp = path.with_extension("new");
    let step = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&temp, data)?;
        fs::set_permissions(&temp, fs::Permissions::from_mode(mode))?;
        fs::rename(&temp, path)
    };
    step().map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("Could not write {}: {e}", path.display())
    })
}
fn entry(app: &Path) -> String {
    let run = app.join("viewzero");
    let remove = app.join("uninstall");
    format!(
        "[Desktop Entry]\nType=Application\nName=ViewZero\nComment=ViewZero web browser\n\
         Exec=\"{0}\" %u\nIcon=viewzero\nCategories=Network;WebBrowser;\n\
         MimeType=text/html;application/xhtml+xml;application/pdf;application/xml;text/xml;image/svg+xml;image/webp;image/png;image/jpeg;image/gif;x-scheme-handler/http;x-scheme-handler/https;\nTerminal=false\n\
         Actions=Private;Remove;\n\n\
         [Desktop Action Private]\nName=New private window\nExec=\"{0}\" --private\n\n\
         [Desktop Action Remove]\nName=Remove ViewZero\nExec=\"{1}\"\n",
        run.display(),
        remove.display()
    )
}
fn install(desktop: bool, menu: bool, update: bool) -> Result<(), String> {
    let p = places();
    let me = std::env::current_exe()
        .and_then(fs::read)
        .map_err(|e| format!("Could not read the setup file: {e}"))?;
    put(&p.app.join("viewzero"), APP, 0o755)?;
    put(&p.app.join("viewzero-torrent"), TORRENT, 0o755)?;
    put(&p.app.join("TORRENT-LICENSES.txt"), TORRENT_LICENSES, 0o644)?;
    put(&p.app.join("uninstall"), &me, 0o755)?;
    put(&p.app.join("NOTICE.txt"), NOTICE, 0o644)?;
    put(&p.icon, ICON, 0o644)?;
    let text = entry(&p.app);
    // An update keeps the shortcuts as the person left them.
    if menu || (update && p.menu.exists()) {
        put(&p.menu, text.as_bytes(), 0o644)?;
    } else if !update {
        let _ = fs::remove_file(&p.menu);
    }
    if let Some(link) = p.desktop {
        if desktop || (update && link.exists()) {
            put(&link, text.as_bytes(), 0o755)?;
            // GNOME asks before it runs a launcher that is not marked as trusted.
            let _ = Command::new("gio")
                .args(["set".as_ref(), link.as_os_str()])
                .args(["metadata::trusted", "true"])
                .output();
        } else if !update {
            let _ = fs::remove_file(link);
        }
    }
    Ok(())
}
fn running(exe: &Path) -> bool {
    fs::read_dir("/proc").is_ok_and(|all| {
        all.flatten()
            .any(|e| fs::read_link(e.path().join("exe")).is_ok_and(|x| x == exe))
    })
}
fn remove(data: bool) -> Result<(), String> {
    let p = places();
    if running(&p.app.join("viewzero")) {
        return Err("ViewZero is open. Close every ViewZero window, then try again.".into());
    }
    let gone = |path: &Path| match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Could not remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    };
    for file in ["viewzero", "viewzero-torrent", "uninstall", "NOTICE.txt", "TORRENT-LICENSES.txt"] {
        gone(&p.app.join(file))?;
    }
    let _ = fs::remove_dir(&p.app);
    gone(&p.menu)?;
    gone(&p.icon)?;
    if let Some(link) = &p.desktop {
        gone(link)?;
    }
    if data {
        for folder in p.data.iter().filter(|f| f.exists()) {
            fs::remove_dir_all(folder).map_err(|e| {
                format!("ViewZero was removed, but some browsing data was not: {e}")
            })?;
        }
    }
    Ok(())
}

// ---- Size
// Windows draws its setup window larger by the display scaling, such as 1.5 at 150%.
// Under WSL, Linux is not told that number, so it is read from Windows itself.
fn windows_dpi() -> Option<f64> {
    let out = Command::new("/mnt/c/Windows/System32/reg.exe")
        .args(["query", r"HKCU\Control Panel\Desktop\WindowMetrics", "/v", "AppliedDPI"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let hex = text.split_whitespace().last()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f64::from)
}
// VZ_SCALE overrides the answer, for example VZ_SCALE=1.25.
unsafe fn scale(win: P) -> f64 {
    let chosen = std::env::var("VZ_SCALE").ok().and_then(|v| v.parse::<f64>().ok());
    let k = chosen.unwrap_or_else(|| {
        let dpi = windows_dpi().unwrap_or_else(|| gdk_screen_get_resolution(gdk_screen_get_default()));
        // GTK may already enlarge by a whole number. Only the rest is left to do.
        dpi / 96. / f64::from(gtk_widget_get_scale_factor(win).max(1))
    });
    // An unknown resolution is reported as -1.
    if k > 0. { k.clamp(0.5, 4.) } else { 1. }
}

// ---- The window
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Ready,
    Working,
    Finished,
    Failed,
}
#[derive(Clone, Copy, PartialEq)]
enum Item {
    First,
    Second,
    Go,
    Close,
}
type Box4 = (f64, f64, f64, f64);
const CLOSE: Box4 = (808., 18., 34., 34.);
const GO: Box4 = (315., 462., 230., 50.);
const FIRST: Box4 = (252., 392., 164., 42.);
const SECOND: Box4 = (428., 392., 180., 42.);
const ONLY: Box4 = (281., 392., 298., 42.);

struct Ui {
    win: P,
    scale: f64,
    photo: P,
    remover: bool,
    update: bool,
    stage: Stage,
    first: bool,
    second: bool,
    hover: Option<Item>,
    focus: usize,
    keys: bool,
    tick: u32,
    message: String,
    result: Option<mpsc::Receiver<Result<(), String>>>,
}
thread_local! { static UI: RefCell<Option<Ui>> = const { RefCell::new(None) }; }
fn with<T>(f: impl FnOnce(&mut Ui) -> T) -> T {
    UI.with_borrow_mut(|ui| f(ui.as_mut().expect("window not ready")))
}
impl Ui {
    fn items(&self) -> Vec<(Item, Box4)> {
        let end = [(Item::Go, GO), (Item::Close, CLOSE)];
        let mut list = match self.stage {
            Stage::Working => return vec![],
            Stage::Ready if self.remover => vec![(Item::First, ONLY)],
            Stage::Ready => vec![(Item::First, FIRST), (Item::Second, SECOND)],
            _ => vec![],
        };
        list.extend(end);
        list
    }
    fn hit(&self, x: f64, y: f64) -> Option<Item> {
        self.items()
            .into_iter()
            .find(|(_, b)| x >= b.0 && x < b.0 + b.2 && y >= b.1 && y < b.1 + b.3)
            .map(|i| i.0)
    }
}
fn rgba(c: u32) -> (f64, f64, f64, f64) {
    let part = |n: u32| ((c >> n) & 255) as f64 / 255.;
    (part(16), part(8), part(0), part(24))
}
struct Draw(P);
impl Draw {
    unsafe fn color(&self, c: u32) {
        let (r, g, b, a) = rgba(c);
        cairo_set_source_rgba(self.0, r, g, b, a);
    }
    unsafe fn path(&self, b: Box4, radius: f64) {
        let (x, y, w, h) = b;
        let r = radius.min(w / 2.).min(h / 2.);
        let q = std::f64::consts::FRAC_PI_2;
        cairo_new_sub_path(self.0);
        cairo_arc(self.0, x + w - r, y + r, r, -q, 0.);
        cairo_arc(self.0, x + w - r, y + h - r, r, 0., q);
        cairo_arc(self.0, x + r, y + h - r, r, q, 2. * q);
        cairo_arc(self.0, x + r, y + r, r, 2. * q, 3. * q);
        cairo_close_path(self.0);
    }
    unsafe fn round(&self, b: Box4, radius: f64, colors: (u32, u32)) {
        self.path(b, radius);
        if colors.0 == colors.1 {
            self.color(colors.0);
            cairo_fill(self.0);
            return;
        }
        let line = cairo_pattern_create_linear(b.0, b.1, b.0 + b.2, b.1);
        for (at, c) in [(0., colors.0), (1., colors.1)] {
            let (r, g, bl, a) = rgba(c);
            cairo_pattern_add_color_stop_rgba(line, at, r, g, bl, a);
        }
        cairo_set_source(self.0, line);
        cairo_fill(self.0);
        cairo_pattern_destroy(line);
    }
    unsafe fn circle(&self, x: f64, y: f64, r: f64, color: u32) {
        self.round((x - r, y - r, 2. * r, 2. * r), r, (color, color));
    }
    unsafe fn trace(&self, points: &[(f64, f64)]) {
        cairo_new_sub_path(self.0);
        cairo_move_to(self.0, points[0].0, points[0].1);
        for p in &points[1..] {
            cairo_line_to(self.0, p.0, p.1);
        }
    }
    unsafe fn lines(&self, points: &[(f64, f64)], width: f64, color: u32) {
        self.trace(points);
        self.color(color);
        cairo_set_line_width(self.0, width);
        cairo_stroke(self.0);
    }
    unsafe fn text(&self, b: Box4, s: &str, size: f64, bold: bool, color: u32, center: bool) {
        let layout = pango_cairo_create_layout(self.0);
        let face = if bold {
            c"Segoe UI, Open Sans, Noto Sans, Sans Semi-Bold"
        } else {
            c"Segoe UI, Open Sans, Noto Sans, Sans"
        };
        let font = pango_font_description_from_string(face.as_ptr());
        pango_font_description_set_absolute_size(font, size * 1024.);
        pango_layout_set_font_description(layout, font);
        let s = CString::new(s).unwrap_or_default();
        pango_layout_set_text(layout, s.as_ptr(), -1);
        pango_layout_set_width(layout, (b.2 * 1024.) as i32);
        pango_layout_set_alignment(layout, center as i32);
        let (mut w, mut h) = (0, 0);
        pango_layout_get_pixel_size(layout, &mut w, &mut h);
        self.color(color);
        cairo_move_to(self.0, b.0, b.1 + (b.3 - h as f64) / 2.);
        pango_cairo_show_layout(self.0, layout);
        pango_font_description_free(font);
        g_object_unref(layout);
    }
    // The ViewZero mark, drawn from the same shapes as the app icon.
    unsafe fn mark(&self, x: f64, y: f64, n: f64) {
        let k = n / 80.;
        for (points, color) in [
            ([(0., 14.), (18., 14.), (40., 72.), (22., 72.)], 0xffc298ff),
            ([(44., 14.), (62., 14.), (40., 72.), (22., 72.)], 0xff9456ff),
        ] {
            self.trace(&points.map(|(a, b)| (x + a * k, y + b * k)));
            cairo_close_path(self.0);
            self.color(color);
            cairo_fill(self.0);
        }
        cairo_new_sub_path(self.0);
        cairo_arc(self.0, x + 68. * k, y + 10. * k, 8. * k, 0., std::f64::consts::TAU);
        self.color(WHITE);
        cairo_set_line_width(self.0, n * 0.063);
        cairo_stroke(self.0);
    }
}
unsafe fn content(d: &Draw, ui: &Ui) {
    d.path((0., 0., W, H), 10.);
    cairo_clip(d.0);
    d.round((0., 0., W, H), 0., (0xff100e20, 0xff100e20));
    if !ui.photo.is_null() {
        cairo_save(d.0);
        let (cw, ch) = (W.max(H * 1672. / 941.), H.max(W * 941. / 1672.));
        cairo_translate(d.0, (W - cw) / 2., (H - ch) / 2.);
        cairo_scale(d.0, cw / 1672., ch / 941.);
        gdk_cairo_set_source_pixbuf(d.0, ui.photo, 0., 0.);
        cairo_paint(d.0);
        cairo_restore(d.0);
    }
    d.round((0., 0., W, H), 0., (0x8c0c0918, 0x8c0c0918));
    for (r, c) in [(122., 0x18a070ff), (102., 0x1ca070ff), (82., 0x24a070ff), (62., 0x30a070ff)] {
        d.circle(430., 146., r, c);
    }
    d.mark(388., 98., 98.);

    let (title, line) = match (ui.stage, ui.remover) {
        (Stage::Ready, true) => ("Remove ViewZero", "Your bookmarks and history stay unless you choose to delete them."),
        (Stage::Ready, false) if ui.update => ("Update ViewZero", "Your bookmarks, history and settings stay as they are."),
        (Stage::Ready, false) => ("Install ViewZero", "A lightweight browser for Linux"),
        (Stage::Working, true) => ("Removing ViewZero", "Removing ViewZero…"),
        (Stage::Working, false) => ("Installing ViewZero", "Copying files…"),
        (Stage::Finished, true) => ("ViewZero was removed", "Thanks for trying it."),
        (Stage::Finished, false) if !ui.update && !ui.first && !ui.second => ("ViewZero is ready", "Open it now to start browsing."),
        (Stage::Finished, false) => ("ViewZero is ready", "You can find it in the Start menu or on your desktop."),
        (Stage::Failed, _) => ("Something went wrong", ui.message.as_str()),
    };
    d.text((60., 278., 740., 52.), title, 36., true, WHITE, true);
    d.text((110., 330., 640., 44.), line, 15.5, false, SOFT, true);

    let list = ui.items();
    let area = |i: Item| list.iter().find(|x| x.0 == i).map(|x| x.1);
    let focused = |i: Item| ui.keys && list.get(ui.focus).is_some_and(|x| x.0 == i);
    let labels = if ui.remover {
        ["Also delete my browsing data", ""]
    } else {
        ["Desktop shortcut", "Start menu shortcut"]
    };
    for (item, on, label) in [(Item::First, ui.first, labels[0]), (Item::Second, ui.second, labels[1])] {
        let Some(b) = area(item) else { continue };
        if focused(item) {
            d.round((b.0 - 2., b.1 - 2., b.2 + 4., b.3 + 4.), 23., (WHITE, WHITE));
        }
        let fill = if focused(item) {
            0xff1d1730
        } else if ui.hover == Some(item) {
            0xf03d3060
        } else {
            0xd9251c3d
        };
        d.round(b, 21., (fill, fill));
        let tick = (b.0 + 12., b.1 + 11., 20., 20.);
        if on {
            d.round(tick, 6., (VIOLET, PINK));
            let (x, y) = (tick.0, tick.1);
            d.lines(&[(x + 5., y + 10.5), (x + 8.7, y + 14.), (x + 15., y + 6.5)], 1.8, WHITE);
        } else {
            d.round(tick, 6., (0xff8d82a8, 0xff8d82a8));
            d.round((tick.0 + 1.3, tick.1 + 1.3, 17.4, 17.4), 5., (0xff1b1529, 0xff1b1529));
        }
        d.text((b.0 + 38., b.1, b.2 - 38., b.3 - 1.), label, 14.5, false, WHITE, false);
    }
    if let Some(b) = area(Item::Go) {
        let glow = if focused(Item::Go) {
            WHITE
        } else if ui.hover == Some(Item::Go) {
            0x66c9a4ff
        } else {
            0x38b68cff
        };
        let edge = if focused(Item::Go) { 2.5 } else { 5. };
        d.round((b.0 - edge, b.1 - edge, b.2 + edge * 2., b.3 + edge * 2.), 31., (glow, glow));
        d.round(b, 25., (0xff7443ee, 0xffc964ee));
        let label = match ui.stage {
            Stage::Failed => "Try again",
            Stage::Finished if ui.remover => "Close",
            Stage::Finished => "Open ViewZero",
            _ if ui.remover => "Remove",
            _ if ui.update => "Update now",
            _ => "Install now",
        };
        d.text((b.0, b.1, b.2, b.3 - 1.), label, 16.5, true, WHITE, true);
    }
    if ui.stage == Stage::Working {
        d.round((280., 420., 300., 6.), 3., (0x70ffffff, 0x70ffffff));
        let x = 280. + (ui.tick % 100) as f64 * 2.2;
        d.round((x, 420., 80., 6.), 3., (0xff9a6bff, PINK));
    }
    if let Some(b) = area(Item::Close) {
        let fill = if ui.hover == Some(Item::Close) || focused(Item::Close) {
            0xffcc294e
        } else {
            0x9914101f
        };
        d.round(b, 17., (fill, fill));
        let (x, y) = (b.0 + 12., b.1 + 12.);
        d.lines(&[(x, y), (x + 10., y + 10.)], 1.5, WHITE);
        d.lines(&[(x + 10., y), (x, y + 10.)], 1.5, WHITE);
    }
    d.text((60., 526., 740., 26.), &format!("ViewZero {VERSION}"), 13., false, 0xffb9b1cf, true);
}

// ---- Events
unsafe extern "C" fn paint(_: P, cr: P, _: P) -> i32 {
    with(|ui| {
        cairo_scale(cr, ui.scale, ui.scale);
        content(&Draw(cr), ui)
    });
    1
}
fn start() {
    with(|ui| {
        ui.stage = Stage::Working;
        ui.hover = None;
        ui.tick = 0;
        let (send, receive) = mpsc::channel();
        ui.result = Some(receive);
        let (remover, first, second, update) = (ui.remover, ui.first, ui.second, ui.update);
        // Paths are asked from GLib, which is safe from any thread.
        std::thread::spawn(move || {
            let _ = send.send(if remover {
                remove(first)
            } else {
                install(first, second, update)
            });
        });
        unsafe { g_timeout_add(30, step, NIL) };
    });
}
unsafe extern "C" fn step(_: P) -> i32 {
    with(|ui| {
        ui.tick += 1;
        gtk_widget_queue_draw(ui.win);
        // Files copy in an instant. Show the progress bar long enough to be seen.
        if ui.tick < 30 {
            return 1;
        }
        let Some(Ok(result)) = ui.result.as_ref().map(|r| r.try_recv()) else {
            return 1;
        };
        ui.result = None;
        ui.focus = 0;
        ui.stage = match result {
            Ok(()) => Stage::Finished,
            Err(e) => {
                ui.message = e;
                Stage::Failed
            }
        };
        0
    })
}
fn press(item: Item) {
    let (stage, remover, win) = with(|ui| {
        match item {
            Item::First => ui.first = !ui.first,
            Item::Second => ui.second = !ui.second,
            _ => {}
        }
        (ui.stage, ui.remover, ui.win)
    });
    match item {
        Item::Close => unsafe { gtk_main_quit() },
        Item::Go if stage == Stage::Finished => {
            if !remover {
                let _ = Command::new(places().app.join("viewzero")).spawn();
            }
            unsafe { gtk_main_quit() }
        }
        Item::Go => start(),
        _ => {}
    }
    unsafe { gtk_widget_queue_draw(win) }
}
unsafe fn at(e: P) -> (f64, f64) {
    let (mut x, mut y) = (0., 0.);
    gdk_event_get_coords(e, &mut x, &mut y);
    let k = with(|ui| ui.scale);
    (x / k, y / k)
}
unsafe extern "C" fn motion(win: P, e: P, _: P) -> i32 {
    let (x, y) = at(e);
    let now = with(|ui| {
        ui.hover = ui.hit(x, y);
        ui.hover
    });
    let window = gtk_widget_get_window(win);
    let name = if now.is_some() { c"pointer" } else { c"default" };
    let cursor = gdk_cursor_new_from_name(gdk_window_get_display(window), name.as_ptr());
    gdk_window_set_cursor(window, cursor);
    if !cursor.is_null() {
        g_object_unref(cursor);
    }
    gtk_widget_queue_draw(win);
    0
}
unsafe extern "C" fn leave(win: P, _: P, _: P) -> i32 {
    with(|ui| ui.hover = None);
    gtk_widget_queue_draw(win);
    0
}
unsafe extern "C" fn down(win: P, e: P, _: P) -> i32 {
    let ((x, y), mut button) = (at(e), 0);
    gdk_event_get_button(e, &mut button);
    // The window has no title bar, so any empty area moves it.
    if button == 1 && with(|ui| ui.hit(x, y)).is_none() {
        let (mut rx, mut ry) = (0., 0.);
        gdk_event_get_root_coords(e, &mut rx, &mut ry);
        gtk_window_begin_move_drag(win, 1, rx as i32, ry as i32, gdk_event_get_time(e));
    }
    1
}
unsafe extern "C" fn up(_: P, e: P, _: P) -> i32 {
    let ((x, y), mut button) = (at(e), 0);
    gdk_event_get_button(e, &mut button);
    if let Some(item) = with(|ui| ui.hit(x, y)).filter(|_| button == 1) {
        with(|ui| ui.keys = false);
        press(item);
    }
    1
}
unsafe extern "C" fn key(win: P, e: P, _: P) -> i32 {
    let (mut key, mut state) = (0, 0);
    gdk_event_get_keyval(e, &mut key);
    gdk_event_get_state(e, &mut state);
    let chosen = with(|ui| {
        let list = ui.items();
        let n = list.len();
        if n == 0 {
            return None;
        }
        let back = state & 1 != 0 || key == 0xfe20;
        match key {
            // Tab and Shift+Tab
            0xff09 | 0xfe20 => {
                ui.focus = match (ui.keys, back) {
                    (false, _) => 0,
                    (true, false) => (ui.focus + 1) % n,
                    (true, true) => (ui.focus + n - 1) % n,
                };
                ui.keys = true;
                None
            }
            0xff1b => Some(Item::Close),
            // Space and Return
            0x20 | 0xff0d if ui.keys => list.get(ui.focus).map(|x| x.0),
            // Removing data-bearing software should take a deliberate click.
            0xff0d if !ui.remover => Some(Item::Go),
            _ => None,
        }
    });
    if let Some(item) = chosen {
        press(item);
    }
    gtk_widget_queue_draw(win);
    1
}
unsafe extern "C" fn close(_: P, _: P, _: P) -> i32 {
    // Stopping halfway would leave a partial install.
    if with(|ui| ui.stage != Stage::Working) {
        gtk_main_quit();
    }
    1
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |s: &str| args.iter().skip(1).any(|a| a == s);
    let remover = has("--uninstall")
        || std::env::current_exe().is_ok_and(|p| p.file_name().is_some_and(|n| n == "uninstall"));
    unsafe { g_set_prgname(c"viewzero-setup".as_ptr()) };
    let update = !remover && places().app.join("viewzero").exists();
    let (first, second) = if remover {
        (has("--delete-data"), false)
    } else {
        (!update && !has("--no-desktop"), !update && !has("--no-menu"))
    };
    if has("--silent") {
        let result = if remover {
            remove(first)
        } else {
            install(first, second, update)
        };
        if let Err(e) = &result {
            eprintln!("{e}");
        }
        std::process::exit(result.is_err() as i32);
    }
    unsafe {
        gtk_init(NIL, NIL);
        let loader = gdk_pixbuf_loader_new();
        gdk_pixbuf_loader_write(loader, PHOTO.as_ptr(), PHOTO.len(), NIL);
        gdk_pixbuf_loader_close(loader, NIL);
        let win = gtk_window_new(0);
        let title = if remover { c"Remove ViewZero" } else { c"ViewZero Setup" };
        gtk_window_set_title(win, title.as_ptr());
        gtk_window_set_icon_name(win, c"viewzero".as_ptr());
        gtk_window_set_decorated(win, 0);
        gtk_window_set_resizable(win, 0);
        gtk_window_set_position(win, 1);
        let k = scale(win);
        gtk_widget_set_size_request(win, (W * k) as i32, (H * k) as i32);
        gtk_widget_set_app_paintable(win, 1);
        // Lets the corners be rounded, where the desktop supports it.
        let visual = gdk_screen_get_rgba_visual(gdk_screen_get_default());
        if !visual.is_null() {
            gtk_widget_set_visual(win, visual);
        }
        // Pointer movement, leaving, and the mouse buttons.
        gtk_widget_add_events(win, (1 << 2) | (1 << 8) | (1 << 9) | (1 << 13));
        UI.set(Some(Ui {
            win,
            scale: k,
            photo: gdk_pixbuf_loader_get_pixbuf(loader),
            remover,
            update,
            stage: Stage::Ready,
            first,
            second,
            hover: None,
            focus: 0,
            keys: false,
            tick: 0,
            message: String::new(),
            result: None,
        }));
        for (name, f) in [
            (c"draw", paint as *const () as P),
            (c"motion-notify-event", motion as *const () as P),
            (c"leave-notify-event", leave as *const () as P),
            (c"button-press-event", down as *const () as P),
            (c"button-release-event", up as *const () as P),
            (c"key-press-event", key as *const () as P),
            (c"delete-event", close as *const () as P),
        ] {
            g_signal_connect_data(win, name.as_ptr(), f, NIL, NIL, 0);
        }
        gtk_widget_show_all(win);
        if !remover && has("--update") {
            start();
        }
        gtk_main();
    }
}
