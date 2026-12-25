use super::*;
use windows::Win32::System::Com::IStream;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use Action::*;
pub(super) const BG: u32 = 0x0e0d13;
pub(super) const PANEL: u32 = 0x1a1921;
pub(super) const THEMES: [(&str, u32, u32); 12] = [
    ("Darkus", 0xaf86ff, 0x8052ef),
    ("Ocean", 0x61caff, 0x2464d9),
    ("Orchid", 0xe783fd, 0xa834be),
    ("Mint", 0x70e4bc, 0x008671),
    ("Sunset", 0xff886d, 0xe14b2a),
    ("Rose", 0xff8bba, 0xd63c70),
    ("Amber", 0xffc562, 0xb77619),
    ("Ice", 0x98dafa, 0x287fb4),
    ("Matcha", 0xbcdc85, 0x598335),
    ("Coffee", 0xe9b18c, 0x9a5932),
    ("Aurora", 0x5eeada, 0x5842ec),
    ("Graphite", 0xd1d3de, 0x616676),
];
thread_local! {pub static THEME:Cell<usize>=Cell::new(store::theme());}
pub fn accent() -> u32 {
    THEMES[THEME.get()].1
}
pub fn tone() -> u32 {
    THEMES[THEME.get()].2
}
const WHITE: u32 = 0xf8f7ff;
pub const fn rgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | (c >> 16)
}
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: px(x),
        top: px(y),
        right: px(x + w),
        bottom: px(y + h),
    }
}
pub unsafe fn font(size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -px(size),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    )
}
pub unsafe fn text(
    dc: HDC,
    mut r: RECT,
    s: &str,
    size: i32,
    weight: i32,
    color: u32,
    centered: bool,
) {
    let f = font(size, weight);
    let prev = SelectObject(dc, f);
    SetTextColor(dc, rgb(color));
    let mut buf = wide(s);
    DrawTextW(
        dc,
        buf.as_mut_ptr(),
        -1,
        &mut r,
        DT_VCENTER
            | DT_SINGLELINE
            | DT_NOPREFIX
            | DT_END_ELLIPSIS
            | if centered { DT_CENTER } else { 0 },
    );
    SelectObject(dc, prev);
    DeleteObject(f);
}
pub(super) struct Canvas {
    g: *mut gp::GpGraphics,
    dc: HDC,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDeleteGraphics(self.g);
        }
    }
}
impl Canvas {
    pub(super) unsafe fn new(dc: HDC) -> Self {
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        Self { g, dc }
    }
    // A JPEG or PNG, cut to a circle.
    pub(super) unsafe fn portrait(&self, r: RECT, data: &[u8]) {
        let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
        if stream.is_null() {
            return;
        }
        let stream = IStream::from_raw(stream);
        let mut photo = null_mut();
        if gp::GdipLoadImageFromStream(stream.as_raw(), &mut photo) != 0 {
            return;
        }
        let (x, y, size) = (r.left as f32, r.top as f32, (r.right - r.left) as f32);
        let mut width = 0;
        gp::GdipGetImageWidth(photo, &mut width);
        let mut brush = null_mut();
        if gp::GdipCreateTexture(photo, gp::WrapModeTile, &mut brush) == 0 {
            let scale = size / width.max(1) as f32;
            gp::GdipSetInterpolationMode(self.g, gp::InterpolationModeHighQualityBicubic);
            gp::GdipTranslateTextureTransform(brush, x, y, gp::MatrixOrderPrepend);
            gp::GdipScaleTextureTransform(brush, scale, scale, gp::MatrixOrderPrepend);
            gp::GdipFillEllipse(self.g, brush.cast(), x, y, size, size);
            gp::GdipDeleteBrush(brush.cast());
        }
        gp::GdipDisposeImage(photo);
    }
    pub(super) unsafe fn panel(&self, r: RECT, radius: i32, color: u32) {
        let (x, y, w, h) = (
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
        );
        let mut b = null_mut();
        gp::GdipCreateSolidFill(
            if color <= 0xffffff {
                0xff000000 | color
            } else {
                color
            },
            &mut b,
        );
        if radius == 0 {
            gp::GdipFillRectangle(self.g, b.cast(), x, y, w, h);
        } else if radius * 2 >= w as i32 && w == h {
            gp::GdipFillEllipse(self.g, b.cast(), x, y, w, h);
        } else {
            let d = (px(radius * 2) as f32).min(w).min(h);
            let mut path = null_mut();
            gp::GdipCreatePath(0, &mut path);
            for (a, b, c) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                gp::GdipAddPathArc(path, a, b, d, d, c, 90.);
            }
            gp::GdipClosePathFigure(path);
            gp::GdipFillPath(self.g, b.cast(), path);
            gp::GdipDeletePath(path);
        }
        gp::GdipDeleteBrush(b.cast());
    }
    pub(super) unsafe fn gradient(&self, r: RECT, radius: i32, from: u32, to: u32) {
        let mut brush = null_mut();
        let a = gp::Point {
            X: r.left,
            Y: r.top,
        };
        let b = gp::Point {
            X: r.right,
            Y: r.bottom,
        };
        gp::GdipCreateLineBrushI(
            &a,
            &b,
            from | 0xff000000,
            to | 0xff000000,
            gp::WrapModeTile,
            &mut brush,
        );
        let d = px(radius * 2) as f32;
        let mut path = null_mut();
        gp::GdipCreatePath(0, &mut path);
        let (x, y, right, bottom) = (
            r.left as f32,
            r.top as f32,
            r.right as f32 - d,
            r.bottom as f32 - d,
        );
        for (a, b, c) in [
            (x, y, 180.),
            (right, y, 270.),
            (right, bottom, 0.),
            (x, bottom, 90.),
        ] {
            gp::GdipAddPathArc(path, a, b, d, d, c, 90.);
        }
        gp::GdipClosePathFigure(path);
        gp::GdipFillPath(self.g, brush.cast(), path);
        gp::GdipDeletePath(path);
        gp::GdipDeleteBrush(brush.cast());
    }
    unsafe fn poly(&self, x: i32, y: i32, k: f32, pts: &[(i32, i32)], color: u32) {
        let mut b = null_mut();
        gp::GdipCreateSolidFill(0xff000000 | color, &mut b);
        let pts: Vec<_> = pts
            .iter()
            .map(|&(a, b)| gp::PointF {
                X: px(x) as f32 + k * a as f32,
                Y: px(y) as f32 + k * b as f32,
            })
            .collect();
        gp::GdipFillPolygon(self.g, b.cast(), pts.as_ptr(), pts.len() as i32, 0);
        gp::GdipDeleteBrush(b.cast());
    }
    unsafe fn arc(&self, x: i32, y: i32, d: i32, thick: f32, from: f32, len: f32, col: u32) {
        let mut p = null_mut();
        gp::GdipCreatePen1(
            col | 0xff000000,
            thick * SCALE.get() as f32 / 96.,
            gp::UnitPixel,
            &mut p,
        );
        gp::GdipDrawArc(
            self.g,
            p,
            px(x) as f32,
            px(y) as f32,
            px(d) as f32,
            px(d) as f32,
            from,
            len,
        );
        gp::GdipDeletePen(p);
    }
    pub(super) unsafe fn mark(&self, x: i32, y: i32, n: i32) {
        let k = px(n) as f32 / 80.;
        self.poly(x, y, k, &[(0, 14), (18, 14), (40, 72), (22, 72)], 0xc298ff);
        self.poly(x, y, k, &[(44, 14), (62, 14), (40, 72), (22, 72)], 0x9456ff);
        self.arc(
            x + n * 60 / 80,
            y + n * 2 / 80,
            (n * 16 / 80).max(4),
            (n as f32 * 0.063).max(1.3),
            0.,
            360.,
            WHITE,
        );
    }
    pub(super) unsafe fn glyph(&self, r: RECT, code: u16, size: i32, color: u32) {
        let f = CreateFontW(
            -px(size),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe MDL2 Assets").as_ptr(),
        );
        let old = SelectObject(self.dc, f);
        SetTextColor(self.dc, rgb(color));
        let mut r = r;
        let mut buf = [code, 0];
        DrawTextW(
            self.dc,
            buf.as_mut_ptr(),
            1,
            &mut r,
            DT_VCENTER | DT_CENTER | DT_SINGLELINE,
        );
        SelectObject(self.dc, old);
        DeleteObject(f);
    }
    pub(super) unsafe fn image(&self, icon: *mut gp::GpBitmap, x: i32, y: i32, n: i32) {
        gp::GdipDrawImageRectI(self.g, icon.cast(), px(x), px(y), px(n), px(n));
    }
    unsafe fn google(&self, x: i32, y: i32) {
        for (a, b, c) in [
            (40., 108., 0x34a853),
            (147., 64., 0xfbbc05),
            (210., 108., 0xea4335),
            (-3., 51., 0x4285f4),
        ] {
            self.arc(x - 8, y - 8, 16, 4., a, b, c);
        }
        self.panel(rect(x, y - 2, 10, 4), 0, 0x4285f4);
    }
    unsafe fn site(&self, i: usize, x: i32, y: i32) {
        let k = SCALE.get() as f32 / 96.;
        match i {
            0 => {
                self.poly(
                    x,
                    y,
                    k,
                    &[
                        (-13, -9),
                        (-8, -9),
                        (0, -3),
                        (8, -9),
                        (13, -9),
                        (13, 10),
                        (8, 10),
                        (8, -2),
                        (0, 4),
                        (-8, -2),
                        (-8, 10),
                        (-13, 10),
                    ],
                    0xf65448,
                );
                self.panel(rect(x - 13, y - 5, 5, 15), 1, 0x4386fa);
                self.panel(rect(x + 8, y - 5, 5, 15), 1, 0x39b578);
                self.poly(x, y, k, &[(8, -9), (13, -9), (13, -5), (8, -2)], 0xffbd18);
            }
            1 => {
                self.panel(rect(x - 13, y - 13, 26, 26), 13, WHITE);
                self.poly(
                    x,
                    y,
                    k,
                    &[
                        (-8, -8),
                        (-3, -6),
                        (3, -6),
                        (8, -8),
                        (8, -3),
                        (9, 0),
                        (7, 4),
                        (3, 6),
                        (4, 13),
                        (-4, 13),
                        (-3, 6),
                        (-7, 4),
                        (-9, 0),
                        (-8, -3),
                    ],
                    0x211e2a,
                );
            }
            2 => {
                self.panel(rect(x - 14, y - 10, 28, 20), 6, 0xff1631);
                self.poly(x, y, k, &[(-3, -5), (6, 0), (-3, 5)], WHITE);
            }
            3 => {
                self.panel(rect(x - 13, y - 13, 26, 26), 13, 0xff5313);
                self.panel(rect(x - 9, y - 5, 18, 12), 6, WHITE);
                self.panel(rect(x + 3, y - 10, 4, 4), 2, WHITE);
                self.panel(rect(x, y - 9, 5, 2), 1, WHITE);
                self.panel(rect(x, y - 9, 2, 5), 1, WHITE);
                for dx in [-5, 2] {
                    self.panel(rect(x + dx, y - 1, 3, 3), 2, 0xe04b10);
                }
                self.arc(x - 3, y - 2, 6, 1., 40., 100., 0xe04b10);
            }
            _ => {
                let f = CreateFontW(
                    -px(27),
                    0,
                    0,
                    0,
                    500,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Georgia").as_ptr(),
                );
                let old = SelectObject(self.dc, f);
                SetTextColor(self.dc, rgb(WHITE));
                DrawTextW(
                    self.dc,
                    wide("W").as_mut_ptr(),
                    1,
                    &mut rect(x - 18, y - 19, 36, 38),
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(self.dc, old);
                DeleteObject(f);
            }
        }
    }
}
pub struct Wallpaper(HBITMAP, i32, i32);
impl Drop for Wallpaper {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
thread_local! {
    // While someone drags an edge: true, and the photo in its own size once it is needed.
    static DRAG: Cell<(bool, HBITMAP)> = const { Cell::new((false, null_mut())) };
    // The picture of the window for the size in pixels that comes next.
    static READY: Cell<(HBITMAP, i32, i32)> = const { Cell::new((null_mut(), 0, 0)) };
}
static PHOTO: &[u8] = include_bytes!("../assets/dusk.jpg");
const PHOTO_W: usize = 1672;
const PHOTO_H: usize = 941;
type Early = std::thread::JoinHandle<Option<Vec<u32>>>;
static EARLY: std::sync::Mutex<Option<Early>> = std::sync::Mutex::new(None);
// Reads the photo beside the rest of the start, because the first window needs it at once.
pub fn early() {
    let work = std::thread::Builder::new().spawn(|| unsafe { pixels() });
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = work.ok();
}
fn take_early() -> Option<Early> {
    EARLY.lock().unwrap_or_else(|e| e.into_inner()).take()
}
// The window is there. A photo that it did not need must not stay in memory.
pub fn forget_early() {
    take_early();
}
// The colors of the photo in its own size.
unsafe fn pixels() -> Option<Vec<u32>> {
    let stream = SHCreateMemStream(PHOTO.as_ptr(), PHOTO.len() as u32);
    if stream.is_null() {
        return None;
    }
    let stream = IStream::from_raw(stream);
    let mut photo = null_mut();
    if gp::GdipLoadImageFromStream(stream.as_raw(), &mut photo) != 0 {
        return None;
    }
    let mut out = vec![0u32; PHOTO_W * PHOTO_H];
    let mut data = gp::BitmapData {
        Width: PHOTO_W as u32,
        Height: PHOTO_H as u32,
        Stride: PHOTO_W as i32 * 4,
        PixelFormat: 0x22009,
        Scan0: out.as_mut_ptr().cast(),
        ..Default::default()
    };
    let all = gp::Rect { X: 0, Y: 0, Width: PHOTO_W as i32, Height: PHOTO_H as i32 };
    // 1 | 4: only read, into our own memory.
    let ok = gp::GdipBitmapLockBits(photo.cast(), &all, 5, 0x22009, &mut data) == 0;
    if ok {
        gp::GdipBitmapUnlockBits(photo.cast(), &mut data);
    }
    gp::GdipDisposeImage(photo);
    ok.then_some(out)
}
// Where each dot of a line comes from: the first of two dots, and the share of the second in 256.
fn sources(from: i32, count: usize, size: i32, own: usize) -> Vec<(usize, u32)> {
    (0..count as i64)
        .map(|i| {
            let at = ((2 * (i - from as i64) + 1) * own as i64 * 128 / size as i64 - 128).clamp(0, (own as i64 - 1) * 256);
            let first = (at / 256).min(own as i64 - 2);
            (first as usize, (at - first * 256) as u32)
        })
        .collect()
}
// Enlarges the photo to the given place in a picture of w x h, on several processor cores.
fn enlarge(photo: &[u32], (x, y, cw, ch): (i32, i32, i32, i32), w: usize, h: usize) -> Vec<u32> {
    let blend = |a: u32, b: u32, k: u32| {
        let part = |mask: u32| ((a & mask) * (256 - k) + (b & mask) * k) >> 8 & mask;
        part(0xff00ff) | ((a >> 8 & 0xff) * (256 - k) + (b >> 8 & 0xff) * k) & 0xff00
    };
    let (cols, rows) = (sources(x, w, cw, PHOTO_W), sources(y, h, ch, PHOTO_H));
    let mut out = vec![0u32; w * h];
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let part = h.div_ceil(cores);
    std::thread::scope(|s| {
        for (lines, rows) in out.chunks_mut(part * w).zip(rows.chunks(part)) {
            let cols = &cols;
            s.spawn(move || {
                for (line, &(top, k)) in lines.chunks_mut(w).zip(rows) {
                    let (a, b) = photo[top * PHOTO_W..(top + 2) * PHOTO_W].split_at(PHOTO_W);
                    for (dot, &(left, j)) in line.iter_mut().zip(cols) {
                        *dot = blend(blend(a[left], a[left + 1], j), blend(b[left], b[left + 1], j), k);
                    }
                }
            });
        }
    });
    out
}
impl Wallpaper {
    // Makes the photo in the size of the page, unless it is there already.
    unsafe fn fit(slot: &mut Option<Self>, dc: HDC, w: i32, h: i32) {
        if slot.as_ref().is_some_and(|s| s.1 == w && s.2 == h) {
            return;
        }
        let made = Self(CreateCompatibleBitmap(dc, w, h), w, h);
        let tmp = CreateCompatibleDC(dc);
        let old = SelectObject(tmp, made.0);
        let (cw, ch) = (w.max(h * 1672 / 941), h.max(w * 941 / 1672));
        let (x, y) = ((w - cw) / 2, (h - ch) / 2);
        let (dragging, mut raw) = DRAG.get();
        // Enlarging it ourselves takes a fraction of the time that GDI+ needs.
        let mut done = false;
        if !dragging && cw >= PHOTO_W as i32 {
            // A little outside, as below.
            let place = (x - 2, y - 2, cw + 4, ch + 4);
            let photo = take_early().and_then(|t| t.join().ok().flatten()).or_else(|| pixels());
            if let Some(photo) = photo {
                let dots = enlarge(&photo, place, w as usize, h as usize);
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                done = SetDIBitsToDevice(tmp, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, dots.as_ptr().cast(), &info, DIB_RGB_COLORS) != 0;
            }
        }
        if raw.is_null() && !done {
            let g = Canvas::new(tmp);
            gp::GdipGraphicsClear(g.g, 0xff100e20);
            let stream = SHCreateMemStream(PHOTO.as_ptr(), PHOTO.len() as u32);
            if !stream.is_null() {
                let stream = IStream::from_raw(stream);
                let mut photo = null_mut();
                if gp::GdipLoadImageFromStream(stream.as_raw(), &mut photo) == 0 {
                    if dragging {
                        gp::GdipCreateHBITMAPFromBitmap(photo.cast(), &mut raw, 0xff100e20);
                        DRAG.set((true, raw));
                    } else {
                        // Three times as fast as the normal mode, which also looks worse.
                        gp::GdipSetInterpolationMode(g.g, gp::InterpolationModeHighQualityBilinear);
                        // This mode blends the outermost pixels with nothing, so they go outside.
                        gp::GdipDrawImageRectI(g.g, photo, x - 2, y - 2, cw + 4, ch + 4);
                    }
                    gp::GdipDisposeImage(photo);
                }
            }
        }
        if !raw.is_null() {
            // A rough picture in 2 ms, so the window keeps up with the mouse.
            let from = CreateCompatibleDC(dc);
            let was = SelectObject(from, raw);
            SetStretchBltMode(tmp, COLORONCOLOR);
            StretchBlt(tmp, x, y, cw, ch, from, 0, 0, 1672, 941, SRCCOPY);
            SelectObject(from, was);
            DeleteDC(from);
        }
        SelectObject(tmp, old);
        DeleteDC(tmp);
        *slot = Some(made);
    }
    unsafe fn draw(slot: &mut Option<Self>, dc: HDC, w: i32, h: i32) {
        let left = px(strip::side());
        let (w, h) = (px(w) - left, px(h - bar()));
        if w <= 0 || h <= 0 {
            return;
        }
        Self::fit(slot, dc, w, h);
        let tmp = CreateCompatibleDC(dc);
        let old = SelectObject(tmp, slot.as_ref().unwrap().0);
        BitBlt(dc, left, px(bar()), w, h, tmp, 0, 0, SRCCOPY);
        SelectObject(tmp, old);
        DeleteDC(tmp);
    }
}
// Draws the window for the size in pixels that it is about to get. The old picture stays on the
// screen until then, so nobody sees a half-drawn window.
pub unsafe fn prepare(wide: i32, high: i32) {
    let (w, h) = units(wide, high);
    forget();
    // In full screen the page covers everything.
    if w <= 0 || h <= bar() || site::full() || SCREEN.with(|s| s.try_borrow_mut().is_err()) {
        return;
    }
    let height = height(h);
    SCREEN.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return };
        let dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, px(w), px(height));
        let old = SelectObject(mem, bitmap);
        s.paint(mem, w, height);
        SelectObject(mem, old);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
        READY.set((bitmap, wide, high));
    });
}
unsafe fn forget() {
    let (bitmap, ..) = READY.replace((null_mut(), 0, 0));
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
}
// Shows what `prepare` drew. This comes first after the window has its new size.
pub unsafe fn show() {
    let (bitmap, wide, high) = READY.get();
    let mut r = RECT::default();
    GetClientRect(hwnd(), &mut r);
    if !bitmap.is_null() && (r.right, r.bottom) == (wide, high) {
        // Without clipping, because the text fields and the page are not in their new places yet.
        let dc = GetDCEx(hwnd(), null_mut(), DCX_CACHE);
        let tmp = CreateCompatibleDC(dc);
        let old = SelectObject(tmp, bitmap);
        let mut size = BITMAP::default();
        GetObjectW(bitmap, std::mem::size_of::<BITMAP>() as i32, (&mut size as *mut BITMAP).cast());
        BitBlt(dc, 0, 0, size.bmWidth, size.bmHeight, tmp, 0, 0, SRCCOPY);
        SelectObject(tmp, old);
        DeleteDC(tmp);
        // The page itself lies above this. It shows until the web engine has drawn the new part.
        r.top = size.bmHeight;
        SetDCBrushColor(dc, rgb(BG));
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        ReleaseDC(hwnd(), dc);
    }
    forget();
}
// How much of the window ViewZero draws itself. The page covers the rest.
fn height(h: i32) -> i32 {
    if strip::side() > 0 {
        h
    } else if SCREEN.with_borrow(|s| s.controller.is_some() && s.err.is_none()) {
        bar() + if dock::width() > 0 { dock::HEAD } else { 0 }
    } else {
        h
    }
}
pub fn dragging(on: bool) {
    let (_, raw) = DRAG.replace((on, null_mut()));
    if !raw.is_null() {
        unsafe { DeleteObject(raw) };
        // The rough picture makes way for the good one.
        SCREEN.with_borrow_mut(|s| s.wallpaper = None);
        redraw();
    }
}

