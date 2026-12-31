//! What is playing, in any program that tells Windows about it: browsers,
//! Spotify, the Media Player. A thread of its own asks Windows, because some
//! programs take their time to answer.

use crate::{gfx, sound, win::*};
use std::{
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

const STATICS: Guid = Guid(0x2050c4ee, 0x11a0, 0x57de, [0xae, 0xd7, 0xc9, 0x7c, 0x70, 0x33, 0x82, 0x45]);
const ASYNC: Guid = Guid(0x00000036, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const ISTREAM: Guid = Guid(0x0000000c, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const MANAGER: &str = "Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager";

#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn RoGetActivationFactory(class: H, iid: *const Guid, out: *mut Ptr) -> i32;
    fn WindowsCreateString(s: *const u16, n: u32, out: *mut H) -> i32;
    fn WindowsDeleteString(s: H) -> i32;
    fn WindowsGetStringRawBuffer(s: H, n: *mut u32) -> *const u16;
}
#[link(name = "shcore", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateStreamOverRandomAccessStream(s: Ptr, iid: *const Guid, out: *mut Ptr) -> i32;
}

type Get = extern "system" fn(Ptr, *mut Ptr) -> i32;

/// Size the cover is kept at.
const COVER: i32 = 220;

/// A picture that is only compared by which one it is.
#[derive(Clone)]
pub struct Cover(pub Arc<Image>);
impl PartialEq for Cover {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}
impl std::fmt::Debug for Cover {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:p}", Arc::as_ptr(&self.0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub title: String,
    pub artist: String,
    /// The id Windows knows the program by.
    pub app: String,
    /// The program that makes the sound, and its volume, if it was found.
    pub program: Option<(String, u32, bool)>,
    pub playing: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    /// Seconds, as of `asked`.
    at: f64,
    asked: Instant,
    /// When the player last reported a position.
    told: i64,
    pub length: f64,
    pub cover: Option<Cover>,
}

impl Now {
    /// Shows this place already, before the player reports it.
    pub fn jump(&mut self, to: f64) {
        (self.at, self.asked) = (to, Instant::now());
    }
    /// Where the song is, in seconds.
    pub fn position(&self) -> f64 {
        let on = if self.playing { self.asked.elapsed().as_secs_f64() } else { 0.0 };
        (self.at + on).clamp(0.0, self.length.max(0.0))
    }
}

/// How many readings of the loudness are kept, for the bars.
pub const BARS: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub now: Option<Now>,
    /// The latest loudness, from 0 to 1, oldest first.
    pub levels: [f32; BARS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    PlayPause,
    Next,
    Previous,
    /// To this second.
    Seek(f64),
    /// Look again now.
    Look,
}

pub struct Media {
    state: Arc<Mutex<State>>,
    to: Sender<Do>,
}

impl Media {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let (to, from) = channel();
        let shared = state.clone();
        std::thread::spawn(move || {
            // SAFETY: each thread that uses COM has to start it; 0 = shared
            // by all threads, so that nothing here waits for a window.
            unsafe { CoInitializeEx(null_mut(), 0) };
            work(&shared, &from);
        });
        Self { state, to }
    }
    pub fn read(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn act(&self, d: Do) {
        let _ = self.to.send(d);
    }
}

pub(crate) fn made(f: impl FnOnce(*mut Ptr) -> i32) -> Option<Com> {
    let mut p = null_mut();
    let ok = f(&mut p) >= 0;
    (ok && !p.is_null()).then(|| Com(p))
}

/// Reads an object, string or number through entry `i`.
///
/// # Safety
/// Entry `i` must be a plain getter for a `T`.
pub(crate) unsafe fn get<T: Default>(c: &Com, i: usize) -> Option<T> {
    let mut v = T::default();
    // SAFETY: see above.
    (unsafe { (c.f::<extern "system" fn(Ptr, *mut T) -> i32>(i))(c.0, &mut v) } >= 0).then_some(v)
}

/// # Safety
/// Entry `i` must be a getter for an object.
pub(crate) unsafe fn object(c: &Com, i: usize) -> Option<Com> {
    // SAFETY: see above.
    made(|p| unsafe { (c.f::<Get>(i))(c.0, p) })
}

/// # Safety
/// Entry `i` must be a getter for a string.
pub(crate) unsafe fn string(c: &Com, i: usize) -> String {
    // SAFETY: the string is ours and freed once; its length comes with it.
    unsafe {
        let s: H = get(c, i).unwrap_or_default();
        let mut n = 0;
        let p = WindowsGetStringRawBuffer(s, &mut n);
        let t = if p.is_null() || n == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize)) };
        WindowsDeleteString(s);
        t
    }
}

