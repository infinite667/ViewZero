#![windows_subsystem = "windows"]
// ViewZero's setup window. The same source, built with the "remover" feature, is the
// uninstaller. Options: --silent, --no-desktop, --no-menu, --skip-webview2, and
// --delete-data for the uninstaller. ViewZero itself starts it with --update.
mod work;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows::{core::Interface, Win32::System::Com::IStream};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*, GdiPlus as gp},
    System::{
        Com::*,
        LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
    UI::{
        Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::SHCreateMemStream,
        WindowsAndMessaging::*,
    },
};
use work::wide;

const REMOVER: bool = cfg!(feature = "remover");
const W: i32 = 860;
const H: i32 = 566;
const WHITE: u32 = 0xfff8f7ff;
const SOFT: u32 = 0xffd3cde6;
const VIOLET: u32 = 0xff8052ef;
const PINK: u32 = 0xffe783fd;
const DONE: u32 = WM_APP + 1;
const STATUS: u32 = WM_APP + 2;
static PHOTO: &[u8] = include_bytes!("../../assets/dusk-small.jpg");
static MESSAGE: Mutex<String> = Mutex::new(String::new());

#[derive(Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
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
#[derive(Default)]
struct Ui {
    stage: Stage,
    first: bool,
    second: bool,
    update: bool,
    engine: bool,
    hover: Option<Item>,
    focus: usize,
    keys: bool,
    tick: i32,
    scale: f32,
    back: HBITMAP,
}
thread_local! { static UI: RefCell<Ui> = RefCell::default(); }

type Box4 = (f32, f32, f32, f32);
const CLOSE: Box4 = (808., 18., 34., 34.);
const GO: Box4 = (315., 462., 230., 50.);
const FIRST: Box4 = (252., 392., 164., 42.);
const SECOND: Box4 = (428., 392., 180., 42.);
const ONLY: Box4 = (281., 392., 298., 42.);

