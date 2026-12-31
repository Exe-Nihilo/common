//! A picture to draw on: rounded boxes, text and icons, all with
//! transparency. Uses GDI+, which is part of Windows.

use crate::{
    lens::{Behind, Lens, Look},
    win::{self, *},
};
use std::{cell::RefCell, collections::HashMap, ptr::null_mut, time::SystemTime};
use theme::Rgb;

type P = isize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RectF(f32, f32, f32, f32);
#[repr(C)]
struct PointF(f32, f32);
#[repr(C)]
struct Startup(u32, usize, i32, i32);

#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(t: *mut usize, i: *const Startup, o: Ptr) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, bits: *mut u32, out: *mut P) -> i32;
    fn GdipGetImageGraphicsContext(b: P, out: *mut P) -> i32;
    fn GdipDisposeImage(b: P) -> i32;
    fn GdipDeleteGraphics(g: P) -> i32;
    fn GdipSetSmoothingMode(g: P, m: i32) -> i32;
    fn GdipSetPixelOffsetMode(g: P, m: i32) -> i32;
    fn GdipSetTextRenderingHint(g: P, m: i32) -> i32;
    fn GdipSetClipRectI(g: P, x: i32, y: i32, w: i32, h: i32, mode: i32) -> i32;
    fn GdipResetClip(g: P) -> i32;
    fn GdipCreateBitmapFromFile(file: *const u16, out: *mut P) -> i32;
    fn GdipCreateBitmapFromStream(s: *mut std::ffi::c_void, out: *mut P) -> i32;
    fn GdipGetImageWidth(b: P, w: *mut u32) -> i32;
    fn GdipGetImageHeight(b: P, h: *mut u32) -> i32;
    fn GdipSetInterpolationMode(g: P, m: i32) -> i32;
    fn GdipDrawImageRectRectI(g: P, i: P, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, unit: i32, a: P, cb: P, d: P) -> i32;
    fn GdipFlush(g: P, i: i32) -> i32;
    fn GdipTranslateWorldTransform(g: P, x: f32, y: f32, order: i32) -> i32;
    fn GdipRotateWorldTransform(g: P, angle: f32, order: i32) -> i32;
    fn GdipResetWorldTransform(g: P) -> i32;
    fn GdipCreatePath(m: i32, out: *mut P) -> i32;
    fn GdipDeletePath(p: P) -> i32;
    fn GdipAddPathArc(p: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathRectangle(p: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipAddPathLine(p: P, x: f32, y: f32, to_x: f32, to_y: f32) -> i32;
    fn GdipClosePathFigure(p: P) -> i32;
    fn GdipCreateSolidFill(c: u32, out: *mut P) -> i32;
    fn GdipCreateLineBrush(from: *const PointF, to: *const PointF, a: u32, b: u32, wrap: i32, out: *mut P) -> i32;
    fn GdipDeleteBrush(b: P) -> i32;
    fn GdipFillPath(g: P, b: P, p: P) -> i32;
    fn GdipCreatePen1(c: u32, w: f32, unit: i32, out: *mut P) -> i32;
    fn GdipDeletePen(p: P) -> i32;
    fn GdipDrawPath(g: P, pen: P, p: P) -> i32;
    fn GdipCreateFontFamilyFromName(n: *const u16, coll: P, out: *mut P) -> i32;
    fn GdipCreateFont(f: P, size: f32, style: i32, unit: i32, out: *mut P) -> i32;
    fn GdipCreateStringFormat(flags: i32, lang: u16, out: *mut P) -> i32;
    fn GdipSetStringFormatAlign(f: P, a: i32) -> i32;
    fn GdipSetStringFormatLineAlign(f: P, a: i32) -> i32;
    fn GdipSetStringFormatTrimming(f: P, t: i32) -> i32;
    fn GdipStringFormatGetGenericTypographic(out: *mut P) -> i32;
    fn GdipGetFontHeight(font: P, g: P, out: *mut f32) -> i32;
    fn GdipDrawString(g: P, s: *const u16, n: i32, font: P, r: *const RectF, f: P, b: P) -> i32;
    fn GdipMeasureString(g: P, s: *const u16, n: i32, font: P, r: *const RectF, f: P, out: *mut RectF, chars: *mut i32, lines: *mut i32) -> i32;
}

/// Windows' own symbol font.
pub const GLYPHS: &str = "Segoe Fluent Icons";

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

thread_local! {
    /// Fonts by name and size, and the three text alignments.
    static FONTS: RefCell<HashMap<(String, u32, i32), P>> = RefCell::default();
    static FORMATS: [P; 3] = std::array::from_fn(|i| {
        let mut f = 0;
        // SAFETY: created once per thread and never freed. No wrapping,
        // centred vertically, "..." when too long.
        unsafe {
            GdipCreateStringFormat(0x1000, 0, &mut f);
            GdipSetStringFormatAlign(f, i as i32);
            GdipSetStringFormatLineAlign(f, 1);
            GdipSetStringFormatTrimming(f, 3);
        }
        f
    });
}

pub fn start() {
    let mut token = 0;
    // SAFETY: called once before any drawing.
    unsafe { GdiplusStartup(&mut token, &Startup(1, 0, 0, 0), null_mut()) };
}

fn font(name: &str, size: f32) -> P {
    styled(name, size, 0)
}
/// Style: 1 = bold, 2 = italic.
fn styled(name: &str, size: f32, style: i32) -> P {
    let key = (name.to_owned(), (size * 4.0) as u32, style);
    FONTS.with_borrow_mut(|m| {
        *m.entry(key).or_insert_with(|| {
            let (mut family, mut f) = (0, 0);
            // SAFETY: handles are kept for the life of the program.
            unsafe {
                for n in [name, "Segoe MDL2 Assets", "Consolas"] {
                    // Only the symbol font may fall back to the symbol font.
                    if n == "Segoe MDL2 Assets" && name != GLYPHS {
                        continue;
                    }
                    if GdipCreateFontFamilyFromName(wide(n).as_ptr(), 0, &mut family) == 0 {
                        break;
                    }
                }
                if GdipCreateFont(family, size, style, 2, &mut f) != 0 {
                    GdipCreateFont(family, size, 0, 2, &mut f);
                }
            }
            f
        })
    })
}

fn argb(c: Rgb, a: f32) -> u32 {
    u32::from_be_bytes([(a.clamp(0.0, 1.0) * 255.0) as u8, c.0, c.1, c.2])
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    dc: H,
    dib: H,
    old: H,
    bits: *mut u32,
    bmp: P,
    g: P,
    clip: Rect,
    /// Glass under the drawing, and where the two are put together.
    lens: Option<Lens>,
    stage: Option<Box<Canvas>>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let mut c = Self { w, h, dc: 0, dib: 0, old: 0, bits: null_mut(), bmp: 0, g: 0, clip: Rect::new(0, 0, w, h), lens: None, stage: None };
        // SAFETY: GDI+ draws straight into the bitmap's memory, which lives as
        // long as the canvas. 0xE200B = premultiplied BGRA.
        unsafe {
            c.dc = CreateCompatibleDC(0);
            c.dib = CreateDIBSection(c.dc, &BitmapInfo::rgba(w, h), 0, &mut c.bits, 0, 0);
            assert!(!c.bits.is_null(), "out of memory for a {w}x{h} window");
            c.old = SelectObject(c.dc, c.dib);
            GdipCreateBitmapFromScan0(w, h, w * 4, 0xE200B, c.bits, &mut c.bmp);
            GdipGetImageGraphicsContext(c.bmp, &mut c.g);
            GdipSetSmoothingMode(c.g, 4);
            GdipSetPixelOffsetMode(c.g, 4);
            GdipSetTextRenderingHint(c.g, 3);
        }
        c
    }

    pub fn px(&mut self) -> &mut [u32] {
        // SAFETY: the bitmap has exactly w*h pixels; flush finishes pending drawing.
        unsafe {
            GdipFlush(self.g, 1);
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }
    /// Limits drawing to `r` until called again with None.
    pub fn clip(&mut self, r: Option<Rect>) {
        self.clip = r.unwrap_or(Rect::new(0, 0, self.w, self.h));
        // SAFETY: our own graphics object.
        unsafe {
            match r {
                Some(r) => GdipSetClipRectI(self.g, r.l, r.t, r.w().max(0), r.h().max(0), 0),
                None => GdipResetClip(self.g),
            };
        }
    }
    pub fn clear(&mut self) {
        self.px().fill(0);
    }

    fn shape(&self, r: Rect, radius: f32, inset: f32, f: impl FnOnce(P)) {
        let (x, y) = (r.l as f32 + inset, r.t as f32 + inset);
        let (w, h) = (r.w() as f32 - inset * 2.0, r.h() as f32 - inset * 2.0);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let d = ((radius - inset).max(0.0) * 2.0).min(w).min(h);
        let mut p = 0;
        // SAFETY: the path is deleted after use.
        unsafe {
            GdipCreatePath(0, &mut p);
            if d < 1.0 {
                GdipAddPathRectangle(p, x, y, w, h);
            } else {
                GdipAddPathArc(p, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(p, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(p, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(p);
            }
            f(p);
            GdipDeletePath(p);
        }
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Rgb, a: f32) {
        self.shape(r, radius, 0.0, |p| {
            let mut b = 0;
            // SAFETY: the brush is deleted after use.
            unsafe {
                GdipCreateSolidFill(argb(c, a), &mut b);
                GdipFillPath(self.g, b, p);
                GdipDeleteBrush(b);
            }
        });
    }

    /// The outline of a tab, open at the bottom.
    fn tab(&self, r: Rect, radius: f32, foot: f32, inset: f32, f: impl FnOnce(P)) {
        let (l, t, right, b) = (r.l as f32 + inset, r.t as f32 + inset, r.r as f32 - inset, r.b as f32 - inset);
        let (d, e) = (radius.min((right - l) / 2.0).min(b - t - foot).max(0.5) * 2.0, foot * 2.0);
        if right - l < 2.0 || b - t < 2.0 {
            return;
        }
        let mut p = 0;
        // SAFETY: the path is deleted after use.
        unsafe {
            GdipCreatePath(0, &mut p);
            if foot > 0.0 {
                GdipAddPathArc(p, l - e, b - e, e, e, 90.0, -90.0);
            } else {
                GdipAddPathLine(p, l, b, l, b - 1.0);
            }
            GdipAddPathArc(p, l, t, d, d, 180.0, 90.0);
            GdipAddPathArc(p, right - d, t, d, d, 270.0, 90.0);
            if foot > 0.0 {
                GdipAddPathArc(p, right, b - e, e, e, 180.0, -90.0);
            } else {
                GdipAddPathLine(p, right, b - 1.0, right, b);
            }
            f(p);
            GdipDeletePath(p);
        }
    }

    /// Drawn fully inside `r`.
    pub fn stroke(&self, r: Rect, radius: f32, width: f32, c: Rgb) {
        if width <= 0.0 {
            return;
        }
        self.shape(r, radius, width / 2.0, |p| {
            let mut pen = 0;
            // SAFETY: the pen is deleted after use.
            unsafe {
                GdipCreatePen1(argb(c, 1.0), width, 2, &mut pen);
                GdipDrawPath(self.g, pen, p);
                GdipDeletePen(pen);
            }
        });
    }

    /// The edge of a pane of glass, on whatever is drawn there already.
    pub fn lit(&mut self, r: Rect, radius: f32, scale: f32, edge: Rgb) {
        let (w, h) = (self.w, self.h);
        let radius = radius.min(r.w() as f32 / 2.0).min(r.h() as f32 / 2.0).max(0.0);
        let light = theme::Theme::edge_color(edge);
        let near = radius.max(3.0 * scale) as i32 + 1;
        let px = self.px();
        for y in r.t.max(0)..r.b.min(h) {
            let whole = y < r.t + near || y >= r.b - near;
            let mut x = r.l.max(0);
            while x < r.r.min(w) {
                if !whole && x == r.l + near {
                    // Nothing to do between the left and the right edge.
                    x = x.max(r.r - near);
                }
                let deep = crate::lens::inside(r, radius, x, y);
                let a = crate::lens::shine(r, scale, x, y, deep) * (deep + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let to = &mut px[(y * w + x) as usize];
                    let mut c = to.to_le_bytes();
                    for (c, l) in c.iter_mut().zip([light.2, light.1, light.0, 255]) {
                        *c = (*c as f32 + (l as f32 - *c as f32) * a) as u8;
                    }
                    *to = u32::from_le_bytes(c);
                }
                x += 1;
            }
        }
    }

    pub fn text(&self, r: Rect, align: Align, name: &str, size: f32, c: Rgb, s: &str) {
        let s: Vec<u16> = s.encode_utf16().collect();
        let area = RectF(r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
        let mut b = 0;
        // SAFETY: the string length is passed along; the brush is deleted.
        unsafe {
            GdipCreateSolidFill(argb(c, 1.0), &mut b);
            GdipDrawString(self.g, s.as_ptr(), s.len() as i32, font(name, size), &area, FORMATS.with(|f| f[align as usize]), b);
            GdipDeleteBrush(b);
        }
    }

    /// Text that runs from top to bottom, turned a quarter to the right.
    pub fn text_down(&self, r: Rect, align: Align, name: &str, size: f32, c: Rgb, s: &str) {
        // SAFETY: our own graphics object, put back afterwards.
        unsafe {
            GdipTranslateWorldTransform(self.g, r.r as f32, r.t as f32, 0);
            GdipRotateWorldTransform(self.g, 90.0, 0);
            self.text(Rect::new(0, 0, r.h(), r.w()), align, name, size, c, s);
            GdipResetWorldTransform(self.g);
        }
    }

    pub fn measure(&self, name: &str, size: f32, s: &str) -> i32 {
        let s: Vec<u16> = s.encode_utf16().collect();
        let (mut out, mut a, mut b) = (RectF::default(), 0, 0);
        // SAFETY: all outputs are live locals.
        unsafe { GdipMeasureString(self.g, s.as_ptr(), s.len() as i32, font(name, size), &RectF(0.0, 0.0, 10000.0, 1000.0), FORMATS.with(|f| f[0]), &mut out, &mut a, &mut b) };
        out.2.ceil() as i32
    }

    /// Exact width and height of a line of text, without the space GDI+ adds.
    pub fn exact(&self, name: &str, size: f32, style: i32, s: &str) -> (f32, f32) {
        let s: Vec<u16> = s.encode_utf16().collect();
        let (mut out, mut a, mut b, mut f, mut h) = (RectF::default(), 0, 0, 0, 0.0);
        // SAFETY: all outputs are live locals; the format belongs to GDI+.
        unsafe {
            GdipStringFormatGetGenericTypographic(&mut f);
            GdipMeasureString(self.g, s.as_ptr(), s.len() as i32, styled(name, size, style), &RectF(0.0, 0.0, 10000.0, 1000.0), f, &mut out, &mut a, &mut b);
            GdipGetFontHeight(styled(name, size, style), self.g, &mut h);
        }
        (out.2, h)
    }

    /// How much of each pixel a piece of text covers, for text on a grid.
    pub fn mask(name: &str, size: f32, style: i32, s: &str, at: (f32, f32), w: i32, h: i32) -> Vec<u8> {
        let mut c = Self::new(w, h);
        let s: Vec<u16> = s.encode_utf16().collect();
        let (mut b, mut f) = (0, 0);
        // SAFETY: the string length is passed along; the brush is deleted.
        unsafe {
            GdipStringFormatGetGenericTypographic(&mut f);
            GdipCreateSolidFill(0xFFFF_FFFF, &mut b);
            GdipDrawString(c.g, s.as_ptr(), s.len() as i32, styled(name, size, style), &RectF(at.0, at.1, 10000.0, 1000.0), f, b);
            GdipDeleteBrush(b);
        }
        c.px().iter().map(|p| (p >> 24) as u8).collect()
    }

    pub fn image(&mut self, x: i32, y: i32, i: &Image, alpha: f32) {
        let (w, h, clip) = (self.w, self.h, self.clip);
        let px = self.px();
        for iy in 0..i.h {
            for ix in 0..i.w {
                let (dx, dy) = (x + ix, y + iy);
                if dx < 0 || dy < 0 || dx >= w || dy >= h || !clip.has(dx, dy) {
                    continue;
                }
                let [r, g, b, a] = i.px[(iy * i.w + ix) as usize];
                let a = (a as f32 * alpha) as u32;
                let to = &mut px[(dy * w + dx) as usize];
                let [tb, tg, tr, ta] = to.to_le_bytes();
                let over = |s: u8, d: u8| ((s as u32 * a + d as u32 * (255 - a)) / 255) as u8;
                let ra = (a + ta as u32 * (255 - a) / 255) as u8;
                *to = u32::from_le_bytes([over(b, tb), over(g, tg), over(r, tr), ra]);
            }
        }
    }

    /// Puts glass under the drawing, or takes it away.
    pub fn glass(&mut self, look: Option<Look>) {
        if self.lens.as_ref().map(|l| &l.look) != look.as_ref() {
            self.lens = look.map(|l| Lens::new(l, self.w, self.h));
        }
    }
    /// New background for the glass. False when it's for another size.
    pub fn behind(&mut self, b: &Behind) -> bool {
        let Some(l) = self.lens.as_mut().filter(|_| (b.rect.w(), b.rect.h()) == (self.w, self.h)) else { return false };
        l.over(&b.px);
        self.show(b.window);
        true
    }

    pub fn show(&mut self, w: H) {
        self.px();
        if let Some(l) = &mut self.lens {
            if !l.ready {
                let at = window_rect(w);
                if let Some(px) = crate::magnify::behind(w, Rect::new(at.l, at.t, self.w, self.h)) {
                    l.over(&px);
                }
            }
            let stage = self.stage.get_or_insert_with(|| Box::new(Canvas::new(self.w, self.h)));
            // SAFETY: both bitmaps have w*h pixels, and nothing draws now.
            let (top, to) = unsafe { (std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize), stage.px()) };
            for ((t, g), o) in top.iter().zip(&l.out).zip(to) {
                *o = match t >> 24 {
                    0 => *g,
                    255 => *t,
                    a => {
                        // Two colour channels at a time; both are premultiplied.
                        let keep = 256 - a;
                        t + ((g & 0x00FF_00FF) * keep >> 8 & 0x00FF_00FF) + ((g >> 8 & 0x00FF_00FF) * keep & 0xFF00_FF00)
                    }
                };
            }
            return stage.show(w);
        }
        // SAFETY: copies our bitmap, transparency included, to our window.
        unsafe {
            let dc = GetDC(w);
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, 0x00CC_0020);
            ReleaseDC(w, dc);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: everything here was created in `new`, freed users-first.
        unsafe {
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.bmp);
            SelectObject(self.dc, self.old);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}

/// Shrinks or grows by averaging, so small icons stay smooth.
pub fn resize(i: &Image, size: i32) -> Image {
    if i.w == size && i.h == size {
        return i.clone();
    }
    let mut px = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let range = |v: i32, n: i32| {
                let a = v * n / size;
                (a, ((v + 1) * n).div_ceil_(size).max(a + 1).min(n))
            };
            let ((x0, x1), (y0, y1)) = (range(x, i.w), range(y, i.h));
            let (mut sum, mut n) = ([0u32; 4], 0);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = i.px[(sy * i.w + sx) as usize];
                    for c in 0..3 {
                        sum[c] += p[c] as u32 * p[3] as u32;
                    }
                    sum[3] += p[3] as u32;
                    n += 1;
                }
            }
            let c = |k: usize| sum[k].checked_div(sum[3]).unwrap_or(0) as u8;
            px.push([c(0), c(1), c(2), (sum[3] / n) as u8]);
        }
    }
    Image { w: size, h: size, px }
}

/// A whole picture file, in its own size: width, height and the pixels from the
/// top, each as blue, green, red and how solid it is.
pub fn picture_file(file: &std::path::Path) -> Option<(i32, i32, Vec<u32>)> {
    let name = wide(&file.to_string_lossy());
    let (mut b, mut out, mut g, mut w, mut h) = (0, 0, 0, 0u32, 0u32);
    // SAFETY: as in `picture`. 5 = every pixel as it is.
    unsafe {
        if GdipCreateBitmapFromFile(name.as_ptr(), &mut b) != 0 || b == 0 {
            return None;
        }
        GdipGetImageWidth(b, &mut w);
        GdipGetImageHeight(b, &mut h);
        let (w, h) = (w as i32, h as i32);
        let mut px = vec![0u32; w as usize * h as usize];
        let mut ok = !px.is_empty() && GdipCreateBitmapFromScan0(w, h, w * 4, 0x26200A, px.as_mut_ptr(), &mut out) == 0;
        if ok {
            GdipGetImageGraphicsContext(out, &mut g);
            GdipSetInterpolationMode(g, 5);
            GdipSetPixelOffsetMode(g, 4);
            ok = GdipDrawImageRectRectI(g, b, 0, 0, w, h, 0, 0, w, h, 2, 0, 0, 0) == 0;
            GdipFlush(g, 1);
            GdipDeleteGraphics(g);
            GdipDisposeImage(out);
        }
        GdipDisposeImage(b);
        ok.then_some((w, h, px))
    }
}

/// A picture file made small enough for this much room, in its own shape.
pub fn picture_fit(file: &std::path::Path, wide_: i32, high: i32) -> Option<Image> {
    let (w, h, px) = picture_file(file)?;
    let by = (wide_ as f32 / w as f32).min(high as f32 / h as f32).min(1.0);
    let (nw, nh) = (((w as f32 * by) as i32).max(1), ((h as f32 * by) as i32).max(1));
    let mut out = Vec::with_capacity((nw * nh) as usize);
    for y in 0..nh {
        let (t, b) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (l, r) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            // The average of all that ends up in this pixel.
            let mut sum = [0u32; 5];
            for yy in t..b {
                for p in &px[(yy * w + l) as usize..(yy * w + r) as usize] {
                    let [b, g, r, a] = p.to_le_bytes().map(u32::from);
                    for (s, v) in sum.iter_mut().zip([r * a / 255, g * a / 255, b * a / 255, a, 1]) {
                        *s += v;
                    }
                }
            }
            let a = sum[3].max(1);
            out.push([(sum[0] * 255 / a).min(255) as u8, (sum[1] * 255 / a).min(255) as u8, (sum[2] * 255 / a).min(255) as u8, (sum[3] / sum[4]) as u8]);
        }
    }
    Some(Image { w: nw, h: nh, px: out })
}

