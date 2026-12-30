//! Background sounds that play together: rain, waves, a fire. Nothing is
//! recorded; every sound is worked out while it plays, so there are no files
//! and it never repeats.

use crate::{sound::made, win::*};
use std::{
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const RATE: f32 = 48_000.0;
pub const COUNT: usize = 9;

/// Name in the settings file, name for people, icon, and how loud it is when
/// it was never changed.
pub const SOUNDS: [(&str, &str, &str, u8); COUNT] = [
    ("rain", "Rain", "\u{E753}", 60),
    ("thunder", "Thunder", "\u{E945}", 50),
    ("wind", "Wind", "\u{E8AB}", 45),
    ("waves", "Waves", "\u{E9D2}", 60),
    ("stream", "Stream", "\u{EB42}", 50),
    ("fire", "Fireplace", "\u{ECAD}", 60),
    ("crickets", "Crickets", "\u{E708}", 35),
    ("birds", "Birds", "\u{E706}", 40),
    ("chimes", "Wind chimes", "\u{EA8F}", 40),
];

/// What should be heard: how loud each sound is, from 0 to 1.
pub type Mix = [f32; COUNT];

// ---- building blocks ----

struct Dice(u32);
impl Dice {
    fn bits(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    /// From 0 to 1.
    fn unit(&mut self) -> f32 {
        (self.bits() >> 8) as f32 / (1 << 24) as f32
    }
    /// Noise, from -1 to 1.
    fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
    /// True about this many times a second.
    fn chance(&mut self, per_second: f32) -> bool {
        self.unit() < per_second / RATE
    }
}

/// Keeps what is below a frequency; what it takes away is the rest.
#[derive(Clone, Copy, Default)]
struct Low(f32);
impl Low {
    fn run(&mut self, x: f32, hz: f32) -> f32 {
        self.0 += (x - self.0) * (1.0 - (-std::f32::consts::TAU * hz / RATE).exp());
        self.0
    }
}

/// Keeps what is around a frequency.
#[derive(Clone, Copy, Default)]
struct Band(f32, f32);
impl Band {
    fn run(&mut self, x: f32, hz: f32, narrow: f32) -> f32 {
        let f = 2.0 * (std::f32::consts::PI * hz / RATE).sin();
        self.0 += f * self.1;
        let high = x - self.0 - self.1 / narrow;
        self.1 += f * high;
        self.1 / narrow
    }
}

/// A value that wanders slowly between 0 and 1.
struct Drift {
    now: f32,
    to: f32,
    left: f32,
    seconds: (f32, f32),
}
impl Drift {
    fn new(from: f32, to: f32) -> Self {
        Self { now: 0.5, to: 0.5, left: 0.0, seconds: (from, to) }
    }
    fn run(&mut self, d: &mut Dice) -> f32 {
        if self.left <= 0.0 {
            self.to = d.unit();
            self.left = d.range(self.seconds.0, self.seconds.1) * RATE;
        }
        self.left -= 1.0;
        self.now += (self.to - self.now) * 2.0 / (self.seconds.0 * RATE);
        self.now
    }
}

/// A tone that fades away, and can slide while it does.
#[derive(Clone, Copy, Default)]
struct Tone {
    phase: f32,
    hz: f32,
    slide: f32,
    loud: f32,
    fade: f32,
    /// Grows to full strength over this many samples.
    rise: f32,
    age: f32,
    /// From 0, left, to 1, right.
    side: f32,
}
impl Tone {
    fn new(hz: f32, loud: f32, seconds: f32, side: f32) -> Self {
        Self { hz, loud, fade: (-1.0 / (seconds * RATE)).exp(), slide: 1.0, rise: RATE * 0.002, side, ..Default::default() }
    }
    fn run(&mut self) -> f32 {
        self.phase = (self.phase + self.hz / RATE).fract();
        self.hz *= self.slide;
        self.loud *= self.fade;
        self.age += 1.0;
        (self.phase * std::f32::consts::TAU).sin() * self.loud * (self.age / self.rise).min(1.0)
    }
}

/// Room for a number of tones at once; a new one takes the quietest place.
struct Choir<const N: usize>([Tone; N]);
impl<const N: usize> Choir<N> {
    fn new() -> Self {
        Self([Tone::default(); N])
    }
    fn add(&mut self, t: Tone) {
        if let Some(q) = self.0.iter_mut().min_by(|a, b| a.loud.total_cmp(&b.loud)) {
            *q = t;
        }
    }
    fn run(&mut self) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        for t in self.0.iter_mut().filter(|t| t.loud > 0.0002) {
            let v = t.run();
            out.0 += v * (1.0 - t.side).sqrt();
            out.1 += v * t.side.sqrt();
        }
        out
    }
}

/// A little echo, as in a valley.
struct Echo {
    line: Vec<(f32, f32)>,
    at: usize,
    back: f32,
}
impl Echo {
    fn new(seconds: f32, back: f32) -> Self {
        Self { line: vec![(0.0, 0.0); (seconds * RATE) as usize], at: 0, back }
    }
    fn run(&mut self, x: (f32, f32)) -> (f32, f32) {
        let old = self.line[self.at];
        // It changes sides each time.
        self.line[self.at] = (x.0 + old.1 * self.back, x.1 + old.0 * self.back);
        self.at = (self.at + 1) % self.line.len();
        (x.0 + old.0 * self.back, x.1 + old.1 * self.back)
    }
}

// ---- the sounds ----

struct Rain([Low; 6], Choir<24>, Drift);
struct Thunder {
    left: f32,
    loud: f32,
    fade: f32,
    bursts: [f32; 2],
    dark: f32,
    low: [Low; 6],
    echo: Echo,
}
struct Wind([Band; 2], [Low; 2], [Drift; 3], Band);
struct Waves([(f32, f32); 3], [Low; 6]);
struct Stream([Band; 2], [Low; 2], Choir<20>);
struct Fire([Low; 3], Choir<16>, f32, [Band; 2], [f32; 2], Drift);
struct Crickets([(f32, f32, f32, f32, f32); 4]);
struct Birds(Choir<4>, f32, u32, f32, f32, f32, Echo);
struct Chimes(Choir<30>, f32, Echo, Drift);

struct Orchestra {
    dice: Dice,
    rain: Rain,
    thunder: Thunder,
    wind: Wind,
    waves: Waves,
    stream: Stream,
    fire: Fire,
    crickets: Crickets,
    birds: Birds,
    chimes: Chimes,
}

impl Orchestra {
    fn new(seed: u32) -> Self {
        Self {
            dice: Dice(seed | 1),
            rain: Rain(Default::default(), Choir::new(), Drift::new(6.0, 14.0)),
            thunder: Thunder { left: 3.0 * RATE, loud: 0.0, fade: 1.0, bursts: [0.0; 2], dark: 120.0, low: Default::default(), echo: Echo::new(0.31, 0.45) },
            wind: Wind(Default::default(), Default::default(), [Drift::new(2.0, 6.0), Drift::new(3.0, 8.0), Drift::new(1.0, 3.0)], Band::default()),
            waves: Waves([(0.0, 9.0), (0.4, 11.5), (0.75, 13.7)], Default::default()),
            stream: Stream(Default::default(), Default::default(), Choir::new()),
            fire: Fire(Default::default(), Choir::new(), 0.0, Default::default(), [0.0; 2], Drift::new(1.0, 4.0)),
            crickets: Crickets([(4150.0, 0.0, 0.62, 0.25, 0.0), (4480.0, 0.3, 0.81, 0.8, 0.0), (3890.0, 0.5, 1.13, 0.5, 0.0), (4720.0, 0.1, 0.97, 0.05, 0.0)]),
            birds: Birds(Choir::new(), 1.5 * RATE, 0, 3000.0, 1.0, 0.5, Echo::new(0.19, 0.28)),
            chimes: Chimes(Choir::new(), RATE, Echo::new(0.23, 0.3), Drift::new(3.0, 9.0)),
        }
    }

    /// The next moment of one sound: left and right.
    fn play(&mut self, n: usize) -> (f32, f32) {
        let d = &mut self.dice;
        match n {
            0 => {
                // The hiss of many far drops, and near ones by themselves.
                let Rain(f, drops, much) = &mut self.rain;
                let much = 0.8 + 0.4 * much.run(d);
                let mut side = |k: usize| {
                    let x = d.noise();
                    let x = f[k].run(x, 5200.0);
                    let body = x - f[k + 2].run(x, 900.0);
                    body * 0.17 + f[k + 4].run(x, 350.0) * 0.6
                };
                let (l, r) = (side(0), side(1));
                if d.chance(38.0) {
                    let mut t = Tone::new(d.range(1800.0, 5200.0), d.unit().powi(3) * 0.16, d.range(0.003, 0.012), d.unit());
                    t.rise = 12.0;
                    drops.add(t);
                }
                let near = drops.run();
                (l * much + near.0, r * much + near.1)
            }
            1 => {
                let t = &mut self.thunder;
                t.left -= 1.0;
                if t.left <= 0.0 {
                    t.left = d.range(14.0, 38.0) * RATE;
                    let near = d.unit();
                    t.dark = 70.0 + near * near * 260.0;
                    t.loud = 0.5 + near * 0.5;
                    t.fade = (-1.0 / (d.range(1.8, 3.6) * RATE)).exp();
                }
                t.loud *= t.fade;
                // It rolls: new bursts for as long as it is loud.
                if t.loud > 0.03 && d.chance(5.0) {
                    t.bursts[(d.bits() & 1) as usize] = d.range(0.4, 1.0);
                }
                let mut out = [0.0; 2];
                for k in 0..2 {
                    t.bursts[k] *= 1.0 - 3.2 / RATE;
                    let slow = t.low[k + 4].run(t.bursts[k] + 0.25, 9.0);
                    let x = t.low[k].run(d.noise(), t.dark);
                    out[k] = t.low[k + 2].run(x, t.dark * 1.6) * slow * t.loud * 9.0 * (120.0 / t.dark).sqrt();
                }
                t.echo.run((out[0], out[1]))
            }
            2 => {
                let Wind(b, soft, w, whistle) = &mut self.wind;
                let (gust, tone, side) = (w[0].run(d), w[1].run(d), w[2].run(d));
                let loud = 0.25 + gust * gust * 1.1;
                let hz = 180.0 + 420.0 * gust + 160.0 * tone;
                let (a, c) = (d.noise(), d.noise());
                let l = soft[0].run(b[0].run(a, hz, 1.6), 1400.0);
                let r = soft[1].run(b[1].run(c, hz * 1.13, 1.6), 1400.0);
                let thin = whistle.run(a, 700.0 + 500.0 * tone, 14.0) * gust * gust * 0.5;
                ((l * 1.3 + thin) * loud * (1.15 - side * 0.3), (r * 1.3 + thin) * loud * (0.85 + side * 0.3))
            }
            3 => {
                let Waves(w, f) = &mut self.waves;
                let mut out = [0.0; 2];
                let (a, c) = (d.noise(), d.noise());
                for (k, (at, seconds)) in w.iter_mut().enumerate() {
                    *at += 1.0 / (*seconds * RATE);
                    if *at >= 1.0 {
                        *at = 0.0;
                        *seconds = d.range(8.0, 15.0);
                    }
                    // Comes in slowly, breaks, and runs out over the sand.
                    let swell = if *at < 0.38 { (*at / 0.38).powi(3) } else { (1.0 - (*at - 0.38) / 0.62).powf(2.2) };
                    let bright = 240.0 + 2500.0 * swell * swell;
                    let side = [0.5, 0.25, 0.75][k];
                    out[0] += f[k * 2].run(a, bright) * swell * (1.0 - side);
                    out[1] += f[k * 2 + 1].run(c, bright) * swell * side;
                }
                (out[0] * 0.75, out[1] * 0.75)
            }
            4 => {
                let Stream(b, low, bubbles) = &mut self.stream;
                if d.chance(46.0) {
                    let mut t = Tone::new(d.range(380.0, 1500.0), d.unit().powi(2) * 0.11, d.range(0.012, 0.05), d.range(0.1, 0.9));
                    // Bubbles rise in pitch as they shrink.
                    t.slide = 1.0 + d.range(2.0, 9.0) / RATE;
                    bubbles.add(t);
                }
                let (a, c) = (d.noise(), d.noise());
                let l = b[0].run(a, 1150.0, 0.8) * 0.09 + low[0].run(a, 380.0) * 0.28;
                let r = b[1].run(c, 1300.0, 0.8) * 0.09 + low[1].run(c, 420.0) * 0.28;
                let near = bubbles.run();
                (l + near.0, r + near.1)
            }
            5 => {
                let Fire(f, pops, burst, crack, left, heat) = &mut self.fire;
                let heat = heat.run(d);
                let x = d.noise();
                let deep = f[0].run(x, 110.0);
                let roar = (f[1].run(deep, 160.0) * 3.4 + (x - f[2].run(x, 1200.0)) * 0.006) * (0.5 + heat * 0.8);
                // Crackling comes in little groups.
                if d.chance(0.9) {
                    *burst = d.range(0.3, 1.0);
                }
                *burst *= 1.0 - 2.5 / RATE;
                for (k, l) in left.iter_mut().enumerate() {
                    if d.chance(2.0 + *burst * 26.0) {
                        *l = d.unit().powi(3) * 1.4 + 0.1;
                    }
                    *l *= 1.0 - (420.0 + 500.0 * k as f32) / RATE;
                }
                if d.chance(0.35) {
                    let mut t = Tone::new(d.range(160.0, 420.0), d.range(0.1, 0.3), 0.02, d.range(0.3, 0.7));
                    t.rise = 20.0;
                    pops.add(t);
                }
                let (a, c) = (crack[0].run(x * left[0], 2600.0, 1.2), crack[1].run(x * left[1], 3900.0, 1.2));
                let p = pops.run();
                (roar + a * 0.75 + c * 0.35 + p.0, roar + a * 0.35 + c * 0.75 + p.1)
            }
            6 => {
                let mut out = (0.0, 0.0);
                for (hz, at, every, side, phase) in &mut self.crickets.0 {
                    *at += 1.0 / RATE;
                    if *at > *every {
                        *at = 0.0;
                        *every = (*every * d.range(0.94, 1.07)).clamp(0.5, 1.3);
                    }
                    // One chirp is four short pulses.
                    let p = *at / 0.032;
                    if p < 4.0 {
                        let v = (p.fract() * std::f32::consts::PI).sin().powi(2) * (0.55 + 0.15 * p.floor());
                        *phase = (*phase + *hz / RATE).fract();
                        let x = (*phase * std::f32::consts::TAU).sin() * v * 0.11;
                        out.0 += x * (1.0 - *side).sqrt();
                        out.1 += x * side.sqrt();
                    }
                }
                out
            }
            7 => {
                // (tones, wait, notes left, pitch, direction, side, echo)
                let Birds(tones, wait, notes, hz, way, side, echo) = &mut self.birds;
                *wait -= 1.0;
                if *wait <= 0.0 {
                    if *notes == 0 {
                        *notes = 2 + d.bits() % 6;
                        *hz = d.range(2300.0, 4300.0);
                        *way = d.range(-1.0, 1.0);
                        *side = d.range(0.1, 0.9);
                    }
                    let mut t = Tone::new(*hz * d.range(0.93, 1.08), d.range(0.09, 0.17), d.range(0.03, 0.075), *side);
                    t.slide = 1.0 + *way * d.range(1.5, 5.0) / RATE;
                    t.rise = RATE * 0.012;
                    tones.add(t);
                    *notes -= 1;
                    *wait = if *notes > 0 { d.range(0.09, 0.2) } else { d.range(1.5, 6.5) } * RATE;
                }
                echo.run(tones.run())
            }
            _ => {
                let Chimes(tones, wait, echo, wind) = &mut self.chimes;
                let wind = wind.run(d);
                *wait -= 1.0;
                if *wait <= 0.0 {
                    let note = [523.25, 587.33, 659.25, 783.99, 880.0, 1046.5][d.bits() as usize % 6];
                    let (loud, side) = (d.range(0.03, 0.11), d.range(0.2, 0.8));
                    // Metal tubes don't ring in whole steps.
                    for (times, part, seconds) in [(1.0, 1.0, 2.6), (2.76, 0.45, 1.3), (5.4, 0.18, 0.5)] {
                        tones.add(Tone::new(note * times, loud * part, seconds, side));
                    }
                    *wait = d.range(0.15, 1.0 + 5.0 * (1.0 - wind)) * RATE;
                }
                echo.run(tones.run())
            }
        }
    }
}

/// Evens out how loud the sounds are next to each other.
const EVEN: Mix = [1.0, 1.2, 1.3, 1.0, 1.6, 0.45, 1.1, 2.2, 1.1];

/// Fills in the next stretch; volumes glide, so nothing clicks.
fn fill(o: &mut Orchestra, now: &mut Mix, want: &Mix, out: &mut [[f32; 2]]) {
    for s in out {
        let mut sum = (0.0, 0.0);
        for n in 0..COUNT {
            now[n] += (want[n] - now[n]) * 3.0 / RATE;
            if now[n] < 0.0005 {
                if want[n] == 0.0 {
                    now[n] = 0.0;
                    continue;
                }
                now[n] = 0.0005;
            }
            let v = o.play(n);
            let k = now[n] * EVEN[n];
            sum = (sum.0 + v.0 * k, sum.1 + v.1 * k);
        }
        // Many at once get squeezed instead of cut off.
        *s = [sum.0.tanh(), sum.1.tanh()];
    }
}

// ---- to the speakers ----

#[repr(C, packed)]
struct Format {
    kind: u16,
    channels: u16,
    rate: u32,
    bytes: u32,
    block: u16,
    bits: u16,
    more: u16,
}

const CLIENT: Guid = Guid(0x1cb9ad4c, 0xdbfa, 0x4c32, [0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2]);
const RENDER: Guid = Guid(0xf294acfc, 0x3146, 0x4483, [0xa7, 0xbf, 0xad, 0xdc, 0xa7, 0xc2, 0x60, 0xe2]);

struct Out {
    client: Com,
    render: Com,
    size: u32,
    device: Option<String>,
}

impl Out {
    fn open() -> Option<Self> {
        let d = crate::sound::main_device(false)?;
        let f = Format { kind: 3, channels: 2, rate: RATE as u32, bytes: RATE as u32 * 8, block: 8, bits: 32, more: 0 };
        // SAFETY: 3 of a device is Activate. Of the client, 3 is Initialize
        // (shared, Windows converts the format), 4 its buffer size, 10 Start
        // and 14 GetService.
        unsafe {
            let c = made(|p| (d.f::<crate::sound::Make>(3))(d.0, &CLIENT, 23, null_mut(), p))?;
            if (c.f::<extern "system" fn(Ptr, i32, u32, i64, i64, *const Format, *const Guid) -> i32>(3))(c.0, 0, 0x8800_0000, 2_000_000, 0, &f, null()) < 0 {
                return None;
            }
            let mut size = 0;
            (c.f::<extern "system" fn(Ptr, *mut u32) -> i32>(4))(c.0, &mut size);
            let r = made(|p| (c.f::<extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32>(14))(c.0, &RENDER, p))?;
            ((c.f::<extern "system" fn(Ptr) -> i32>(10))(c.0) >= 0).then(|| Self { client: c, render: r, size, device: crate::sound::id(&d) })
        }
    }

    /// Keeps the buffer full. False when the device is gone.
    fn feed(&self, mut next: impl FnMut(&mut [[f32; 2]])) -> bool {
        let (mut waiting, mut p) = (0u32, null_mut::<[f32; 2]>());
        // SAFETY: 6 is GetCurrentPadding; 3 and 4 of the renderer hand out
        // room for `n` samples and take it back.
        unsafe {
            if (self.client.f::<extern "system" fn(Ptr, *mut u32) -> i32>(6))(self.client.0, &mut waiting) < 0 {
                return false;
            }
            let n = self.size.saturating_sub(waiting);
            if n == 0 {
                return true;
            }
            if (self.render.f::<extern "system" fn(Ptr, u32, *mut *mut [f32; 2]) -> i32>(3))(self.render.0, n, &mut p) < 0 || p.is_null() {
                return false;
            }
            next(std::slice::from_raw_parts_mut(p, n as usize));
            (self.render.f::<extern "system" fn(Ptr, u32, u32) -> i32>(4))(self.render.0, n, 0) >= 0
        }
    }
}
impl Drop for Out {
    fn drop(&mut self) {
        // SAFETY: 11 is Stop.
        unsafe { (self.client.f::<extern "system" fn(Ptr) -> i32>(11))(self.client.0) };
    }
}

/// Plays a mix. The thread behind it only exists while there is sound.
#[derive(Default)]
pub struct Ambience {
    want: Arc<Mutex<(Mix, bool)>>,
}

impl Ambience {
    /// All zeros fades out and stops.
    pub fn set(&self, mix: Mix) {
        let Ok(mut w) = self.want.lock() else { return };
        w.0 = mix;
        if w.1 || mix == [0.0; COUNT] {
            return;
        }
        w.1 = true;
        let shared = self.want.clone();
        std::thread::spawn(move || {
            // SAFETY: each thread that uses COM has to start it.
            unsafe { CoInitializeEx(null_mut(), 0) };
            run(&shared);
        });
    }
    pub fn runs(&self) -> bool {
        self.want.lock().is_ok_and(|w| w.1)
    }
}

fn run(shared: &Mutex<(Mix, bool)>) {
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos());
    let mut o = Orchestra::new(seed);
    let mut now = [0.0; COUNT];
    let (mut out, mut looked) = (Out::open(), Instant::now());
    loop {
        let want = {
            let Ok(mut w) = shared.lock() else { return };
            // The second half gives the buffer time to play out.
            if w.0 == [0.0; COUNT] && now == [0.0; COUNT] {
                w.1 = false;
                return;
            }
            w.0
        };
        let fine = out.as_ref().is_some_and(|d| d.feed(|b| fill(&mut o, &mut now, &want, b)));
        if !fine {
            out = None;
            if want == [0.0; COUNT] {
                now = want;
                continue;
            }
        }
        // Follows the user to other speakers.
        if looked.elapsed() > Duration::from_secs(2) {
            looked = Instant::now();
            let main = crate::sound::main_device(false).as_ref().and_then(crate::sound::id);
            if out.as_ref().is_none_or(|d| d.device != main) {
                out = Out::open();
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nobody can listen to a test, so it measures.
    #[test]
    fn every_sound_is_there_and_none_is_too_loud() {
        let all: Vec<_> = (0..COUNT).map(|n| std::thread::spawn(move || {
            let mut o = Orchestra::new(77 + n as u32);
            let from = Instant::now();
            let v: Vec<(f32, f32)> = (0..RATE as usize * 60).map(|_| o.play(n)).collect();
            let took = from.elapsed().as_secs_f32() / 60.0 * 100.0;
            let mono: Vec<f32> = v.iter().map(|s| (s.0 + s.1) / 2.0).collect();
            let loud = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let peak = v.iter().map(|s| s.0.abs().max(s.1.abs())).fold(0.0, f32::max);
            // How often it crosses zero tells how high it sounds.
            let high = mono.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32 / 120.0;
            let mut parts: Vec<f32> = mono.chunks(RATE as usize / 4).map(loud).collect();
            parts.sort_by(f32::total_cmp);
            (n, loud(&mono), peak, high, parts[parts.len() / 10], parts[parts.len() * 9 / 10], took)
        })).collect();
        for t in all {
            let (n, loud, peak, high, quiet, noisy, took) = t.join().unwrap();
            println!("{:9} rms {loud:.3} peak {peak:.2} around {high:5.0} Hz, quarter seconds {quiet:.3}..{noisy:.3}, {took:.2}% cpu", SOUNDS[n].0);
            assert!(loud.is_finite() && loud > 0.004 && loud < 0.2, "{} {loud}", SOUNDS[n].0);
            assert!(peak < 1.6, "{} {peak}", SOUNDS[n].0);
        }
    }

    #[test]
    fn it_fades_in_and_out() {
        let (mut o, mut now) = (Orchestra::new(5), [0.0; COUNT]);
        let mut b = vec![[0.0; 2]; RATE as usize * 4];
        fill(&mut o, &mut now, &[1.0; COUNT], &mut b);
        assert!(b[..200].iter().all(|s| s[0].abs() < 0.02) && b.iter().all(|s| s[0].abs() <= 1.0));
        fill(&mut o, &mut now, &[0.0; COUNT], &mut b);
        assert_eq!(now, [0.0; COUNT]);
        assert_eq!(b[b.len() - 1], [0.0; 2]);
    }

    /// Opens the real speakers, but only with silence.
    #[test]
    fn the_speakers_take_it() {
        // SAFETY: as in `set`.
        unsafe { CoInitializeEx(null_mut(), 0) };
        let Some(o) = Out::open() else { return };
        let mut n = 0;
        for _ in 0..6 {
            assert!(o.feed(|b| {
                b.fill([0.0; 2]);
                n += b.len();
            }));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(n > RATE as usize / 5, "{n}");
    }
}