impl Screen {
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.hits
            .iter()
            .position(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    }
    pub(super) fn add(&mut self, r: RECT, action: Action) -> bool {
        let hot = self.hover == Some(self.hits.len());
        self.hits.push((r, action));
        hot
    }
    pub(super) unsafe fn button(&mut self, g: &Canvas, r: RECT, action: Action, code: u16, size: i32) {
        let hot = self.add(r, action);
        if hot {
            g.panel(
                r,
                7,
                if matches!(action, Exit) {
                    0xcc294e
                } else {
                    0x383246
                },
            );
        }
        g.glyph(r, code, size, if hot { WHITE } else { 0xd6d2e1 });
    }
    unsafe fn paint(&mut self, dc: HDC, w: i32, h: i32) {
        self.last = self.hits.drain(..).map(|h| h.1).collect();
        SetBkMode(dc, TRANSPARENT as i32);
        if self.home && self.photo {
            Wallpaper::draw(&mut self.wallpaper, dc, w, h);
        }
        let g = Canvas::new(dc);
        if self.home && !self.photo {
            g.panel(rect(0, 0, w, h), 0, BG);
        }
        let up = strip::upright();
        if !up {
            g.panel(rect(0, 0, w, 40), 0, BG);
        }
        // The row with the address ends before the window buttons when it is the only row.
        let (top, all) = (line(), w);
        let w = row(w);
        g.panel(rect(0, top, all, 46), 0, PANEL);
        if up {
            self.list(&g, dc, h);
        } else {
            self.strip(&g, dc, all);
        }
        for (i, (action, code)) in [
            (Min, 0xe921),
            (
                Max,
                if IsZoomed(hwnd()) == 0 {
                    0xe922
                } else {
                    0xe923
                },
            ),
            (Exit, 0xe8bb),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                &g,
                rect(all - 137 + i as i32 * 45, if up { 5 } else { 2 }, 44, 36),
                action,
                code,
                11,
            );
        }
        let loading = self.shield.as_ref().is_some_and(|s| s.loading.get());
        if loading {
            g.panel(rect(0, bar() - 2, all, 2), 0, accent());
        }
        for (i, (code, cmd)) in [
            (0xe72b, Back),
            (0xe72a, Forward),
            if loading {
                (0xe711, Utility(27))
            } else {
                (0xe72c, Reload)
            },
            (0xe80f, Home),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(&g, rect(7 + 35 * i as i32, top + 7, 32, 32), Run(cmd), code, 16);
        }
        let (ax, aw) = address_box(all);
        g.panel(
            rect(ax, top + 5, aw, 36),
            11,
            if GetFocus() == EDIT.get() {
                accent()
            } else {
                0x393444
            },
        );
        g.panel(rect(ax + 1, top + 6, aw - 2, 34), 10, ADDRESS);
        // The site menu. Pages that never opened have none.
        if !self.home && self.err.is_none() && allowed(&self.url) {
            let r = rect(ax + 4, top + 8, if self.insecure { 91 } else { 29 }, 30);
            if self.add(r, Run(Utility(panel::SITE))) {
                g.panel(r, 8, 0x302541);
            }
        }
        if self.insecure {
            text(
                dc,
                rect(ax + 5, top + 5, 89, 35),
                "Not secure",
                13,
                600,
                0xffb453,
                true,
            );
        } else {
            g.glyph(
                rect(ax + 2, top + 5, 32, 36),
                if self.home {
                    0xe721
                } else if self.err.is_some() || site::blank(&self.url) {
                    // No padlock for a page that never opened.
                    0xe946
                } else {
                    0xe72e
                },
                13,
                0xbab4cb,
            );
        }
        for (i, (tool, icon, lit)) in self.tools.clone().into_iter().enumerate() {
            let r = rect(ax + aw - 91 - 32 * i as i32, top + 8, 31, 30);
            if lit {
                g.panel(r, 8, tone());
            }
            self.button(&g, r, Run(Utility(tool)), icon, 15);
        }
        let shield = rect(ax + aw - 59, top + 8, 54, 30);
        let badge = self
            .shield
            .as_ref()
            .map_or_else(|| "0".into(), |s| s.status());
        if self.add(shield, Protect) {
            g.panel(shield, 8, 0x302541);
        }
        let color = if badge == "Off" { 0xffb453 } else { accent() };
        g.glyph(rect(ax + aw - 60, top + 8, 30, 30), 0xea18, 16, color);
        text(
            dc,
            rect(ax + aw - 33, top + 7, 27, 31),
            &badge,
            12,
            600,
            color,
            true,
        );
        self.button(&g, rect(w - 204, top + 7, 31, 32), Run(Utility(89)), 0xea86, 16);
        // This page of the Chrome Web Store has something to add, or a newer version waits.
        if !private() && (!extension::waiting().is_empty()
                || extension::offered(&self.url).is_some_and(|id| !extension::known(&id)))
        {
            g.panel(rect(w - 183, top + 10, 7, 7), 4, accent());
        }
        self.button(&g, rect(w - 171, top + 7, 31, 32), Run(Utility(83)), 0xe722, 16);
        // While recording, this button shows it and stops it.
        let r = rect(w - 138, top + 7, 31, 32);
        if record::active() {
            let hot = self.add(r, Run(Utility(69)));
            g.panel(r, 7, if hot { 0xf0476a } else { 0xcc294e });
            g.glyph(r, 0xe71a, 14, WHITE);
        } else {
            self.button(&g, r, Run(Utility(69)), 0xe714, 16);
        }
        // While files download, a ring around this button fills up.
        let r = rect(w - 105, top + 7, 31, 32);
        if let Some(share) = actions::share() {
            self.button(&g, r, Run(Utility(74)), 0xe896, 11);
            g.arc(w - 102, top + 11, 24, 2.4, 0., 360., 0x484156);
            match share {
                Some(n) => g.arc(w - 102, top + 11, 24, 2.4, -90., (n as f32 * 3.6).max(8.), accent()),
                // The size is not known, so a part of the ring goes round.
                None => {
                    let turn = windows_sys::Win32::System::SystemInformation::GetTickCount() / 400 % 8;
                    g.arc(w - 102, top + 11, 24, 2.4, turn as f32 * 45., 90., accent());
                }
            }
        } else {
            self.button(&g, r, Run(Utility(74)), 0xe896, 16);
        }
        // The padlock is open while the passwords are.
        let lock = if panel::passwords::unlocked() { 0xe785 } else { 0xe72e };
        self.button(&g, rect(w - 72, top + 7, 31, 32), Run(Utility(panel::VAULT)), lock, 16);
        if actions::share().is_none() && (torrent::active() || actions::FRESH.get()) {
            g.panel(rect(w - 84, top + 10, 7, 7), 4, accent());
        }
        if let Some((name, color)) = profiles::chip() {
            let r = rect(w - 204 - PRIVATE, top + 7, PRIVATE - 6, 32);
            self.add(r, Run(Utility(panel::PROFILES)));
            g.panel(r, 11, color);
            text(dc, RECT { left: r.left + px(7), right: r.right - px(7), ..r }, &name, 13, 600, 0xf0e9ff, true);
        }
        self.button(&g, rect(w - 39, top + 7, 32, 32), Menu, 0xe700, 16);
        if update::waiting().is_some() {
            g.panel(rect(w - 16, top + 9, 8, 8), 4, accent());
        }
        // From here on it is about the page.
        let w = all;
        let left = strip::side();
        self.dock(&g, dc, w, h);
        if self.home {
            let mid = (left + w) / 2;
            let y = center(h);
            if private() {
                text(
                    dc,
                    rect(mid - 200, y - 95, 400, 46),
                    if guest() { "Guest window" } else { "Private window" },
                    30,
                    600,
                    WHITE,
                    true,
                );
            } else if self.clock && h >= 580 {
                let t = actions::time();
                text(
                    dc,
                    rect(mid - 180, y - 136, 360, 74),
                    &format!("{:02}:{:02}", t.wHour, t.wMinute),
                    62,
                    600,
                    WHITE,
                    true,
                );
                let day = [
                    "Sunday",
                    "Monday",
                    "Tuesday",
                    "Wednesday",
                    "Thursday",
                    "Friday",
                    "Saturday",
                ][t.wDayOfWeek as usize];
                let month = [
                    "",
                    "January",
                    "February",
                    "March",
                    "April",
                    "May",
                    "June",
                    "July",
                    "August",
                    "September",
                    "October",
                    "November",
                    "December",
                ][t.wMonth as usize];
                let greeting = match t.wHour {
                    0..=11 => "Good morning",
                    12..=17 => "Good afternoon",
                    _ => "Good evening",
                };
                text(
                    dc,
                    rect(mid - 248, y - 64, 496, 26),
                    &format!("{greeting}   ·   {day}, {month} {}", t.wDay),
                    15,
                    500,
                    WHITE,
                    true,
                );
            } else {
                g.mark(mid - 105, y - 100, 49);
                text(
                    dc,
                    rect(mid - 45, y - 110, 181, 66),
                    "ViewZero",
                    35,
                    650,
                    WHITE,
                    false,
                );
            }
            g.panel(rect(mid - 268, y - 25, 536, 60), 19, 0x45040010);
            g.panel(
                rect(mid - 268, y - 28, 536, 56),
                17,
                if GetFocus() == SEARCH.get() {
                    0xb298f6
                } else {
                    0x6a5e86
                },
            );
            g.panel(rect(mid - 267, y - 27, 534, 54), 16, FIELD);
            if self.engine == "Google" {
                g.google(mid - 238, y);
            } else {
                g.glyph(rect(mid - 250, y - 14, 29, 29), 0xe721, 19, accent());
            }
            let go = rect(mid + 218, y - 19, 39, 38);
            let hot = self.add(go, Go);
            g.panel(go, 12, if hot { 0x9b73ff } else { tone() });
            g.glyph(go, 0xe72a, 17, WHITE);
            if !private() {
                if self.shortcuts {
                    for (i, (name, _)) in LINKS.iter().enumerate() {
                        let x = mid + (i as i32 - 2) * 89;
                        let hot = self.add(rect(x - 40, y + 45, 80, 80), Run(Link(i)));
                        g.panel(
                            rect(x - 24, y + 54, 48, 48),
                            15,
                            if hot { 0xf04c3c68 } else { 0xc21a142b },
                        );
                        g.site(i, x, y + 78);
                        text(
                            dc,
                            rect(x - 44, y + 105, 88, 24),
                            name,
                            13,
                            600,
                            0x160d25,
                            true,
                        );
                        text(
                            dc,
                            rect(x - 44, y + 104, 88, 24),
                            name,
                            13,
                            600,
                            WHITE,
                            true,
                        );
                    }
                }
            } else {
                g.panel(rect(mid - 267, y + 48, 534, 70), 15, 0xd9131020);
                text(
                    dc,
                    rect(mid - 264, y + 55, 528, 25),
                    if guest() {
                        "Nothing from a profile is here, and nothing stays when you close it."
                    } else {
                        "Private tabs use separate cookies and site data."
                    },
                    15,
                    500,
                    WHITE,
                    true,
                );
                text(
                    dc,
                    rect(mid - 264, y + 81, 528, 25),
                    "Websites and your network can still see your activity.",
                    14,
                    400,
                    0xd6cde9,
                    true,
                );
            }
            let edit = rect(w - 148, h - 53, 129, 35);
            let hot = self.add(edit, Run(Utility(188)));
            g.panel(edit, 18, if hot { tone() } else { 0xd916131f });
            g.glyph(rect(w - 143, h - 52, 35, 33), 0xe771, 15, WHITE);
            text(
                dc,
                rect(w - 108, h - 53, 80, 35),
                "Customize",
                13,
                600,
                WHITE,
                true,
            );
        } else if let Some(err) = self.err {
            g.panel(rect(left, bar(), w - left, h - bar()), 0, BG);
            let y = (bar() + (h - bar()) / 2 - 130).max(bar() + 12);
            g.mark((left + w) / 2 - 33, y, 66);
            let (title, hint) = err.split_once('\n').unwrap_or((err, ""));
            text(dc, rect(left + 20, y + 80, w - left - 40, 44), title, 26, 600, WHITE, true);
            let mut line = y + 124;
            for s in hint.lines() {
                text(dc, rect(left + 20, line, w - left - 40, 26), s, 15, 400, 0xbab4cb, true);
                line += 26;
            }
            let host = crate::shield::hostname(&self.url);
            text(dc, rect(left + 20, line + 2, w - left - 40, 26), &host, 13, 500, accent(), true);
            line += 44;
            // The safe choice is the bright one.
            let buttons: &[(&str, u32, bool)] = if err == site::INSECURE {
                &[("Go back", 18, true), ("Continue anyway", 17, false)]
            } else {
                &[("Try again", 0, true)]
            };
            let total = buttons.len() as i32 * 172 - 12;
            for (i, &(label, key, main)) in buttons.iter().enumerate() {
                let r = rect((left + w) / 2 - total / 2 + i as i32 * 172, line, 160, 40);
                let cmd = if key == 0 { Reload } else { Utility(key) };
                let hot = self.add(r, Run(cmd));
                let fill = match (main, hot) {
                    (true, false) => tone(),
                    (true, true) => accent(),
                    (false, false) => 0x302c3e,
                    (false, true) => 0x4a4260,
                };
                g.panel(r, 20, fill);
                text(dc, r, label, 15, 600, WHITE, true);
            }
        } else if self.controller.is_none() {
            g.panel(rect(left, bar(), w - left, h - bar()), 0, BG);
            text(
                dc,
                rect(left, h / 2 - 22, w - left, 44),
                "Opening page…",
                16,
                500,
                WHITE,
                true,
            );
        }
    }
}
pub unsafe fn paint() {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd(), &mut ps);
    let (w, h) = dimensions();
    let height = height(h);
    if w > 0 && height > 0 {
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, px(w), px(height));
        let prev = SelectObject(mem, bitmap);
        SCREEN.with_borrow_mut(|s| s.paint(mem, w, height));
        BitBlt(dc, 0, 0, px(w), px(height), mem, 0, 0, SRCCOPY);
        SelectObject(mem, prev);
        DeleteObject(bitmap);
        DeleteDC(mem);
        // Behind the page, until the web engine has drawn it in the new size.
        let side = dock::width();
        if height < h {
            let g = Canvas::new(dc);
            g.panel(rect(0, height, w - side, h - height), 0, BG);
            // Behind the developer tools, down to the bottom.
            if side > 0 {
                g.panel(rect(w - side, height, side, h - height), 0, PANEL);
            }
        }
    }
    EndPaint(hwnd(), &ps);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enlarges_the_photo() {
        let mut photo = vec![0x204060u32; PHOTO_W * PHOTO_H];
        for line in photo.chunks_mut(PHOTO_W) {
            line[PHOTO_W / 2..].fill(0xe0c0a0);
        }
        // Wide, high, larger than the screen on every side, and hardly more than one line.
        for (w, h) in [(1920, 946), (1700, 1500), (5120, 1300), (1672, 941), (2000, 1), (1900, 3)] {
            let (cw, ch) = (w.max(h * 1672 / 941), h.max(w * 941 / 1672));
            let place = ((w - cw) / 2 - 2, (h - ch) / 2 - 2, cw + 4, ch + 4);
            let out = enlarge(&photo, place, w as usize, h as usize);
            assert_eq!(out.len(), (w * h) as usize);
            for line in out.chunks(w as usize) {
                assert_eq!((line[0], line[w as usize - 1]), (0x204060, 0xe0c0a0), "{w} x {h}");
            }
        }
    }
    #[test]
    fn keeps_the_photo_in_its_own_size() {
        let photo: Vec<u32> = (0..PHOTO_W * PHOTO_H).map(|i| (i as u32).wrapping_mul(2654435761) >> 8).collect();
        assert!(enlarge(&photo, (0, 0, PHOTO_W as i32, PHOTO_H as i32), PHOTO_W, PHOTO_H) == photo);
    }
}