/// Reads a picture file from a stream and cuts a square out of its middle.
pub fn picture(stream: *mut std::ffi::c_void, size: i32) -> Option<Image> {
    let (mut b, mut out, mut g) = (0, 0, 0);
    let mut px = vec![0u32; (size * size) as usize];
    // SAFETY: the pixels outlive the bitmap on top of them, and everything
    // made here is freed. 0x26200A = 32 bits with transparency, 7 = best
    // quality, 2 = pixels.
    unsafe {
        if GdipCreateBitmapFromStream(stream, &mut b) != 0 || b == 0 {
            return None;
        }
        let (mut w, mut h) = (0u32, 0u32);
        GdipGetImageWidth(b, &mut w);
        GdipGetImageHeight(b, &mut h);
        let side = w.min(h) as i32;
        let mut ok = side > 0 && GdipCreateBitmapFromScan0(size, size, size * 4, 0x26200A, px.as_mut_ptr(), &mut out) == 0;
        if ok {
            GdipGetImageGraphicsContext(out, &mut g);
            GdipSetInterpolationMode(g, 7);
            GdipSetPixelOffsetMode(g, 4);
            ok = GdipDrawImageRectRectI(g, b, 0, 0, size, size, (w as i32 - side) / 2, (h as i32 - side) / 2, side, side, 2, 0, 0, 0) == 0;
            GdipFlush(g, 1);
            GdipDeleteGraphics(g);
            GdipDisposeImage(out);
        }
        GdipDisposeImage(b);
        ok.then(|| Image {
            w: size,
            h: size,
            px: px.iter().map(|p| {
                let [b, g, r, a] = p.to_le_bytes();
                [r, g, b, a]
            }).collect(),
        })
    }
}

