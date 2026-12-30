//! Clear glass. Windows can only blur what is behind a window in its own way,
//! so this reads that part of the screen and draws it as dark, smooth glass:
//! everything behind melts into soft colours, and a hairline catches the light
//! at the top left corner.

use crate::{magnify, win::*};
use std::{
    collections::HashMap,
    sync::{
        Condvar, Mutex, Once,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use theme::Rgb;

/// What a glass window looks like, apart from what is behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub boxes: Vec<Rect>,
    pub radius: f32,
    pub scale: f32,
    /// Colour of the glass and how much of it there is.
    pub tint: Rgb,
    pub amount: f32,
    /// Whether the edge catches light, and what colours that light a little.
    pub lit: bool,
    pub edge: Rgb,
}

/// One pixel at the edge.
struct Edge {
    at: usize,
    /// How much of the pixel is inside, for smooth corners.
    cover: f32,
    light: f32,
}

struct Pane {
    rim: Vec<Edge>,
    /// Flat stretches: first pixel and length.
    flat: Vec<(usize, usize)>,
}

pub struct Lens {
    pub look: Look,
    w: i32,
    h: i32,
    panes: Vec<Pane>,
    pub out: Vec<u32>,
    pub ready: bool,
}

impl Lens {
    pub fn new(look: Look, w: i32, h: i32) -> Self {
        let panes = look.boxes.iter().map(|r| pane(&look, *r, w, h)).collect();
        Self { look, w, h, panes, out: vec![0; (w * h) as usize], ready: false }
    }

    /// Draws the glass over a new background.
    pub fn over(&mut self, back: &[u32]) {
        if back.len() != self.out.len() {
            return;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        let soft = Soft::new(back, w, h, 11.0 * self.look.scale);
        self.out.fill(0);
        let l = &self.look;
        let bgr = |c: Rgb| [c.2 as f32, c.1 as f32, c.0 as f32];
        let (tint, light) = (bgr(l.tint), bgr(theme::Theme::edge_color(l.edge)));
        for p in &self.panes {
            let glass = |i: usize| {
                let c = soft.at(i % w, i / w);
                let a = amount(l, luma(c));
                let c = vivid(c);
                [0, 1, 2].map(|k| c[k] + (tint[k] - c[k]) * a)
            };
            for &(from, n) in &p.flat {
                for i in from..from + n {
                    // Dark colours have so few steps that a smooth change shows
                    // as bands. A grain too fine to see hides them.
                    let grain = GRAIN[(i / w) % 4][(i % w) % 4] / 16.0;
                    self.out[i] = join(glass(i).map(|c| c + grain), 1.0);
                }
            }
            for e in &p.rim {
                let c = glass(e.at);
                self.out[e.at] = join([0, 1, 2].map(|k| c[k] + (light[k] - c[k]) * e.light), e.cover);
            }
        }
        self.ready = true;
    }
}

const GRAIN: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];

fn split(p: u32) -> [f32; 3] {
    let [b, g, r, _] = p.to_le_bytes();
    [b as f32, g as f32, r as f32]
}
/// Premultiplied, as Windows wants it.
fn join(c: [f32; 3], a: f32) -> u32 {
    let v = |c: f32| (c.clamp(0.0, 255.0) * a) as u8;
    u32::from_le_bytes([v(c[0]), v(c[1]), v(c[2]), (a * 255.0) as u8])
}
fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.114 + c[1] * 0.587 + c[2] * 0.299
}
/// Blur and tint wash colours out; this brings them back.
fn vivid(c: [f32; 3]) -> [f32; 3] {
    let l = luma(c);
    c.map(|v| l + (v - l) * 1.25)
}

/// How much tint a spot gets: more where it is so bright (or dark, for a light
/// theme) that the text on it would be hard to read.
fn amount(l: &Look, m: f32) -> f32 {
    let (m, t) = (m / 255.0, l.tint.luma());
    let limit = if t < 0.5 { 0.28 } else { 0.72 };
    let hard = if t < 0.5 { m > limit } else { m < limit };
    if hard && (m - t).abs() > 0.01 { l.amount.max((m - limit) / (m - t)).min(0.95) } else { l.amount }
}

