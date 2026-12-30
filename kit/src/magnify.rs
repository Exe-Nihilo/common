//! Looks at the screen without one of our windows, and without anyone else
//! noticing. Leaving a window out of all screen copies for a moment also works,
//! but then it flickers in screen sharing and recordings. The magnifier that is
//! part of Windows can leave a window out for itself only.

use crate::win::*;
use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::{
        Mutex, OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

#[repr(C)]
struct Header {
    w: u32,
    h: u32,
    format: Guid,
    stride: u32,
    offset: u32,
    size: usize,
}
type Took = extern "system" fn(H, *const u8, Header, Ptr, Header, Rect, Rect, H) -> i32;

#[link(name = "magnification", kind = "raw-dylib")]
unsafe extern "system" {
    fn MagInitialize() -> i32;
    fn MagSetWindowSource(w: H, r: Rect) -> i32;
    fn MagSetWindowFilterList(w: H, mode: u32, n: i32, list: *mut H) -> i32;
    fn MagSetImageScalingCallback(w: H, f: Option<Took>) -> i32;
}

thread_local! {
    /// The last picture: width, height, pixels.
    static PICTURE: RefCell<Option<(i32, i32, Vec<u32>)>> = const { RefCell::new(None) };
}

struct Ask {
    without: H,
    at: Rect,
    answer: Sender<Option<Vec<u32>>>,
}
static ASKED: Mutex<Vec<Ask>> = Mutex::new(vec![]);
/// The thread that takes the pictures; None if there is no magnifier.
static TAKER: OnceLock<Option<u32>> = OnceLock::new();

/// Gets the magnifier ready, which takes a tenth of a second or two. It works
/// only on the first thread of a program that uses it, and not again once
/// ended, so one thread keeps it for good. That sleeps until asked.
fn taker() -> Option<u32> {
    *TAKER.get_or_init(|| {
        let (tell, ready) = channel();
        std::thread::spawn(move || {
            let eye = Eye::open();
            let _ = tell.send(eye.is_some().then(thread_id));
            let Some(eye) = eye else { return };
            run_loop(|| {
                let asked = ASKED.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
                for a in asked {
                    let _ = a.answer.send(eye.behind(a.without, a.at));
                }
            });
        });
        ready.recv_timeout(Duration::from_secs(3)).ok().flatten()
    })
}

/// Starts getting ready, without waiting for it.
pub fn prepare() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| drop(std::thread::spawn(taker)));
}

/// What the screen would show at `r` without the window `w`.
pub fn behind(w: H, r: Rect) -> Option<Vec<u32>> {
    // Better a flicker for others than no glass.
    ask(w, r).or_else(|| crate::win::behind(w, r))
}

/// The same for looking again and again: when a picture is late, there is none
/// this time.
pub fn again(w: H, r: Rect) -> Option<Vec<u32>> {
    if taker().is_none() { crate::win::behind(w, r) } else { ask(w, r) }
}

fn ask(without: H, at: Rect) -> Option<Vec<u32>> {
    let to = taker()?;
    let (answer, picture): (_, Receiver<_>) = channel();
    ASKED.lock().ok()?.push(Ask { without, at, answer });
    wake(to);
    picture.recv_timeout(Duration::from_millis(500)).ok().flatten()
}

/// Windows hands over each picture here, during `MagSetWindowSource`.
extern "system" fn took(_: H, from: *const u8, i: Header, _: Ptr, _: Header, _: Rect, _: Rect, _: H) -> i32 {
    let (w, h, stride) = (i.w as usize, i.h as usize, i.stride as usize);
    if from.is_null() || w == 0 || h == 0 || stride < w * 4 || i.size < stride * (h - 1) + w * 4 {
        return 0;
    }
    let mut px = vec![0u32; w * h];
    for (y, row) in px.chunks_exact_mut(w).enumerate() {
        // SAFETY: the sizes were checked above, and the picture stays valid
        // during this call.
        unsafe { std::ptr::copy_nonoverlapping(from.add(i.offset as usize + y * stride), row.as_mut_ptr().cast(), w * 4) };
    }
    PICTURE.with(|p| *p.borrow_mut() = Some((w as i32, h as i32, px)));
    1
}