/// Rounds off the corners of a picture.
pub fn rounded(mut i: Image, radius: f32) -> Image {
    for n in 0..i.px.len() as i32 {
        let (x, y) = ((n % i.w) as f32 + 0.5, (n / i.w) as f32 + 0.5);
        let (dx, dy) = ((radius - x).max(x - (i.w as f32 - radius)).max(0.0), (radius - y).max(y - (i.h as f32 - radius)).max(0.0));
        let keep = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
        let a = &mut i.px[n as usize][3];
        *a = (*a as f32 * keep) as u8;
    }
    i
}

trait DivCeil {

    fn div_ceil_(self, d: i32) -> i32;
}
impl DivCeil for i32 {
    fn div_ceil_(self, d: i32) -> i32 {
        (self + d - 1) / d
    }
}

/// The background and edge of everything that opens on top: menus, labels.
/// One place, so they all follow the theme in the same way as windows do.
pub fn panel(c: &mut Canvas, t: &theme::Theme, scale: f32, edge: Rgb) {
    let all = Rect::new(0, 0, c.w, c.h);
    let radius = (t.radius * scale).min(c.h as f32 / 2.0);
    if t.blur == theme::Blur::Glass {
        return c.glass(Some(look(t, scale, vec![all], radius, edge)));
    }
    c.glass(None);
    c.fill(all, radius, t.bg, t.opacity);
    c.stroke(all, radius, t.border * scale, edge);
}