/// Width of the lit edge.
const HAIR: f32 = 1.2;

/// How far a pixel is inside a rounded box; negative outside.
pub(crate) fn inside(r: Rect, radius: f32, x: i32, y: i32) -> f32 {
    let (hw, hh) = (r.w() as f32 / 2.0, r.h() as f32 / 2.0);
    let (dx, dy) = (x as f32 + 0.5 - r.l as f32 - hw, y as f32 + 0.5 - r.t as f32 - hh);
    let (qx, qy) = (dx.abs() - (hw - radius), dy.abs() - (hh - radius));
    radius - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0)
}

/// Light on the edge: brightest at the top left corner, hardly there further
/// away.
pub(crate) fn shine(r: Rect, scale: f32, x: i32, y: i32, inside: f32) -> f32 {
    let away = (x - r.l).max(0) as f32 + (y - r.t).max(0) as f32;
    theme::Theme::edge_light(away / scale) * (HAIR * scale + 0.5 - inside).clamp(0.0, 1.0)
}

fn pane(l: &Look, r: Rect, w: i32, h: i32) -> Pane {
    let s = l.scale;
    let (hw, hh) = (r.w() as f32 / 2.0, r.h() as f32 / 2.0);
    let radius = l.radius.min(hw).min(hh).max(0.0);
    let hair = HAIR * s;
    let mut p = Pane { rim: vec![], flat: vec![] };
    for y in r.t.max(0)..r.b.min(h) {
        for x in r.l.max(0)..r.r.min(w) {
            let inside = inside(r, radius, x, y);
            let at = (y * w + x) as usize;
            if inside >= hair + 0.5 {
                match p.flat.last_mut() {
                    Some((from, n)) if *from + *n == at && x > r.l => *n += 1,
                    _ => p.flat.push((at, 1)),
                }
                continue;
            }
            let cover = (inside + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            p.rim.push(Edge { at, cover, light: if l.lit { shine(r, s, x, y, inside) } else { 0.0 } });
        }
    }
    p
}

/// The blurred background, in half the size: nobody can tell, and it takes a
/// quarter of the work.
struct Soft {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

impl Soft {
    /// `spread` is how far a colour runs out, in pixels of the screen.
    fn new(p: &[u32], w: usize, h: usize, spread: f32) -> Self {
        let (sw, sh) = (w.div_ceil(2), h.div_ceil(2));
        let mut a = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            for x in 0..sw {
                let (x0, y0) = (x * 2, y * 2);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                let c = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| split(p[y * w + x]));
                a.push([0, 1, 2].map(|k| (c[0][k] + c[1][k] + c[2][k] + c[3][k]) / 4.0));
            }
        }
        // Three rounds of averaging are as good as a real blur.
        let r = (spread / 2.0).round().max(1.0) as usize;
        let mut b = vec![[0.0; 3]; a.len()];
        for _ in 0..3 {
            for y in 0..sh {
                smear(&a, &mut b, y * sw, 1, sw, r);
            }
            for x in 0..sw {
                smear(&b, &mut a, x, sw, sh, r);
            }
        }
        Self { w: sw, h: sh, px: a }
    }

    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        // Pixel centres of the small picture lie between those of the big one.
        let place = |v: usize, n: usize| {
            let v = (v as f32 / 2.0 - 0.25).clamp(0.0, (n - 1) as f32);
            (v as usize, (v as usize + 1).min(n - 1), v.fract())
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (place(x, self.w), place(y, self.h));
        let p = |x: usize, y: usize| &self.px[y * self.w + x];
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        [0, 1, 2].map(|k| {
            let (top, low) = (a[k] + (b[k] - a[k]) * fx, c[k] + (d[k] - c[k]) * fx);
            top + (low - top) * fy
        })
    }
}