/// A magnifier nobody sees.
struct Eye {
    host: H,
    /// One for each place and window to leave out, the last used at the end.
    /// Asking one for a larger picture than its first crashes inside Windows,
    /// and after moving it, it can hand over the picture of the last place.
    glasses: RefCell<Vec<(Rect, H, H)>>,
}

impl Eye {
    fn open() -> Option<Self> {
        // SAFETY: plain calls. The host has
        // to be a real window, though it is never shown: Windows takes no pictures
        // for a message-only one. 0x8080080 = out of the taskbar and never active.
        unsafe {
            if MagInitialize() == 0 {
                return None;
            }
            let host = CreateWindowExW(0x0808_0080, wide("Static").as_ptr(), wide("").as_ptr(), 0x8000_0000, 0, 0, 1, 1, 0, 0, GetModuleHandleW(std::ptr::null()), null_mut());
            let eye = Self { host, glasses: RefCell::default() };
            (host != 0 && eye.glass(Rect::new(0, 0, 64, 64), 0).is_some()).then_some(eye)
        }
    }

    fn glass(&self, at: Rect, without: H) -> Option<H> {
        let mut all = self.glasses.borrow_mut();
        let one = if let Some(i) = all.iter().position(|g| (g.0, g.1) == (at, without)) {
            all.remove(i)
        } else {
            if all.len() >= 8 {
                // SAFETY: own window, not used again.
                unsafe { DestroyWindow(all.remove(0).2) };
            }
            // SAFETY: plain calls with live strings; 0x40000000 = inside the host.
            let g = unsafe { CreateWindowExW(0, wide("Magnifier").as_ptr(), wide("").as_ptr(), 0x4000_0000, 0, 0, at.w(), at.h(), self.host, 0, GetModuleHandleW(std::ptr::null()), null_mut()) };
            let mut out = [without];
            // SAFETY: own window, `took` lives as long as the program, and the
            // list is copied. Mode 0 leaves out what is on it.
            if g == 0 || unsafe { MagSetImageScalingCallback(g, Some(took)) == 0 || MagSetWindowFilterList(g, 0, 1, out.as_mut_ptr()) == 0 } {
                return None;
            }
            (at, without, g)
        };
        all.push(one);
        Some(one.2)
    }

    /// What the screen would show at `r` without the window `w`. What lies
    /// outside all monitors is black.
    fn behind(&self, w: H, r: Rect) -> Option<Vec<u32>> {
        if r.w() < 1 || r.h() < 1 {
            return None;
        }
        let mut all = vec![0u32; (r.w() * r.h()) as usize];
        for m in monitors() {
            let p = Rect { l: r.l.max(m.area.l), t: r.t.max(m.area.t), r: r.r.min(m.area.r), b: r.b.min(m.area.b) };
            if p.w() < 1 || p.h() < 1 {
                continue;
            }
            // In steps of 128, so that a growing menu can use the same magnifier.
            let step = |n: i32, most: i32| ((n + 127) / 128 * 128).min(most);
            let (bw, bh) = (step(p.w(), m.area.w()), step(p.h(), m.area.h()));
            let big = Rect::new(p.l.min(m.area.r - bw), p.t.min(m.area.b - bh), bw, bh);
            let px = self.part(w, big)?;
            for y in 0..p.h() {
                let from = ((p.t - big.t + y) * bw + p.l - big.l) as usize;
                let to = ((p.t - r.t + y) * r.w() + p.l - r.l) as usize;
                let n = p.w() as usize;
                all[to..to + n].copy_from_slice(&px[from..from + n]);
            }
        }
        Some(all)
    }