/// A tab without what is on it. Returns the colour for its text. Draw the one in
/// front last, then `tab_line`. Codex draws its own from the same `theme::Tab`.
pub fn tab(c: &Canvas, t: &theme::Theme, scale: f32, r: Rect, on: bool, over: bool) -> Rgb {
    let look = t.tab(on as u8 as f32, over as u8 as f32);
    let px = |n: f32| (n * scale).round() as i32;
    let r = Rect { t: r.t + px(look.drop), ..r };
    let (radius, foot, thin) = (look.radius * scale, look.foot * scale, scale.round().max(1.0));
    // SAFETY: the brush and the pen are deleted after use. 3 = mirrored outside of
    // it, so rounding never puts the wrong colour on an edge.
    unsafe {
        let (mut b, mut pen) = (0, 0);
        GdipCreateLineBrush(&PointF(0.0, r.t as f32), &PointF(0.0, r.b as f32), argb(look.top.0, look.top.1), argb(look.bottom.0, look.bottom.1), 3, &mut b);
        c.tab(r, radius, foot, 0.0, |p| {
            GdipFillPath(c.g, b, p);
        });
        GdipDeleteBrush(b);
        GdipCreatePen1(argb(look.edge.0, look.edge.1), thin, 2, &mut pen);
        c.tab(r, radius, foot, thin / 2.0, |p| {
            GdipDrawPath(c.g, pen, p);
        });
        GdipDeletePen(pen);
    }
    look.text
}