/// Averages along one line. Past the ends there is nothing to add, which
/// avoids the streaks that repeating the last pixel would give.
fn smear(from: &[[f32; 3]], to: &mut [[f32; 3]], start: usize, step: usize, n: usize, r: usize) {
    let mut sum = [0f32; 3];
    let mut count = 0f32;
    let mut add = |i: usize, by: f32, sum: &mut [f32; 3]| {
        let c = from[start + i * step];
        (0..3).for_each(|k| sum[k] += c[k] * by);
        count += by;
        count
    };
    let mut c = 0.0;
    for i in 0..r.min(n) {
        c = add(i, 1.0, &mut sum);
    }
    for i in 0..n {
        if i + r < n {
            c = add(i + r, 1.0, &mut sum);
        }
        if i > r {
            c = add(i - r - 1, -1.0, &mut sum);
        }
        to[start + i * step] = sum.map(|v| v / c);
    }
}

// ---- keeping up with what is behind ----

/// A window and the screen behind it.
pub struct Behind {
    pub window: H,
    pub rect: Rect,
    pub px: Vec<u32>,
}

static WATCHED: Mutex<Vec<H>> = Mutex::new(vec![]);
static CHANGED: Condvar = Condvar::new();
static NUDGED: AtomicBool = AtomicBool::new(false);
static FRESH: Mutex<Vec<Behind>> = Mutex::new(vec![]);

/// The glass windows that are visible now. Nothing runs while there are none.
/// Call from the thread that owns them; it is woken when `fresh` has news.
pub fn watch(windows: Vec<H>) {
    static START: Once = Once::new();
    let Ok(mut w) = WATCHED.lock() else { return };
    if *w == windows {
        return;
    }
    *w = windows;
    CHANGED.notify_one();
    let me = thread_id();
    START.call_once(|| drop(std::thread::spawn(move || follow(me))));
}

/// Something on the screen probably changed: look again now.
pub fn nudge() {
    if let Ok(_w) = WATCHED.lock() {
        NUDGED.store(true, Relaxed);
        CHANGED.notify_one();
    }
}

pub fn fresh() -> Vec<Behind> {
    FRESH.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
}