    fn part(&self, w: H, r: Rect) -> Option<Vec<u32>> {
        PICTURE.with(|p| p.borrow_mut().take());
        let glass = self.glass(r, w)?;
        let mut out = [w];
        // SAFETY: own window, and the list is copied. Each time, because it does
        // nothing for a window that isn't shown yet.
        let ok = unsafe { MagSetWindowFilterList(glass, 0, 1, out.as_mut_ptr()) != 0 && MagSetWindowSource(glass, r) != 0 };
        let (pw, ph, px) = PICTURE.with(|p| p.borrow_mut().take()).filter(|_| ok)?;
        (pw == r.w() && ph == r.h()).then_some(px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicBool, Ordering::Relaxed},
        time::{Duration, Instant},
    };

    /// Both tests need the same spot on the screen for themselves.
    static SPOT: Mutex<()> = Mutex::new(());

    /// Menus are looked behind before they are shown for the first time.
    #[test]
    #[ignore = "shows two small windows"]
    fn a_window_is_left_out_of_captures_from_the_start() {
        let _alone = SPOT.lock();
        let r = Rect::new(60, 300, 400, 120);
        let make = |style: u32| unsafe { CreateWindowExW(0x0800_0088, wide("Static").as_ptr(), wide("").as_ptr(), 0x8000_0000 | style, r.l, r.t, r.w(), r.h(), 0, 0, 0, null_mut()) };
        let wait = |ms| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(ms) {
                pump();
            }
        };
        let middle = |px: Vec<u32>| px[(r.w() * r.h() / 2 + r.w() / 2) as usize] & 0xFF_FFFF;
        let back = make(4);
        unsafe { ShowWindow(back, 4) };
        wait(400);
        let black = middle(copy(r).unwrap());
        let mut wrong = 0;
        for n in 0..6 {
            let front = make(6);
            if n % 2 == 0 {
                // Tiny at first, as a menu before its size is known.
                unsafe { SetWindowPos(front, 0, r.l, r.t, 1, 1, 0x14) };
            }
            ask(front, r);
            unsafe { SetWindowPos(front, TOPMOST, r.l, r.t, r.w(), r.h(), 0x50) };
            wait(150);
            assert_ne!(middle(copy(r).unwrap()), black, "the window is there");
            wrong += (0..5).filter(|_| middle(ask(front, r).unwrap()) != black).count();
            unsafe { DestroyWindow(front) };
        }
        unsafe { DestroyWindow(back) };
        assert_eq!(wrong, 0, "looks that saw the window itself");
    }

    /// Shows a white window over a black one for a moment, looks behind it all
    /// the time and counts how often a screen copy misses the white one.
    #[test]
    #[ignore = "shows two small windows"]
    fn looking_behind_does_not_show_in_captures() {
        let _alone = SPOT.lock();
        let r = Rect::new(60, 300, 400, 120);
        let make = |style: u32| unsafe { CreateWindowExW(0x0800_0088, wide("Static").as_ptr(), wide("").as_ptr(), 0x9000_0000 | style, r.l, r.t, r.w(), r.h(), 0, 0, 0, null_mut()) };
        let (back, front) = (make(4), make(6));
        let settle = Instant::now();
        while settle.elapsed() < Duration::from_millis(500) {
            pump();
        }
        let middle = |px: &[u32]| px[(r.w() * r.h() / 2 + r.w() / 2) as usize] & 0xFF_FFFF;
        let white = middle(&copy(r).unwrap());
        let t = Instant::now();
        assert!(ask(front, r).is_some());
        println!("getting ready: {:?}", t.elapsed());
        let mut lost = vec![];
        for new in [false, true] {
            let stop = AtomicBool::new(false);
            std::thread::scope(|s| {
                let work = s.spawn(|| {
                    let (mut n, mut took, mut seen) = (0, Duration::ZERO, vec![]);
                    while !stop.load(Relaxed) {
                        let t = Instant::now();
                        let px = (if new { ask(front, r) } else { crate::win::behind(front, r) }).expect("no picture");
                        took += t.elapsed();
                        n += 1;
                        seen.push(middle(&px));
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    (n, took / n, seen)
                });
                let (t, mut all, mut gone) = (Instant::now(), 0, 0);
                while t.elapsed() < Duration::from_secs(4) && !work.is_finished() {
                    pump();
                    all += 1;
                    gone += (middle(&copy(r).unwrap()) != white) as i32;
                }
                stop.store(true, Relaxed);
                let (n, each, seen) = work.join().unwrap();
                println!("magnifier {new}: {n} looks, {each:?} each, window missing in {gone} of {all} captures");
                assert!(seen.iter().all(|c| *c != white), "the window itself is in the picture");
                lost.push(gone);
            });
        }
        // Also where a window hangs over the edge of the screen, or is gone.
        for r in [Rect::new(100, -20, 500, 40), Rect::new(-50, 300, 90, 700), Rect::new(1900, 400, 40, 40), Rect::new(0, 0, 1920, 36)] {
            let same = ask(0, r).zip(copy(r)).map(|(a, b)| a.iter().zip(&b).filter(|(a, b)| (**a ^ **b) & 0xFF_FFFF == 0).count() * 100 / a.len());
            println!("same as a plain copy: {same:?} %");
            assert_eq!(super::behind(front, r).map(|p| p.len() as i32), Some(r.w() * r.h()), "{r:?}");
        }
        // Two bars of the same size, one on each monitor, as they are looked at.
        for _ in 0..10 {
            for m in monitors() {
                let r = Rect::new(m.area.l, m.area.t, m.area.w(), 200);
                let (before, px, after) = (copy(r).unwrap(), ask(0, r).unwrap(), copy(r).unwrap());
                let off = |a: &[u32]| a.iter().zip(&px).filter(|(a, b)| (0..3).any(|k| ((*a >> (k * 8) & 255) as i32 - (*b >> (k * 8) & 255) as i32).abs() > 3)).count();
                assert!(off(&before).min(off(&after)) < px.len() / 100, "the other monitor's picture");
            }
        }
        // What is behind changes: the next look shows it.
        let mut stale = 0;
        for n in 0..40 {
            unsafe { SetWindowPos(back, if n % 2 == 0 { 1 } else { TOPMOST }, 0, 0, 0, 0, 0x13) };
            unsafe { SetWindowPos(front, TOPMOST, 0, 0, 0, 0, 0x13) };
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(50) {
                pump();
            }
            let (new, old) = (middle(&ask(front, r).unwrap()), middle(&crate::win::behind(front, r).unwrap()));
            stale += (new != old) as i32;
        }
        println!("{stale} of 40 looks were behind the times");
        println!("monitors {:?}", monitors().iter().map(|m| m.area).collect::<Vec<_>>());
        for m in monitors() {
            let r = Rect::new(m.area.l + 700, m.area.t + 400, 500, 300);
            let (a, b, c) = (copy(r).unwrap(), ask(0, r).unwrap(), copy(r).unwrap());
            let off = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(a, b)| (0..3).map(|k| ((a >> (k * 8) & 255) as i32 - (b >> (k * 8) & 255) as i32).abs()).max().unwrap()).fold((0, 0), |s, d| (s.0 + (d > 0) as i32, s.1.max(d)));
            println!("monitor {:?}: pixels that differ and by how much: {:?}; two plain copies: {:?}", m.area, off(&a, &b), off(&a, &c));
        }
        // Dropdowns come in all sizes and places, larger and smaller again.
        let (mut n, t) = (7u32, Instant::now());
        for _ in 0..150 {
            let mut some = |least: i32, most: i32| {
                n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
                least + (n >> 16) as i32 % (most - least)
            };
            let r = Rect::new(some(-1950, 3800), some(-60, 1050), some(8, 900), some(8, 800));
            assert_eq!(super::behind(front, r).map(|p| p.len() as i32), Some(r.w() * r.h()), "{r:?}");
        }
        println!("150 new sizes: {:?} each", t.elapsed() / 150);
        let t = Instant::now();
        for h in 100..160 {
            assert!(ask(front, Rect::new(300, 40, 320, h * 2)).is_some());
        }
        println!("a menu that grows: {:?} each", t.elapsed() / 60);
        unsafe { (DestroyWindow(front), DestroyWindow(back)) };
        assert!(ask(front, r).is_some());
        assert_eq!((lost[1], stale), (0, 0));
    }
}