/// The line that tabs stand on, from `l` to `r`, open under the one in front.
pub fn tab_line(c: &Canvas, t: &theme::Theme, scale: f32, l: i32, r: i32, front: Rect) {
    let (color, a) = t.tab_line();
    let (foot, thin) = ((t.tab(1.0, 0.0).foot * scale) as i32, scale.round().max(1.0) as i32);
    for (l, r) in [(l, front.l - foot), (front.r + foot, r)] {
        c.fill(Rect { l, t: front.b - thin, r, b: front.b }, 0.0, color, a);
    }
}

/// Close, maximise and minimise at the right end of a window's top strip, in that
/// order. `mid` is the middle of what else is in the strip. Maximised they fill the
/// corner of the screen, so the mouse can't miss them; in a window they are small.
/// Returns where each one can be clicked. Codex draws its own the same way.
pub fn window_buttons(c: &Canvas, t: &theme::Theme, scale: f32, strip: Rect, mid: i32, whole: bool, hot: Option<usize>) -> [Rect; 3] {
    let px = |n: f32| (n * scale).round() as i32;
    let (wide, end) = if whole { (px(46.0), strip.r) } else { (px(30.0), strip.r - px(6.0)) };
    [0, 1, 2].map(|i| {
        let r = Rect { l: end - wide * (i as i32 + 1), r: end - wide * i as i32, ..strip };
        let (w, h) = (px(28.0), px(26.0).min(strip.h()));
        let small = Rect::new(r.l + (wide - w) / 2, mid - h / 2, w, h);
        let (seen, radius) = if whole { (r, 0.0) } else { (small, (t.radius * 0.5).min(8.0) * scale) };
        let hot = hot == Some(i);
        if hot {
            let (color, a) = if i == 0 { (t.ansi[1], 1.0) } else { t.hover() };
            c.fill(seen, radius, color, a);
        }
        let glyph = ["\u{E8BB}", if whole { "\u{E923}" } else { "\u{E922}" }, "\u{E921}"][i];
        c.text(seen, Align::Center, GLYPHS, 10.0 * scale, if hot && i == 0 { t.bg } else { t.fg }, glyph);
        r
    })
}

pub fn look(t: &theme::Theme, scale: f32, boxes: Vec<Rect>, radius: f32, edge: Rgb) -> Look {
    Look { boxes, radius, scale, tint: t.bg, amount: t.cover(), lit: t.border > 0.0, edge }
}

/// Brightness is stretched to use the whole range of brightness (so nearly black
/// icons stay visible), then coloured by the theme.
pub fn themed(i: &Image, t: &theme::Theme) -> Image {
    use theme::IconStyle::*;
    if matches!(t.icon_style, Own | OwnLines) {
        let mut one = t.clone();
        (one.icon_tint, one.icon_style) = (t.own_tint(main_color(i)), Accent);
        return themed(i, &one);
    }
    let luma = |p: &[u8; 4]| Rgb(p[0], p[1], p[2]).luma();
    let (mut lo, mut hi) = (1f32, 0f32);
    for l in i.px.iter().filter(|p| p[3] > 100).map(luma) {
        (lo, hi) = (lo.min(l), hi.max(l));
    }
    let flat = hi - lo < 0.12;
    if t.icon_style == theme::IconStyle::Original {
        return i.clone();
    }
    let px = i.px.iter().map(|p| {
        let l = luma(p);
        let l = if flat { 0.75 } else { 0.12 + (l - lo) / (hi - lo) * 0.88 };
        let c = t.icon(Rgb(p[0], p[1], p[2]), l);
        [c.0, c.1, c.2, p[3]]
    });
    Image { w: i.w, h: i.h, px: px.collect() }
}

fn color(p: &[u8; 4]) -> Rgb {
    Rgb(p[0], p[1], p[2])
}

/// The colour an icon is known by: the average of its most common hue.
fn main_color(i: &Image) -> Option<Rgb> {
    let mut hues = [[0f32; 4]; 12];
    let mut grey = [0f32; 4];
    for p in i.px.iter().filter(|p| p[3] > 128) {
        let (hue, sat) = color(p).hue();
        let (to, much) = if sat < 0.2 { (&mut grey, 1.0) } else { (&mut hues[(hue / 30.0) as usize % 12], sat) };
        for (a, b) in to.iter_mut().zip([p[0] as f32, p[1] as f32, p[2] as f32, 1.0]) {
            *a += b * much;
        }
    }
    let most = hues.iter().max_by(|a, b| a[3].total_cmp(&b[3])).filter(|h| h[3] * 12.0 > grey[3]).unwrap_or(&grey);
    (most[3] > 0.0).then(|| Rgb((most[0] / most[3]) as u8, (most[1] / most[3]) as u8, (most[2] / most[3]) as u8))
}