fn follow(owner: u32) {
    let mut last: HashMap<H, (Rect, Vec<u32>)> = HashMap::new();
    let mut quiet = 0u32;
    let mut known = vec![];
    loop {
        let Ok(mut w) = WATCHED.lock() else { return };
        while w.is_empty() {
            last.clear();
            match CHANGED.wait(w) {
                Ok(g) => w = g,
                Err(_) => return,
            }
        }
        let list = w.clone();
        drop(w);
        if list != known {
            last.retain(|k, _| list.contains(k));
            known = list.clone();
            quiet = 0;
        }
        let mut news = false;
        for w in list {
            let r = window_rect(w);
            if r.h() < 8 {
                continue;
            }
            let Some(px) = magnify::again(w, r) else { continue };
            if last.get(&w).is_some_and(|l| l.0 == r && l.1 == px) {
                continue;
            }
            last.insert(w, (r, px.clone()));
            if let Ok(mut f) = FRESH.lock() {
                f.retain(|b| b.window != w);
                f.push(Behind { window: w, rect: r, px });
            }
            news = true;
        }
        if news {
            wake(owner);
        }
        // Quick while something moves, slow when nothing does.
        quiet = if news { 0 } else { quiet + 1 };
        let pause = Duration::from_millis(match quiet {
            0..=8 => 30,
            9..=20 => 150,
            _ => 1000,
        });
        if let Ok(w) = WATCHED.lock() {
            let _ = CHANGED.wait_timeout_while(w, pause, |w| *w == known && !NUDGED.load(Relaxed));
        }
        if NUDGED.swap(false, Relaxed) {
            quiet = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(amount: f32) -> Look {
        Look { boxes: vec![Rect::new(10, 0, 100, 60)], radius: 20.0, scale: 1.0, tint: Rgb(20, 18, 24), amount, lit: true, edge: Rgb(180, 140, 255) }
    }

    #[test]
    fn glass_is_smooth_and_keeps_text_readable() {
        let (w, h) = (140, 60);
        // Dark on the left, a little lighter on the right.
        let back: Vec<u32> = (0..w * h).map(|i| if i % w < 20 { 0xFF00_0000 } else { 0xFF40_4040 }).collect();
        let mut l = Lens::new(look(0.0), w, h);
        assert!(!l.ready);
        l.over(&back);
        let at = |l: &Lens, x: i32, y: i32| l.out[(y * w + x) as usize];
        assert!(l.ready);
        assert_eq!((at(&l, 2, 30), at(&l, 125, 30)), (0, 0), "nothing outside the box");
        assert_eq!(at(&l, 10, 0) >> 24, 0, "the corner is round");
        assert_eq!(at(&l, 60, 30) >> 24, 255);
        // The hard step at pixel 20 became a slope.
        let line: Vec<i32> = (14..40).map(|x| (at(&l, x, 30) & 0xFF) as i32).collect();
        assert!(line.windows(2).all(|p| (p[1] - p[0]).abs() < 6) && line[0] + 15 < line[25], "{line:?}");
        // Light at the top left, not at the bottom right.
        let edge = |l: &Lens, x: i32, y: i32| (at(l, x, y) & 0xFF) as i32 - (at(l, x, 30) & 0xFF) as i32;
        assert!(edge(&l, 30, 0) > edge(&l, 90, 59) + 20, "{} {}", edge(&l, 30, 0), edge(&l, 90, 59));
        // Over white, dark glass gets darker by itself.
        l.over(&vec![0xFFFF_FFFF; (w * h) as usize]);
        assert!(at(&l, 60, 30) & 0xFF < 90, "{:x}", at(&l, 60, 30));
        // A bright window behind one half leaves the other half alone.
        let dark = vec![0xFF10_1010; (w * h) as usize];
        l.over(&dark);
        let before = at(&l, 20, 30);
        l.over(&dark.iter().enumerate().map(|(i, p)| if i as i32 % w > 80 { 0xFFFF_FFFF } else { *p }).collect::<Vec<u32>>());
        assert!(at(&l, 100, 30) & 0xFF < 90 && (at(&l, 20, 30) & 0xFF).abs_diff(before & 0xFF) < 3);
        // A wrong size changes nothing.
        l.over(&[0; 3]);
        assert!(at(&l, 60, 30) >> 24 == 255);
    }

    #[test]
    fn a_thin_bar_adds_no_colours_of_its_own() {
        // Grey stripes and white text-like marks, but nothing coloured.
        let (w, h) = (200, 34);
        let back: Vec<u32> = (0..w * h).map(|i| if (i / w) % 5 == 0 || (i % w) % 7 == 0 { 0xFFFF_FFFF } else { 0xFF20_2020 }).collect();
        let mut l = Lens::new(Look { boxes: vec![Rect::new(0, 0, w, h)], tint: Rgb(30, 30, 30), edge: Rgb(90, 90, 90), radius: 12.0, ..look(0.4) }, w, h);
        l.over(&back);
        let worst = l.out.iter().map(|p| split(*p)).map(|c| (c[0] - c[2]).abs()).fold(0.0, f32::max);
        assert!(worst < 3.0, "{worst}");
        // Text as Windows draws it: orange on one side, blue on the other.
        let text: Vec<u32> = (0..w * h).map(|i| match (i % w) % 9 { 2 => 0xFFC0_7030, 3 => 0xFFFF_FFFF, 4 => 0xFF30_70C0, _ => 0xFF20_2020 }).collect();
        l.over(&text);
        let worst = l.out.iter().map(|p| split(*p)).map(|c| (c[0] - c[2]).abs()).fold(0.0, f32::max);
        assert!(worst < 12.0, "{worst}");
    }

    #[test]
    fn blur_keeps_flat_colours() {
        for (w, h) in [(30, 9), (31, 1), (1, 7)] {
            let s = Soft::new(&vec![0xFF12_3456; w * h], w, h, 12.0);
            for i in 0..w * h {
                let c = s.at(i % w, i / w);
                assert!((c[0] - 0x56 as f32).abs() < 0.1 && (c[2] - 0x12 as f32).abs() < 0.1, "{c:?}");
            }
        }
    }
}