/// Waits for something Windows does in the background.
fn wait(op: Com) -> Option<Com> {
    // SAFETY: entry 0 is QueryInterface; 7 and 9 of IAsyncInfo are its status
    // (0 = still going, 1 = done) and Cancel.
    unsafe {
        let info = made(|p| (op.f::<extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32>(0))(op.0, &ASYNC, p))?;
        let from = Instant::now();
        while get::<i32>(&info, 7)? == 0 {
            if from.elapsed() > Duration::from_millis(1500) {
                (info.f::<extern "system" fn(Ptr) -> i32>(9))(info.0);
                return None;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        (get::<i32>(&info, 7)? == 1).then_some(op)
    }
}

/// What an operation gives, once it is done.
///
/// # Safety
/// `op` must be an operation that gives an object.
pub(crate) unsafe fn later(op: Com) -> Option<Com> {
    // SAFETY: entry 8 of a finished operation is GetResults.
    unsafe { object(&wait(op)?, 8) }
}

/// The static side of a class of Windows.
pub(crate) fn factory(class: &str, id: &Guid) -> Option<Com> {
    let name = wide(class);
    // SAFETY: the name is live and its string freed.
    unsafe {
        let mut s = 0;
        WindowsCreateString(name.as_ptr(), name.len() as u32 - 1, &mut s);
        let f = made(|p| RoGetActivationFactory(s, id, p));
        WindowsDeleteString(s);
        f
    }
}

fn manager() -> Option<Com> {
    // SAFETY: 6 is RequestAsync.
    unsafe { later(object(&factory(MANAGER, &STATICS)?, 6)?) }
}

fn status(s: &Com) -> i32 {
    // SAFETY: 9 is GetPlaybackInfo, of which 7 is the status. 4 = playing.
    unsafe { object(s, 9).and_then(|i| get(&i, 7)).unwrap_or(0) }
}

/// The program in charge: one that plays, or else the one Windows prefers.
fn session(m: &Com) -> Option<Com> {
    // For tests: only programs with this in their id.
    let only = std::env::var("SANCTUM_MEDIA").ok().map(|s| s.to_lowercase());
    // SAFETY: 6 is GetCurrentSession and 7 GetSessions, a list whose entries
    // 6 and 7 are GetAt and its size. 6 of a session is its program's id.
    unsafe {
        let fits = |s: &Com| only.as_ref().is_none_or(|o| string(s, 6).to_lowercase().contains(o));
        let first = object(m, 6).filter(fits);
        if first.as_ref().is_some_and(|s| status(s) == 4) {
            return first;
        }
        let l = object(m, 7)?;
        let n: u32 = get(&l, 7).unwrap_or(0);
        let mut all = (0..n).filter_map(|i| made(|p| (l.f::<extern "system" fn(Ptr, u32, *mut Ptr) -> i32>(6))(l.0, i, p))).filter(fits);
        let mut rest = None;
        let playing = all.find_map(|s| if status(&s) == 4 { Some(s) } else { rest = rest.take().or(Some(s)); None });
        playing.or(first).or(rest)
    }
}

fn cover(song: &Com) -> Option<Cover> {
    // SAFETY: 15 is the thumbnail, a reference of which 6 is OpenReadAsync.
    unsafe {
        let s = later(object(&object(song, 15)?, 6)?)?;
        let s = made(|p| CreateStreamOverRandomAccessStream(s.0, &ISTREAM, p))?;
        gfx::picture(s.0, COVER).map(|i| Cover(Arc::new(i)))
    }
}

/// Everything but the volume. The cover is looked up only for a new song.
fn look(s: &Com, before: Option<&Now>, tries: &mut u32) -> Option<Now> {
    // SAFETY: the entries are those of the session, its song (7), its times
    // (8) and its playback state (9), as in Windows' own header.
    unsafe {
        let song = later(object(s, 7)?)?;
        let info = object(s, 9)?;
        let can = |i| object(&info, 6).and_then(|c| get::<u8>(&c, i)).unwrap_or(0) != 0;
        let times = object(s, 8);
        let time = |i| times.as_ref().and_then(|t| get::<i64>(t, i)).unwrap_or(0);
        let (start, end, told) = (time(6), time(7), time(11));
        let playing = status(s) == 4;
        // Programs report the position only now and then.
        let late = if playing && told > 0 { (now() - told).clamp(0, 6 * 3600 * 10_000_000) } else { 0 };
        let mut n = Now {
            title: string(&song, 6),
            artist: Some(string(&song, 9)).filter(|a| !a.is_empty()).unwrap_or_else(|| string(&song, 8)),
            app: string(s, 6),
            program: None,
            playing,
            next: can(12),
            previous: can(13),
            seek: can(20) && end > start,
            at: (time(10) - start + late) as f64 / 1e7,
            asked: Instant::now(),
            told,
            length: (end - start) as f64 / 1e7,
            cover: None,
        };
        let same = before.filter(|b| (&b.title, &b.artist, &b.app) == (&n.title, &n.artist, &n.app));
        // Browsers send the picture a moment after the title.
        *tries = if same.is_some() { *tries + 1 } else { 0 };
        n.cover = same.and_then(|b| b.cover.clone());
        if n.cover.is_none() && *tries < 8 || *tries == 6 {
            n.cover = cover(&song).or(n.cover);
        }
        Some(n)
    }
}

/// Now, the way Windows counts: tenths of microseconds since 1601.
fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    since.as_nanos() as i64 / 100 + 116_444_736_000_000_000
}

fn work(shared: &Mutex<State>, from: &Receiver<Do>) {
    let mut m = None;
    let mut player: Option<sound::Player> = None;
    let mut found: Option<Now> = None;
    // A jump the player hasn't reported yet; some take seconds.
    let mut jumped: Option<(Now, Instant)> = None;
    let (mut tries, mut turn) = (0, 0u32);
    loop {
        let playing = found.as_ref().is_some_and(|n| n.playing);
        // Loudness eight times a second, the rest twice.
        let order = from.recv_timeout(Duration::from_millis(if playing { 120 } else { 700 }));
        if matches!(order, Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
            return;
        }
        turn = turn.wrapping_add(1);
        if order.is_ok() || !playing || turn % 5 == 0 {
            if m.is_none() {
                m = manager();
            }
            let s = m.as_ref().and_then(session);
            if let (Some(s), Ok(d)) = (&s, &order) {
                order_to(s, *d);
            }
            if let (Ok(Do::Seek(to)), Some(b)) = (&order, &found) {
                let mut b = b.clone();
                b.jump(*to);
                jumped = Some((b, Instant::now()));
            }
            let mut n = s.as_ref().and_then(|s| look(s, found.as_ref(), &mut tries));
            if let (Some((j, since)), Some(n)) = (&mut jumped, &mut n) {
                if (n.told, &n.title, &n.app) == (j.told, &j.title, &j.app) && since.elapsed().as_secs() < 6 {
                    n.jump(j.position());
                    j.jump(j.position());
                    j.playing = n.playing;
                } else {
                    jumped = None;
                }
            }
            // The search goes through every program with sound.
            if n.as_ref().map(|n| &n.app) != found.as_ref().map(|n| &n.app) || turn % 10 == 0 || order.is_ok() || player.is_none() {
                player = n.as_ref().and_then(|n| sound::player(&n.app));
            }
            found = n.map(|n| Now { program: player.as_ref().map(|p| (p.program.clone(), p.percent, p.muted)), ..n });
        }
        let level = match &found {
            Some(n) if n.playing => player.as_ref().map_or_else(sound::level, |p| p.level()),
            _ => 0.0,
        };
        if let Ok(mut s) = shared.lock() {
            s.now = found.clone();
            s.levels.rotate_left(1);
            s.levels[BARS - 1] = level;
        }
    }
}

fn order_to(s: &Com, d: Do) {
    // SAFETY: 16, 17 and 20 are next, previous and play or pause; 24 takes a
    // position.
    unsafe {
        let op = match d {
            Do::PlayPause => object(s, 20),
            Do::Next => object(s, 16),
            Do::Previous => object(s, 17),
            Do::Seek(at) => made(|p| (s.f::<extern "system" fn(Ptr, i64, *mut Ptr) -> i32>(24))(s.0, (at * 1e7) as i64, p)),
            Do::Look => None,
        };
        if op.and_then(wait).is_some() {
            // Programs need a moment before they report the change.
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presses the buttons of a throwaway player, never of a real one: only
    /// runs with `SANCTUM_MEDIA` naming it.
    #[test]
    #[ignore = "needs a player to try it on"]
    fn the_buttons_work() {
        assert!(std::env::var("SANCTUM_MEDIA").is_ok_and(|v| v.contains("powershell")));
        gfx::start();
        let m = Media::start();
        let until = |what: &str, f: &dyn Fn(&Now) -> bool| {
            let from = Instant::now();
            loop {
                if m.read().now.as_ref().is_some_and(f) {
                    return println!("{what}: {:?} {:?}", from.elapsed(), m.read().now.map(|n| (n.title.clone(), n.playing, n.position(), n.length, n.program.clone())));
                }
                assert!(from.elapsed().as_secs() < 8, "{what}: {:?}", m.read().now);
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        until("playing", &|n| n.playing && n.app.to_lowercase().contains("powershell") && n.program.is_some());
        m.act(Do::Seek(20.0));
        until("moved", &|n| (20.0..26.0).contains(&n.position()));
        m.act(Do::PlayPause);
        until("paused", &|n| !n.playing);
        m.act(Do::PlayPause);
        until("on again", &|n| n.playing);
    }

    /// Only looks; nothing is started or stopped.
    #[test]
    fn windows_answers() {
        // SAFETY: as in `start`.
        unsafe { CoInitializeEx(null_mut(), 0) };
        gfx::start();
        let m = manager().expect("the list of players");
        if let Some(s) = session(&m) {
            let n = look(&s, None, &mut 0).expect("a song");
            println!("{n:?} {:?}", sound::player(&n.app).map(|p| (p.program.clone(), p.percent, p.level())));
            assert!(n.position() <= n.length.max(0.0));
        }
    }
}