/// Takes the white out of an icon, so that what is behind shows there. One that
/// is mostly white, such as a white symbol, stays as it is: little would be left.
pub fn without_white(i: &Image) -> Image {
    let low = |p: &[u8; 4]| p[0].min(p[1]).min(p[2]) as f32 / 255.0;
    let (mut before, mut after) = (0f32, 0f32);
    let mut out = i.clone();
    for (n, p) in i.px.iter().enumerate().filter(|p| p.1[3] > 0) {
        // Any colour there is lowers one of the three.
        let mut white = ((low(p) - 0.75) / 0.15).clamp(0.0, 1.0);
        if white < 1.0 && low(p) > 0.15 {
            // Beside white this may be a soft edge: part white, part the colour
            // next to it. Only that colour stays, as much as there is of it.
            let (x, y) = (n as i32 % i.w, n as i32 / i.w);
            let near = (-2..=2).flat_map(|b| (-2..=2).map(move |a| (x + a, y + b))).filter(|(a, b)| (0..i.w).contains(a) && (0..i.h).contains(b)).map(|(a, b)| &i.px[(b * i.w + a) as usize]).filter(|q| q[3] > 200);
            let (mut snow, mut rest) = (false, p);
            for q in near {
                snow |= low(q) > 0.9;
                if low(q) < low(rest) {
                    rest = q;
                }
            }
            if snow {
                let (mut on, mut all) = (0f32, 0f32);
                for k in 0..3 {
                    let to = 255.0 - rest[k] as f32;
                    on += (p[k] as f32 - rest[k] as f32) * to;
                    all += to * to;
                }
                let part = (on / all.max(1.0)).clamp(0.0, 1.0);
                if part > 0.04 {
                    white = part;
                    out.px[n] = [rest[0], rest[1], rest[2], p[3]];
                }
            }
        }
        out.px[n][3] = (p[3] as f32 * (1.0 - white)).round() as u8;
        before += p[3] as f32;
        after += out.px[n][3] as f32;
    }
    if after < before * 0.25 { i.clone() } else { out }
}

/// Dark and without colour: hardly to be seen on a dark bar.
fn faint(i: &Image) -> bool {
    let (mut all, mut seen) = (0, 0);
    for p in i.px.iter().filter(|p| p[3] > 128) {
        all += 1;
        seen += (color(p).luma() > 0.3 || (color(p).hue().1 > 0.3 && color(p).luma() > 0.1)) as i32;
    }
    seen * 4 < all
}

/// Only the logo of an icon, as what it covers: without the plain plate behind
/// it, or with its details cut out. Fills the whole size.
pub fn logo(i: &Image) -> Image {
    let bounds = |i: &Image, least: u8| {
        let hit = |x: i32, y: i32| i.px[(y * i.w + x) as usize][3] > least;
        let on = |n: i32, across: i32, f: &dyn Fn(i32, i32) -> bool| (0..across).any(|k| f(n, k));
        let (l, r) = ((0..i.w).find(|x| on(*x, i.h, &|x, y| hit(x, y)))?, (0..i.w).rfind(|x| on(*x, i.h, &|x, y| hit(x, y)))?);
        let (t, b) = ((0..i.h).find(|y| on(*y, i.w, &|y, x| hit(x, y)))?, (0..i.h).rfind(|y| on(*y, i.w, &|y, x| hit(x, y)))?);
        Some(Rect { l, t, r: r + 1, b: b + 1 })
    };
    let mut o = i.clone();
    let Some(r) = bounds(i, 60) else { return o };
    let at = |x: i32, y: i32| &i.px[(y * i.w + x) as usize];
    let far = |a: Rgb, b: Rgb| [(a.0, b.0), (a.1, b.1), (a.2, b.2)].iter().map(|c| (c.0 as f32 - c.1 as f32).powi(2)).sum::<f32>().sqrt() / 441.7;
    // A plate looks the same upside down and is a full square or circle.
    let (mut full, mut uneven, mut round) = (0, 0, 0);
    for y in r.t..r.b {
        for x in r.l..r.r {
            let on = at(x, y)[3] > 128;
            let (dx, dy) = ((x * 2 + 1 - r.l - r.r) as f32 / r.w() as f32, (y * 2 + 1 - r.t - r.b) as f32 / r.h() as f32);
            full += on as i32;
            uneven += (on != (at(x, r.t + r.b - 1 - y)[3] > 128)) as i32;
            round += (on != (dx * dx + dy * dy < 1.0)) as i32;
        }
    }
    let area = r.w() * r.h();
    let plate = uneven * 40 < area && (full * 100 > area * 88 || round * 25 < area);
    // The most common colour near its edge is that of the plate.
    let ring: Vec<Rgb> = (0..64)
        .map(|k| (k as f32 / 64.0 * std::f32::consts::TAU).sin_cos())
        .map(|(s, c)| at(((r.l + r.r) as f32 / 2.0 + c * r.w() as f32 * 0.43) as i32, ((r.t + r.b) as f32 / 2.0 + s * r.h() as f32 * 0.43) as i32))
        .filter(|p| p[3] > 200)
        .map(color)
        .collect();
    let like = |c: Rgb| ring.iter().filter(|d| far(c, **d) < 0.15).count();
    let back = ring.iter().copied().max_by_key(|c| like(*c)).filter(|c| plate && like(*c) > 32);
    // How much each pixel belongs to the logo, whatever the scale.
    let mut v: Vec<f32> = i.px.iter().map(|p| back.map_or(color(p).luma(), |b| far(color(p), b))).collect();
    let solid: Vec<f32> = v.iter().zip(&i.px).filter(|p| p.1[3] > 128).map(|p| *p.0).collect();
    let (lo, hi) = solid.iter().fold((1f32, 0f32), |a, l| (a.0.min(*l), a.1.max(*l)));
    if hi - lo > if back.is_some() { 0.08 } else { 0.3 } {
        // The best place to split them in two (Otsu's method), halfway between both.
        let mut bins = [0f32; 64];
        for l in &solid {
            bins[((l - lo) / (hi - lo) * 63.0) as usize] += 1.0;
        }
        let (n, sum) = (solid.len() as f32, bins.iter().enumerate().map(|(k, b)| k as f32 * b).sum::<f32>());
        let (mut below, mut total, mut best) = (0f32, 0f32, (0f32, 32f32));
        for (k, b) in bins.iter().enumerate().take(63) {
            below += b;
            total += k as f32 * b;
            if below > 0.0 && below < n {
                let gap = total / below - (sum - total) / (n - below);
                best = if below * (n - below) * gap * gap > best.0 { (below * (n - below) * gap * gap, (total / below + (sum - total) / (n - below)) / 2.0) } else { best };
            }
        }
        let split = best.1 / 63.0;
        // Without a plate, the rarer side is the detail that is cut out.
        let flip = back.is_none() && solid.iter().filter(|l| (**l - lo) / (hi - lo) < split).count() * 2 > solid.len();
        for (l, p) in v.iter_mut().zip(&mut o.px) {
            let k = (((*l - lo) / (hi - lo) - split) / 0.16 + 0.5).clamp(0.0, 1.0);
            p[3] = (p[3] as f32 * if flip { 1.0 - k } else { k }) as u8;
        }
    }
    let Some(r) = bounds(&o, 110) else { return i.clone() };
    let side = r.w().max(r.h());
    let mut out = Image { w: side, h: side, px: vec![[255, 255, 255, 0]; (side * side) as usize] };
    for y in r.t..r.b {
        for x in r.l..r.r {
            let to = (y - r.t + (side - r.h()) / 2) * side + x - r.l + (side - r.w()) / 2;
            out.px[to as usize][3] = o.px[(y * i.w + x) as usize][3];
        }
    }
    out
}