impl Ui {
    fn items(&self) -> Vec<(Item, Box4)> {
        match self.stage {
            Stage::Working => vec![],
            Stage::Ready if REMOVER => vec![
                (Item::First, ONLY),
                (Item::Go, GO),
                (Item::Close, CLOSE),
            ],
            Stage::Ready => vec![
                (Item::First, FIRST),
                (Item::Second, SECOND),
                (Item::Go, GO),
                (Item::Close, CLOSE),
            ],
            _ => vec![(Item::Go, GO), (Item::Close, CLOSE)],
        }
    }
}
struct Draw {
    g: *mut gp::GpGraphics,
    k: f32,
}
impl Drop for Draw {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDeleteGraphics(self.g);
        }
    }
}
impl Draw {
    unsafe fn new(dc: HDC, k: f32) -> Self {
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
        gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
        Self { g, k }
    }
    unsafe fn round(&self, b: Box4, radius: f32, colors: (u32, u32)) {
        let k = self.k;
        let (x, y, w, h) = (b.0 * k, b.1 * k, b.2 * k, b.3 * k);
        let d = (radius * 2. * k).min(w).min(h);
        let mut path = null_mut();
        gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
        for (a, c, start) in [
            (x, y, 180.),
            (x + w - d, y, 270.),
            (x + w - d, y + h - d, 0.),
            (x, y + h - d, 90.),
        ] {
            gp::GdipAddPathArc(path, a, c, d, d, start, 90.);
        }
        gp::GdipClosePathFigure(path);
        let mut brush: *mut gp::GpBrush = null_mut();
        if colors.0 == colors.1 {
            let mut solid = null_mut();
            gp::GdipCreateSolidFill(colors.0, &mut solid);
            brush = solid.cast();
        } else {
            let mut line = null_mut();
            gp::GdipCreateLineBrush(
                &gp::PointF { X: x - 1., Y: y },
                &gp::PointF { X: x + w + 1., Y: y },
                colors.0,
                colors.1,
                gp::WrapModeTileFlipXY,
                &mut line,
            );
            if !line.is_null() {
                brush = line.cast();
            }
        }
        gp::GdipFillPath(self.g, brush, path);
        gp::GdipDeleteBrush(brush);
        gp::GdipDeletePath(path);
    }
    unsafe fn circle(&self, x: f32, y: f32, r: f32, color: u32) {
        let mut b = null_mut();
        gp::GdipCreateSolidFill(color, &mut b);
        let k = self.k;
        gp::GdipFillEllipse(
            self.g,
            b.cast(),
            (x - r) * k,
            (y - r) * k,
            2. * r * k,
            2. * r * k,
        );
        gp::GdipDeleteBrush(b.cast());
    }
    unsafe fn shape(&self, points: &[(f32, f32)], color: u32) {
        let mut b = null_mut();
        gp::GdipCreateSolidFill(color, &mut b);
        let p: Vec<_> = points
            .iter()
            .map(|p| gp::PointF {
                X: p.0 * self.k,
                Y: p.1 * self.k,
            })
            .collect();
        gp::GdipFillPolygon(
            self.g,
            b.cast(),
            p.as_ptr(),
            p.len() as i32,
            gp::FillModeAlternate,
        );
        gp::GdipDeleteBrush(b.cast());
    }
    unsafe fn lines(&self, points: &[(f32, f32)], width: f32, color: u32) {
        let mut pen = null_mut();
        gp::GdipCreatePen1(color, width * self.k, gp::UnitPixel, &mut pen);
        let p: Vec<_> = points
            .iter()
            .map(|p| gp::PointF {
                X: p.0 * self.k,
                Y: p.1 * self.k,
            })
            .collect();
        gp::GdipDrawLines(self.g, pen, p.as_ptr(), p.len() as i32);
        gp::GdipDeletePen(pen);
    }
    unsafe fn text(&self, b: Box4, s: &str, size: f32, bold: bool, color: u32, center: bool) {
        let (mut family, mut font, mut format, mut brush) =
            (null_mut(), null_mut(), null_mut(), null_mut());
        let name = if bold { "Segoe UI Semibold" } else { "Segoe UI" };
        if gp::GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family) != 0 {
            gp::GdipGetGenericFontFamilySansSerif(&mut family);
        }
        gp::GdipCreateFont(family, size * self.k, 0, gp::UnitPixel, &mut font);
        gp::GdipCreateStringFormat(0, 0, &mut format);
        gp::GdipSetStringFormatAlign(
            format,
            if center {
                gp::StringAlignmentCenter
            } else {
                gp::StringAlignmentNear
            },
        );
        gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
        gp::GdipCreateSolidFill(color, &mut brush);
        let k = self.k;
        let area = gp::RectF {
            X: b.0 * k,
            Y: b.1 * k,
            Width: b.2 * k,
            Height: b.3 * k,
        };
        gp::GdipDrawString(
            self.g,
            wide(s).as_ptr(),
            -1,
            font,
            &area,
            format,
            brush.cast(),
        );
        gp::GdipDeleteBrush(brush.cast());
        gp::GdipDeleteStringFormat(format);
        gp::GdipDeleteFont(font);
        gp::GdipDeleteFontFamily(family);
    }
    // The ViewZero mark, drawn from the same shapes as the app icon.
    unsafe fn mark(&self, x: f32, y: f32, n: f32) {
        let k = n / 80.;
        let at = |p: [(f32, f32); 4]| p.map(|(a, b)| (x + a * k, y + b * k));
        self.shape(&at([(0., 14.), (18., 14.), (40., 72.), (22., 72.)]), 0xffc298ff);
        self.shape(&at([(44., 14.), (62., 14.), (40., 72.), (22., 72.)]), 0xff9456ff);
        let mut pen = null_mut();
        gp::GdipCreatePen1(WHITE, n * 0.063 * self.k, gp::UnitPixel, &mut pen);
        gp::GdipDrawEllipse(
            self.g,
            pen,
            (x + 60. * k) * self.k,
            (y + 2. * k) * self.k,
            16. * k * self.k,
            16. * k * self.k,
        );
        gp::GdipDeletePen(pen);
    }
}
// The photo is scaled once. Repaints copy the finished bitmap.
unsafe fn backdrop(dc: HDC, k: f32) -> HBITMAP {
    let (w, h) = ((W as f32 * k) as i32, (H as f32 * k) as i32);
    let bitmap = CreateCompatibleBitmap(dc, w, h);
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, bitmap);
    {
        let d = Draw::new(mem, k);
        gp::GdipGraphicsClear(d.g, 0xff100e20);
        let raw = SHCreateMemStream(PHOTO.as_ptr(), PHOTO.len() as u32);
        if !raw.is_null() {
            let stream = IStream::from_raw(raw);
            let mut photo = null_mut();
            if gp::GdipLoadImageFromStream(stream.as_raw(), &mut photo) == 0 {
                let cw = w.max(h * 1672 / 941);
                let ch = h.max(w * 941 / 1672);
                gp::GdipDrawImageRectI(d.g, photo.cast(), (w - cw) / 2, (h - ch) / 2, cw, ch);
                gp::GdipDisposeImage(photo.cast());
            }
        }
        let full = (-2., -2., W as f32 + 4., H as f32 + 4.);
        d.round(full, 0.5, (0x8c0c0918, 0x8c0c0918));
        for (r, c) in [(122., 0x18a070ff), (102., 0x1ca070ff), (82., 0x24a070ff), (62., 0x30a070ff)]
        {
            d.circle(430., 146., r, c);
        }
        d.mark(388., 98., 98.);
    }
    SelectObject(mem, old);
    DeleteDC(mem);
    bitmap
}
unsafe fn paint(win: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(win, &mut ps);
    UI.with_borrow_mut(|ui| {
        let k = ui.scale;
        let (w, h) = ((W as f32 * k) as i32, (H as f32 * k) as i32);
        if ui.back.is_null() {
            ui.back = backdrop(dc, k);
        }
        let src = CreateCompatibleDC(dc);
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let (a, b) = (SelectObject(src, ui.back), SelectObject(mem, bitmap));
        BitBlt(mem, 0, 0, w, h, src, 0, 0, SRCCOPY);
        content(&Draw::new(mem, k), ui);
        BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(src, a);
        SelectObject(mem, b);
        DeleteObject(bitmap);
        DeleteDC(src);
        DeleteDC(mem);
    });
    EndPaint(win, &ps);
}
unsafe fn content(d: &Draw, ui: &Ui) {
    let (title, line) = match (ui.stage, REMOVER) {
        (Stage::Ready, true) => ("Remove ViewZero", "Your bookmarks and history stay unless you choose to delete them."),
        (Stage::Ready, false) if ui.update => ("Update ViewZero", "Your bookmarks, history and settings stay as they are."),
        (Stage::Ready, false) => ("Install ViewZero", "A lightweight browser for Windows"),
        (Stage::Working, true) => ("Removing ViewZero", ""),
        (Stage::Working, false) => ("Installing ViewZero", ""),
        (Stage::Finished, true) => ("ViewZero was removed", "Thanks for trying it."),
        (Stage::Finished, false) => ("ViewZero is ready", "You can find it in the Start menu or on your desktop."),
        (Stage::Failed, _) => ("Something went wrong", ""),
    };
    let line = match ui.stage {
        Stage::Finished if !REMOVER && !ui.first && !ui.second => "Open it now to start browsing.",
        _ => line,
    };
    d.text((60., 278., 740., 52.), title, 36., true, WHITE, true);
    let message = MESSAGE.lock().unwrap().clone();
    let text = if matches!(ui.stage, Stage::Working | Stage::Failed) { &message } else { line };
    d.text((110., 330., 640., 44.), text, 15.5, false, SOFT, true);
    let list = ui.items();
    let area = |i: Item| list.iter().find(|x| x.0 == i).map(|x| x.1);
    let focused = |i: Item| ui.keys && list.get(ui.focus).is_some_and(|x| x.0 == i);
    let labels = if REMOVER {
        ["Also delete my browsing data", ""]
    } else {
        ["Desktop shortcut", "Start menu shortcut"]
    };
    for (item, on, label) in [
        (Item::First, ui.first, labels[0]),
        (Item::Second, ui.second, labels[1]),
    ] {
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
            Stage::Finished if REMOVER => "Close",
            Stage::Finished => "Open ViewZero",
            _ if REMOVER => "Remove",
            _ if ui.update => "Update now",
            _ => "Install now",
        };
        d.text((b.0, b.1, b.2, b.3 - 1.), label, 16.5, true, WHITE, true);
    }
    if ui.stage == Stage::Working {
        d.round((280., 420., 300., 6.), 3., (0x70ffffff, 0x70ffffff));
        let x = 280. + (ui.tick % 100) as f32 * 2.2;
        d.round((x, 420., 80., 6.), 3., (0xff9a6bff, PINK));
    }
    if let Some(b) = area(Item::Close) {
        if ui.hover == Some(Item::Close) || focused(Item::Close) {
            d.round(b, 17., (0xffcc294e, 0xffcc294e));
        } else {
            d.round(b, 17., (0x9914101f, 0x9914101f));
        }
        let (x, y) = (b.0 + 12., b.1 + 12.);
        d.lines(&[(x, y), (x + 10., y + 10.)], 1.5, WHITE);
        d.lines(&[(x + 10., y), (x, y + 10.)], 1.5, WHITE);
    }
    let foot = if !REMOVER && ui.stage == Stage::Ready && ui.engine {
        format!("ViewZero {}   ·   Also downloads Microsoft WebView2", work::VERSION)
    } else {
        format!("ViewZero {}", work::VERSION)
    };
    d.text((60., 526., 740., 26.), &foot, 13., false, 0xffb9b1cf, true);
}
fn redraw(win: HWND) {
    unsafe {
        InvalidateRect(win, null(), 0);
    }
}
fn start(win: HWND) {
    let (first, second) = UI.with_borrow_mut(|ui| {
        ui.stage = Stage::Working;
        ui.hover = None;
        (ui.first, ui.second)
    });
    unsafe { SetTimer(win, 1, 30, None) };
    let target = win as usize;
    std::thread::spawn(move || {
        let result = perform(first, second, &|s| {
            *MESSAGE.lock().unwrap() = s.into();
            unsafe { PostMessageW(target as HWND, STATUS, 0, 0) };
        });
        let ok = result.is_ok();
        if let Err(e) = result {
            *MESSAGE.lock().unwrap() = e;
        }
        unsafe { PostMessageW(target as HWND, DONE, ok as usize, 0) };
    });
    redraw(win);
}
fn perform(first: bool, second: bool, report: &dyn Fn(&str)) -> Result<(), String> {
    unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    let result = if REMOVER {
        work::remove(first, report)
    } else {
        let skip = std::env::args().any(|a| a == "--skip-webview2");
        work::install(first, second, skip, report)
    };
    unsafe { CoUninitialize() };
    result
}
fn press(win: HWND, item: Item) {
    let stage = UI.with_borrow_mut(|ui| {
        match item {
            Item::First => ui.first = !ui.first,
            Item::Second => ui.second = !ui.second,
            _ => {}
        }
        ui.stage
    });
    match item {
        Item::Close => unsafe {
            PostMessageW(win, WM_CLOSE, 0, 0);
        },
        Item::Go if stage == Stage::Finished => {
            if !REMOVER {
                work::launch();
            }
            unsafe { PostMessageW(win, WM_CLOSE, 0, 0) };
        }
        Item::Go => start(win),
        _ => redraw(win),
    }
}
fn hit(l: isize) -> Option<Item> {
    UI.with_borrow(|ui| {
        let x = l as i16 as f32 / ui.scale;
        let y = (l >> 16) as i16 as f32 / ui.scale;
        ui.items()
            .into_iter()
            .find(|(_, b)| x >= b.0 && x < b.0 + b.2 && y >= b.1 && y < b.1 + b.3)
            .map(|i| i.0)
    })
}
unsafe extern "system" fn procedure(win: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_PAINT => paint(win),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let now = hit(l);
            if UI.with_borrow_mut(|ui| std::mem::replace(&mut ui.hover, now) != now) {
                redraw(win);
            }
            SetCursor(LoadCursorW(
                null_mut(),
                if now.is_some() { IDC_HAND } else { IDC_ARROW },
            ));
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: win,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => {
            UI.with_borrow_mut(|ui| ui.hover = None);
            redraw(win);
        }
        WM_LBUTTONDOWN if hit(l).is_none() => {
            // The window has no title bar, so any empty area moves it.
            ReleaseCapture();
            SendMessageW(win, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
        }
        WM_LBUTTONUP => {
            if let Some(i) = hit(l) {
                UI.with_borrow_mut(|ui| ui.keys = false);
                press(win, i);
            }
        }
        WM_KEYDOWN => {
            let key = w as u16;
            let back = GetKeyState(VK_SHIFT as i32) < 0;
            let chosen = UI.with_borrow_mut(|ui| {
                let list = ui.items();
                if list.is_empty() {
                    return None;
                }
                let n = list.len();
                match key {
                    VK_TAB => {
                        if ui.keys {
                            ui.focus = (ui.focus + if back { n - 1 } else { 1 }) % n;
                        } else {
                            ui.keys = true;
                            ui.focus = 0;
                        }
                        None
                    }
                    VK_ESCAPE => Some(Item::Close),
                    VK_SPACE if ui.keys => list.get(ui.focus).map(|x| x.0),
                    VK_RETURN if ui.keys => list.get(ui.focus).map(|x| x.0),
                    // Removing data-bearing software should take a deliberate click.
                    VK_RETURN if !REMOVER => Some(Item::Go),
                    _ => None,
                }
            });
            if let Some(i) = chosen {
                press(win, i);
            }
            redraw(win);
        }
        WM_TIMER => {
            UI.with_borrow_mut(|ui| ui.tick += 1);
            redraw(win);
        }
        STATUS => redraw(win),
        DONE => {
            KillTimer(win, 1);
            UI.with_borrow_mut(|ui| {
                ui.stage = if w == 1 { Stage::Finished } else { Stage::Failed };
                ui.focus = 0;
            });
            if w == 1 && !REMOVER && std::env::args().any(|a| a == "--update") {
                press(win, Item::Go);
            }
            redraw(win);
        }
        WM_CLOSE => {
            // Stopping halfway would leave a partial install.
            if UI.with_borrow(|ui| ui.stage != Stage::Working) {
                DestroyWindow(win);
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(win, m, w, l),
    }
    0
}
fn main() {
    unsafe {
        // Setup often runs from Downloads. Never load a library that was saved next to it.
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let (first, second) = if REMOVER {
        (has("--delete-data"), false)
    } else {
        {
        // An update keeps the shortcuts as the person left them.
        let update = has("--update");
        (!update && !has("--no-desktop"), !update && !has("--no-menu"))
    }
    };
    if has("--silent") {
        let ok = perform(first, second, &|_| {}).is_ok();
        if ok && REMOVER {
            work::tidy();
        }
        std::process::exit(if ok { 0 } else { 1 });
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let mut token = 0;
        gp::GdiplusStartup(
            &mut token,
            &gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        let k = GetDpiForSystem() as f32 / 96.;
        UI.with_borrow_mut(|ui| {
            ui.scale = k;
            ui.first = first;
            ui.second = second;
            ui.update = work::installed();
            ui.engine = work::needs_engine();
        });
        let module = GetModuleHandleW(null());
        let name = wide("ViewZeroSetup");
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(procedure),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            hIcon: LoadIconW(module, 1usize as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class);
        let (w, h) = ((W as f32 * k) as i32, (H as f32 * k) as i32);
        let win = CreateWindowExW(
            WS_EX_APPWINDOW,
            name.as_ptr(),
            wide(if REMOVER { "Remove ViewZero" } else { "ViewZero Setup" }).as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if win.is_null() {
            std::process::exit(1);
        }
        let corner = 2u32;
        DwmSetWindowAttribute(win, 33, (&corner as *const u32).cast(), 4);
        ShowWindow(win, SW_SHOW);
        SetForegroundWindow(win);
        if !REMOVER && has("--update") {
            start(win);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let finished = UI.with_borrow_mut(|ui| {
            DeleteObject(ui.back);
            ui.stage == Stage::Finished
        });
        gp::GdiplusShutdown(token);
        if REMOVER && finished {
            work::tidy();
        }
    }
}