/// One symbol of the icon font as a white picture.
fn glyph(g: &str, size: i32) -> Image {
    let mut c = Canvas::new(size, size);
    c.text(Rect::new(-size, -size, size * 3, size * 3), Align::Center, GLYPHS, size as f32, Rgb(255, 255, 255), g);
    Image { w: size, h: size, px: c.px().iter().map(|p| [255, 255, 255, (p >> 24) as u8]).collect() }
}

/// Where an icon comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    File(String),
    Window(H),
    Handle(H),
}

/// Tells one build of a program from the next.
type Stamp = Option<(SystemTime, u64)>;

/// Loaded icons, kept both as they are and in the theme's colours.
#[derive(Default)]
pub struct Icons {
    raw: HashMap<(Source, i32), Option<Image>>,
    done: HashMap<(Source, i32), Option<Image>>,
    /// Only the logos, for the line style.
    logos: HashMap<(Source, i32), Option<Image>>,
    /// The line icon of each app; None shows its logo.
    symbols: HashMap<Source, Option<&'static str>>,
    /// Colours of the apps on the bar, and those of the icons themselves.
    colors: HashMap<Source, Rgb>,
    own: HashMap<Source, Option<Rgb>>,
    /// Icons without their white parts, as they are otherwise.
    cuts: HashMap<(Source, i32), Option<Image>>,
    /// Whether white parts are see-through.
    pub cut: bool,
    /// The programs that icons came from, as they were then, and those that
    /// have changed since.
    files: HashMap<String, (Stamp, Stamp)>,
}

impl Icons {
    pub fn get(&mut self, s: &Source, size: i32, t: &theme::Theme) -> Option<&Image> {
        let key = (s.clone(), size);
        if !self.done.contains_key(&key) {
            self.watch(s);
            let raw = self.raw.entry(key.clone()).or_insert_with(|| {
                // Loaded larger and scaled down here, which looks cleaner.
                let big = (size * 2).max(48);
                Self::load(s, big).map(|i| resize(&i, size))
            });
            let done = if t.icon_style.lines() {
                let color = match self.colors.get(s) {
                    _ if t.icon_style == theme::IconStyle::Lines => t.fg,
                    _ if t.icon_style == theme::IconStyle::OwnLines => t.fg.mix(t.own_tint(raw.as_ref().and_then(main_color)), t.icon_strength),
                    Some(c) => t.fg.mix(*c, t.icon_strength),
                    None => t.fg.mix(t.app_colors(&[raw.as_ref().and_then(main_color)], 1)[0], t.icon_strength),
                };
                let drawn = match self.symbol(s) {
                    Some(g) => Some(glyph(g, size)),
                    None => self.logos.entry(key.clone()).or_insert_with(|| Self::load(s, 96).map(|i| resize(&logo(&i), size))).clone(),
                };
                drawn.map(|mut i| {
                    i.px.iter_mut().for_each(|p| *p = [color.0, color.1, color.2, p[3]]);
                    i
                })
            } else {
                let mut from = raw.as_ref();
                if self.cut {
                    // Cut while it's large, so the edges are fine.
                    let cut = self.cuts.entry(key.clone()).or_insert_with(|| Self::load(s, (size * 2).max(96)).map(|i| resize(&without_white(&i), size)));
                    from = cut.as_ref().filter(|i| t.icon_style != theme::IconStyle::Original || t.is_light() || !faint(i)).or(from);
                }
                from.map(|i| themed(i, t))
            };
            self.done.insert(key.clone(), done);
        }
        self.done.get(&key).and_then(|i| i.as_ref())
    }
    fn load(s: &Source, size: i32) -> Option<Image> {
        match s {
            Source::File(p) => win::file_icon(p, size),
            Source::Window(w) => win::window_icon(*w, 32),
            Source::Handle(i) => win::icon_image(*i, 32),
        }
    }
    /// The line icon that stands for an app, if there is one.
    pub fn symbol(&self, s: &Source) -> Option<&'static str> {
        self.symbols.get(s).copied().unwrap_or_else(|| match s {
            Source::File(p) => {
                let n = p.rsplit(['\\', '/']).next().unwrap_or(p);
                crate::symbols::find(n.rsplit_once('.').map_or(n, |n| n.0))
            }
            _ => None,
        })
    }
    /// The colour an icon has by itself.
    pub fn own_color(&mut self, s: &Source) -> Option<Rgb> {
        self.watch(s);
        *self.own.entry(s.clone()).or_insert_with(|| Self::load(s, 48).as_ref().and_then(main_color))
    }
    pub fn set_symbols(&mut self, s: HashMap<Source, Option<&'static str>>, c: HashMap<Source, Rgb>) {
        if self.symbols != s || self.colors != c {
            (self.symbols, self.colors) = (s, c);
            self.done.clear();
        }
    }
    pub fn recolor(&mut self) {
        self.done.clear();
    }
    pub fn forget(&mut self, s: &Source) {
        self.raw.retain(|k, _| k.0 != *s);
        self.logos.retain(|k, _| k.0 != *s);
        self.cuts.retain(|k, _| k.0 != *s);
        self.done.retain(|k, _| k.0 != *s);
        self.own.remove(s);
    }
    /// Remembers which build of a program an icon is from. Apps without a file
    /// and those on the network, which may be slow to answer, are left out.
    fn watch(&mut self, s: &Source) {
        if let Source::File(p) = s
            && p.get(1..3) == Some(":\\")
            && p.to_lowercase().ends_with(".exe")
            && !self.files.contains_key(p)
        {
            let now = stamp(p);
            self.files.insert(p.clone(), (now, now));
        }
    }
    /// Forgets the icons of programs that were replaced, and says whether there
    /// were any. Call every few seconds.
    pub fn renew(&mut self) -> bool {
        let mut new = vec![];
        for (p, (known, seen)) in &mut self.files {
            let now = stamp(p);
            // Gone or still being written, perhaps. The next look must agree.
            if now.is_some() && now != *known && now == *seen {
                *known = now;
                new.push(Source::File(p.clone()));
            }
            *seen = now;
        }
        new.iter().for_each(|s| self.forget(s));
        !new.is_empty()
    }
}

fn stamp(p: &str) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_program_shows_its_new_icon() {
        let d = std::env::temp_dir().join(format!("kit-icons-{}", std::process::id())).join("target").join("release");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("app.exe");
        let windows = std::path::PathBuf::from(std::env::var("WINDIR").unwrap());
        std::fs::copy(windows.join("explorer.exe"), &f).unwrap();
        let (mut icons, t, s) = (Icons::default(), theme::Theme::default(), Source::File(f.to_string_lossy().into()));
        let look = |i: &mut Icons| i.get(&s, 24, &t).map(|i| i.px.clone());
        let old = look(&mut icons);
        assert!(old.is_some());
        assert!(!icons.renew() && !icons.renew(), "nothing changed");
        std::fs::remove_file(&f).unwrap();
        assert!(!icons.renew() && !icons.renew(), "it may be back soon");
        assert!(look(&mut icons) == old, "and keeps its icon until then");
        std::fs::copy(windows.join("regedit.exe"), &f).unwrap();
        assert!(!icons.renew(), "perhaps still being written");
        assert!(icons.renew());
        let new = look(&mut icons);
        assert!(new.is_some() && new != old);
        assert!(!icons.renew(), "reported once");
        let _ = std::fs::remove_dir_all(d.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn the_tab_in_front_opens_into_the_page() {
        start();
        let mut t = theme::Theme::default();
        (t.blur, t.radius) = (theme::Blur::Glass, 12.0);
        let mut c = Canvas::new(140, 34);
        let front = Rect::new(20, 0, 100, 30);
        tab(&c, &t, 1.0, front, true, false);
        tab_line(&c, &t, 1.0, 0, 140, front);
        let a = |c: &mut Canvas, x: usize, y: usize| c.px()[y * 140 + x] >> 24;
        assert!(a(&mut c, 70, 0) > a(&mut c, 70, 5) && a(&mut c, 70, 5) > a(&mut c, 70, 20), "an edge, then it fades");
        assert!(a(&mut c, 70, 29) < 8, "no line under it");
        assert!(a(&mut c, 5, 29) > 30 && a(&mut c, 135, 29) > 30, "a line beside it");
        assert!(a(&mut c, 20, 0) < 20, "a round corner");
    }

    #[test]
    fn icons_become_shades_of_the_theme() {
        let t = theme::Theme::default();
        let i = Image { w: 4, h: 1, px: vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 60, 255], [9, 9, 9, 0]] };
        let o = themed(&i, &t);
        // Bright green ends up lightest, dark blue darkest, clear stays clear.
        let l = |p: [u8; 4]| Rgb(p[0], p[1], p[2]).luma();
        assert!(l(o.px[1]) > l(o.px[0]) && l(o.px[0]) > l(o.px[2]));
        assert_eq!(o.px[3][3], 0);
        let mut off = t.clone();
        off.icon_strength = 0.0;
        assert_eq!(themed(&i, &off).px[..3], i.px[..3]);
        // The icon's own colour: a red one stays red all over.
        let mut own = t.clone();
        own.icon_style = theme::IconStyle::Own;
        let red = themed(&Image { w: 3, h: 1, px: vec![[200, 20, 20, 255], [200, 20, 20, 255], [90, 90, 90, 255]] }, &own);
        assert!(red.px.iter().all(|p| p[0] > p[1] && p[0] > p[2]), "{:?}", red.px);
        // One flat colour, even black, must stay visible on the background.
        let black = themed(&Image { w: 1, h: 1, px: vec![[0, 0, 0, 255]] }, &t).px[0];
        assert!(l(black) - t.bg.luma() > 0.3);
    }

    #[test]
    fn white_becomes_see_through() {
        let (blue, white, grey) = ([30, 60, 220, 255], [255, 255, 255, 255], [120, 120, 120, 255]);
        let half = [142, 157, 237, 255];
        let o = without_white(&Image { w: 6, h: 1, px: vec![blue, blue, half, white, grey, blue] });
        assert_eq!((o.px[0], o.px[3][3], o.px[5]), (blue, 0, blue));
        assert!(o.px[2][..3] == blue[..3] && (120..136).contains(&o.px[2][3]), "an edge stays blue: {:?}", o.px[2]);
        let plain = Image { w: 2, h: 1, px: vec![blue, grey] };
        assert_eq!(without_white(&plain).px, plain.px);
        assert!(faint(&Image { w: 1, h: 1, px: vec![[40, 40, 40, 255]] }) && !faint(&plain));
        // A white symbol with a small coloured dot would be just the dot.
        let symbol = Image { w: 6, h: 1, px: vec![white, white, white, white, white, blue] };
        assert_eq!(without_white(&symbol).px, symbol.px);
    }

    #[test]
    fn logos_come_off_their_plate() {
        // A white bar on a blue square: only the bar is left, as wide as the picture.
        let mut i = Image { w: 40, h: 40, px: vec![[30, 60, 220, 255]; 1600] };
        (0..1600).filter(|n| (15..25).contains(&(n / 40)) && (10..30).contains(&(n % 40))).for_each(|n| i.px[n] = [255; 4]);
        let o = logo(&i);
        assert_eq!((o.w, o.h, o.px[10 * 20 + 10][3], o.px[3][3]), (20, 20, 255, 0));
        // One plain shape stays whole.
        let plain = Image { w: 8, h: 8, px: vec![[0, 0, 0, 255]; 64] };
        assert!(logo(&plain).px.iter().all(|p| p[3] == 255));
        assert_eq!(logo(&Image { w: 2, h: 2, px: vec![[0; 4]; 4] }).px[0][3], 0);
        assert_eq!(main_color(&i).map(|c| c.2 > c.0), Some(true));
    }

    #[test]
    fn drawing_and_real_icons_work() {
        unsafe { CoInitializeEx(null_mut(), 2) };
        start();
        let mut c = Canvas::new(64, 64);
        c.clear();
        c.fill(Rect::new(0, 0, 64, 64), 16.0, Rgb(255, 0, 0), 0.5);
        c.text(Rect::new(0, 0, 64, 64), Align::Center, "Consolas", 20.0, Rgb(255, 255, 255), "X");
        assert!(c.measure("Consolas", 20.0, "wide text") > c.measure("Consolas", 20.0, "i"));
        let px = c.px();
        assert_eq!(px[0], 0, "corner must be clear");
        assert_eq!(px[32 * 64 + 4] >> 24, 127, "half see-through");
        assert!(px.iter().any(|p| p & 0xFF > 200), "text is missing");
        let explorer = win::file_icon("C:\\Windows\\explorer.exe", 48).expect("explorer icon");
        assert_eq!((explorer.w, explorer.h), (48, 48));
        assert!(explorer.px.iter().any(|p| p[3] == 0) && explorer.px.iter().any(|p| p[3] == 255));
        assert_eq!(resize(&explorer, 20).px.len(), 400);
        assert!(win::start_apps().len() > 10);
    }
}
