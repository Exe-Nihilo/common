//! Workspaces. These are Windows' own virtual desktops, so Task View shows
//! them too and no window gets lost when the shell stops. Windows has no
//! public way to switch them; the calls below are Explorer's own, as they are
//! since Windows 11 24H2. On other versions there are no workspaces.
//!
//! All of it happens on a thread of its own: it waits for Explorer, and a
//! stuck Explorer must not stop the bar.

use crate::win::{self, Com, Guid, H, Ptr};
use std::{
    collections::{HashMap, HashSet},
    ptr::null_mut,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

/// So many are always there to go to; Windows makes them on the first visit.
pub const USUAL: usize = 4;
pub const MOST: usize = 9;

fn used(places: &[(H, usize)]) -> u16 {
    places.iter().filter(|p| p.1 < MOST).fold(0, |a, p| a | 1 << p.1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Desks {
    /// How many exist. 0 = Windows doesn't let us.
    pub count: usize,
    /// The one in use, from 0.
    pub now: usize,
    /// One bit for each that has windows.
    pub used: u16,
}

impl Desks {
    pub fn shown(self) -> usize {
        if self.count == 0 { 0 } else { self.count.clamp(USUAL, MOST) }
    }
    pub fn has_windows(self, n: usize) -> bool {
        self.used >> n & 1 != 0
    }
}

enum Do {
    Go(usize),
    /// Takes these windows along.
    Take(Vec<H>, usize),
    /// To wherever this window is.
    Show(H),
}

pub struct Switch {
    to: mpsc::Sender<Do>,
    state: Arc<Mutex<Desks>>,
    places: Arc<Mutex<Places>>,
}

/// Windows of programs and the workspace each is on.
type Places = Vec<(H, usize)>;

impl Switch {
    pub fn start() -> Self {
        let (to, from) = mpsc::channel();
        let state = Arc::new(Mutex::new(Desks::default()));
        let places = Arc::new(Mutex::new(vec![]));
        let (out, list) = (state.clone(), places.clone());
        std::thread::spawn(move || work(&from, &out, &list));
        Self { to, state, places }
    }
    pub fn state(&self) -> Desks {
        self.state.lock().map_or(Desks::default(), |s| *s)
    }
    /// Windows on workspaces other than the one in use.
    pub fn elsewhere(&self) -> Vec<(H, usize)> {
        let now = self.state().now;
        self.places.lock().map_or(vec![], |p| p.iter().filter(|p| p.1 != now).copied().collect())
    }
    pub fn show(&self, w: H) {
        let _ = self.to.send(Do::Show(w));
    }
    pub fn go(&self, n: usize) {
        let _ = self.to.send(Do::Go(n));
    }
    pub fn take(&self, windows: Vec<H>, n: usize) {
        let _ = self.to.send(Do::Take(windows, n));
    }
}

/// Games in full screen minimise themselves when they lose the keyboard, and
/// changing the workspace takes it. This remembers which one that happened to.
#[derive(Default)]
struct Games {
    /// The workspace in use at the last look, and the full screen program
    /// that was in front there, with when it was seen.
    last: Option<(Guid, Option<(H, Instant)>)>,
    left: HashMap<Guid, H>,
    /// Brought back just now. Explorer may still move the focus once more.
    back: Option<(Guid, H, Instant)>,
}

impl Games {
    /// Call with what is in front on the workspace in use. True when that is
    /// another one than last time.
    fn look(&mut self, desk: Guid, full: Option<H>, at: Instant) -> bool {
        // It goes down a moment before Explorer says the workspace changed.
        let recent = self.last.filter(|o| o.0 == desk).and_then(|o| o.1).filter(|g| at - g.1 < Duration::from_millis(700));
        let old = self.last.replace((desk, full.map(|w| (w, at)).or(recent)));
        let Some((before, game)) = old.filter(|o| o.0 != desk) else { return false };
        match game {
            Some((w, _)) => self.left.insert(before, w),
            // One that was down already when the user left stays down.
            None => self.left.remove(&before),
        };
        true
    }
    /// The one to bring back here, once.
    fn take(&mut self, desk: Guid) -> Option<H> {
        self.left.remove(&desk)
    }
}

/// The program in front, if it has a screen for itself.
fn full_in_front() -> Option<H> {
    // SAFETY: plain queries.
    let w = unsafe { win::GetForegroundWindow() };
    (w != 0 && win::is_app(w) && unsafe { win::IsIconic(w) } == 0 && win::fills_a_screen(w, true)).then_some(w)
}

fn down(w: H) -> bool {
    // SAFETY: a plain query, false for a window that is gone.
    unsafe { win::IsIconic(w) != 0 }
}

fn work(from: &mpsc::Receiver<Do>, out: &Mutex<Desks>, list: &Mutex<Places>) {
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(r: Ptr, how: u32) -> i32;
    }
    if win::build() < 26100 {
        return;
    }
    // SAFETY: once, on our own thread. 0 = no message loop needed.
    unsafe { CoInitializeEx(null_mut(), 0) };
    let mut explorer: Option<Explorer> = None;
    let mut round = 0u32;
    // Store apps keep windows that Windows never shows, even on their own
    // workspace. From another one they would look like all the others.
    let mut ghosts: HashSet<H> = HashSet::new();
    let mut games = Games::default();
    loop {
        let job = match from.recv_timeout(Duration::from_millis(300)) {
            Ok(j) => Some(j),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        let set = |d: Desks| {
            if let Ok(mut s) = out.lock() {
                *s = d;
            }
        };
        // Explorer may have restarted since; then everything starts anew.
        if explorer.as_ref().is_none_or(|e| e.look().is_none()) {
            // Without Explorer there is no point in asking three times a second.
            if job.is_none() && explorer.is_none() && round % 10 != 0 {
                round += 1;
                continue;
            }
            explorer = Explorer::find();
        }
        let Some((e, (ids, now))) = explorer.as_ref().and_then(|e| Some((e, e.look()?))) else {
            set(Desks::default());
            list.lock().map(|mut l| l.clear()).ok();
            round += 1;
            continue;
        };
        let old = out.lock().map_or(Desks::default(), |s| *s);
        let mut d = Desks { count: ids.len(), now, ..old };
        let busy = job.is_some();
        // Also when the user got here in another way, such as Task View.
        if games.look(ids[now], full_in_front().filter(|w| e.desk_of(*w) == Some(ids[now])), Instant::now())
            && !busy
            && let Some(w) = games.take(ids[now]).filter(|w| down(*w))
        {
            win::bring(w);
            games.back = Some((ids[now], w, Instant::now()));
        }
        if let Some((desk, w, when)) = games.back {
            if desk != ids[now] || busy || when.elapsed() > Duration::from_millis(1500) {
                games.back = None;
            } else if when.elapsed() > Duration::from_millis(250) && down(w) {
                games.back = None;
                win::bring(w);
            }
        }
        if let Some(j) = job {
            let (n, windows, first) = match j {
                Do::Go(n) => (Some(n), vec![], None),
                Do::Take(w, n) => (Some(n), w.clone(), w.first().copied()),
                Do::Show(w) => (e.desk_of(w).and_then(|g| ids.iter().position(|i| *i == g)), vec![], Some(w)),
            };
            if let Some(n) = n
                && let Some(id) = e.go(n, &windows)
            {
                d.now = n;
                // Before the focus moves, because then the bar looks.
                set(d);
                games.look(id, None, Instant::now());
                // The game that was in front here, unless something else is wanted.
                let game = if first.is_none() { games.take(id).filter(|w| down(*w)) } else { None };
                e.focus(id, first.or(game));
                games.back = game.map(|w| (id, w, Instant::now()));
            }
        }
        if busy || round % 3 == 0 {
            if let Some((ids, now)) = e.look() {
                let mut all = e.places(&ids);
                for (w, _) in all.iter().filter(|p| p.1 == now) {
                    if win::is_app_window(*w) { ghosts.remove(w) } else { ghosts.insert(*w) };
                }
                ghosts.retain(|g| all.iter().any(|p| p.0 == *g));
                all.retain(|p| !ghosts.contains(&p.0));
                d = Desks { count: ids.len(), now, used: used(&all) };
                if let Ok(mut l) = list.lock() {
                    *l = all;
                }
            }
        }
        set(d);
        round += 1;
    }
}

const SHELL: Guid = Guid(0xc2f03a33, 0x21f5, 0x47fa, [0xb4, 0xbb, 0x15, 0x63, 0x62, 0xa2, 0xf2, 0x39]);
const SERVICES: Guid = Guid(0x6d5140c1, 0x7436, 0x11ce, [0x80, 0x34, 0x00, 0xaa, 0x00, 0x60, 0x09, 0xfa]);
const DESKS: Guid = Guid(0xc5e0cdca, 0x7b6e, 0x41b2, [0x9f, 0xc4, 0xd9, 0x39, 0x75, 0xcc, 0x46, 0x7b]);
const IDESKS: Guid = Guid(0x53f5ca0b, 0x158f, 0x4124, [0x90, 0x0c, 0x05, 0x71, 0x58, 0x06, 0x0b, 0x27]);
const IDESK: Guid = Guid(0x3f07f4be, 0xb107, 0x441a, [0xaf, 0x0f, 0x39, 0xd8, 0x25, 0x29, 0x07, 0x2c]);
const VIEWS: Guid = Guid(0x1841c6d7, 0x4f9d, 0x42c0, [0xaf, 0x41, 0x87, 0x47, 0x53, 0x8f, 0x10, 0xe5]);
/// The part that is public: which desktop a window is on.
const PUBLIC: Guid = Guid(0xaa509086, 0x5ca9, 0x4c25, [0x8f, 0x95, 0x58, 0x9d, 0x3c, 0x07, 0xb4, 0x8a]);
const IPUBLIC: Guid = Guid(0xa5cd92ff, 0x29be, 0x454c, [0x8d, 0x04, 0xd8, 0x28, 0x79, 0xfb, 0x3f, 0x1b]);

struct Explorer {
    desks: Com,
    views: Com,
    public: Com,
}

use crate::sound::made;

// SAFETY, for all of it: the numbers are places in the function tables of
// Windows 11 24H2 and 25H2, checked by the ids above and the build number;
// 0 to 2 are always the same three. Every object is owned by its `Com`.
impl Explorer {
    fn find() -> Option<Self> {
        unsafe {
            // 4 = it lives in another program.
            let shell = made(|p| win::CoCreateInstance(&SHELL, null_mut(), 4, &SERVICES, p))?;
            let service = |id: &Guid, kind: &Guid| made(|p| (shell.f::<extern "system" fn(Ptr, *const Guid, *const Guid, *mut Ptr) -> i32>(3))(shell.0, id, kind, p));
            Some(Self { desks: service(&DESKS, &IDESKS)?, views: service(&VIEWS, &VIEWS)?, public: made(|p| win::CoCreateInstance(&PUBLIC, null_mut(), 1, &IPUBLIC, p))? })
        }
    }

    fn id(desk: &Com) -> Option<Guid> {
        let mut g = Guid::default();
        (unsafe { (desk.f::<extern "system" fn(Ptr, *mut Guid) -> i32>(4))(desk.0, &mut g) } >= 0).then_some(g)
    }

    fn all(&self) -> Option<Vec<(Com, Guid)>> {
        unsafe {
            let list = made(|p| (self.desks.f::<extern "system" fn(Ptr, *mut Ptr) -> i32>(7))(self.desks.0, p))?;
            let mut n = 0u32;
            if (list.f::<extern "system" fn(Ptr, *mut u32) -> i32>(3))(list.0, &mut n) < 0 {
                return None;
            }
            (0..n.min(64)).map(|i| made(|p| (list.f::<extern "system" fn(Ptr, u32, *const Guid, *mut Ptr) -> i32>(4))(list.0, i, &IDESK, p)).and_then(|d| Self::id(&d).map(|g| (d, g)))).collect()
        }
    }

    /// The desktops in order, and which one is in use.
    fn look(&self) -> Option<(Vec<Guid>, usize)> {
        let now = made(|p| unsafe { (self.desks.f::<extern "system" fn(Ptr, *mut Ptr) -> i32>(6))(self.desks.0, p) })?;
        let now = Self::id(&now)?;
        let ids: Vec<Guid> = self.all()?.into_iter().map(|d| d.1).collect();
        let at = ids.iter().position(|g| *g == now)?;
        Some((ids, at))
    }

    fn desk_of(&self, w: H) -> Option<Guid> {
        let mut g = Guid::default();
        (unsafe { (self.public.f::<extern "system" fn(Ptr, H, *mut Guid) -> i32>(4))(self.public.0, w, &mut g) } >= 0).then_some(g)
    }

    fn places(&self, ids: &[Guid]) -> Places {
        win::windows().into_iter().filter(|w| win::is_app(*w) && win::class(*w) != "Windows.UI.Core.CoreWindow").filter_map(|w| Some((w, self.desk_of(w)?))).filter_map(|(w, g)| Some((w, ids.iter().position(|i| *i == g)?))).collect()
    }

    fn make(&self) -> Option<Com> {
        made(|p| unsafe { (self.desks.f::<extern "system" fn(Ptr, *mut Ptr) -> i32>(11))(self.desks.0, p) })
    }

    fn put(&self, w: H, desk: &Com) -> bool {
        unsafe {
            let Some(view) = made(|p| (self.views.f::<extern "system" fn(Ptr, H, *mut Ptr) -> i32>(6))(self.views.0, w, p)) else { return false };
            (self.desks.f::<extern "system" fn(Ptr, Ptr, Ptr) -> i32>(4))(self.desks.0, view.0, desk.0) >= 0
        }
    }

    /// Goes to the nth desktop with these windows, and makes it if needed.
    fn go(&self, n: usize, windows: &[H]) -> Option<Guid> {
        let mut all = self.all()?;
        while all.len() <= n.min(MOST - 1) {
            let d = self.make()?;
            let g = Self::id(&d)?;
            all.push((d, g));
        }
        let (desk, id) = all.get(n)?;
        for w in windows {
            self.put(*w, desk);
        }
        (unsafe { (self.desks.f::<extern "system" fn(Ptr, Ptr) -> i32>(9))(self.desks.0, desk.0) } >= 0).then_some(*id)
    }

    /// The keyboard follows: to `first`, or to the window used last there.
    /// Otherwise what you type would still go to a window you can't see.
    fn focus(&self, desk: Guid, first: Option<H>) {
        let here = |w: H| win::is_app(w) && self.desk_of(w) == Some(desk);
        std::thread::sleep(Duration::from_millis(30));
        // SAFETY: plain queries.
        let (front, small) = (unsafe { win::GetForegroundWindow() }, |w| unsafe { win::IsIconic(w) } != 0);
        if first.is_none() && here(front) && !small(front) {
            return;
        }
        // From front to back, which is also the order they were used in.
        let to = first.or_else(|| win::windows().into_iter().find(|w| here(*w) && !small(*w))).or_else(|| win::find_all("Progman").first().copied());
        if let Some(w) = to {
            win::bring(w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_are_always_there() {
        let d = |count| Desks { count, now: 0, used: 0b101 };
        assert_eq!([0, 1, 4, 6, 20].map(|n| d(n).shown()), [0, 4, 4, 6, 9]);
        assert_eq!([0, 1, 2].map(|n| d(3).has_windows(n)), [true, false, true]);
    }

    #[test]
    fn games_come_back_the_way_they_were() {
        let (a, b) = (Guid(1, 0, 0, [0; 8]), Guid(2, 0, 0, [0; 8]));
        let (mut g, start) = (Games::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert!(!g.look(a, Some(7), at(0)));
        assert!(g.look(b, None, at(300)) && g.take(b).is_none());
        assert!(g.look(a, None, at(5000)));
        assert_eq!((g.take(a), g.take(a)), (Some(7), None), "once");
        // Down just before the workspace changed: that was the change itself.
        g.look(a, Some(7), at(6000));
        g.look(a, None, at(6300));
        g.look(b, None, at(6600));
        assert_eq!(g.take(a), Some(7));
        // Minimised by the user before leaving: stays so.
        g.look(a, Some(7), at(9000));
        g.look(a, None, at(9900));
        g.look(b, None, at(10200));
        assert_eq!(g.take(a), None);
    }

    /// `GAME` is the window of our own stand-in for a game.
    #[test]
    #[ignore = "needs a stand-in for a game"]
    fn brings_a_game_back() {
        if let Some(w) = std::env::var("GAME").ok().and_then(|g| g.parse().ok()) {
            win::dpi_aware();
            println!("down before {}, full {:?}", down(w), full_in_front());
            win::bring(w);
            std::thread::sleep(Duration::from_millis(1200));
            println!("down after {}, seen as full {}", down(w), full_in_front() == Some(w));
        }
    }

    /// Asks the real Explorer. Moves only a window of its own, adds one
    /// desktop and removes it, and never leaves the one in use.
    #[test]
    #[ignore = "needs a desktop"]
    fn explorer_understands_us() {
        unsafe extern "system" {
            fn CoInitializeEx(r: Ptr, how: u32) -> i32;
        }
        unsafe { CoInitializeEx(null_mut(), 0) };
        let e = Explorer::find().expect("no virtual desktops");
        let (ids, now) = e.look().unwrap();
        for (w, n) in e.places(&ids).iter().filter(|p| p.1 != now) {
            println!("elsewhere: {} on {} {}", win::exe(*w).unwrap_or_default().rsplit('\\').next().unwrap_or(""), n + 1, win::class(*w));
        }
        println!("{} desktops, on {}, used {:b}", ids.len(), now + 1, used(&e.places(&ids)));
        let w = win::create("STATIC", "Sanctum workspace test", 0x0804_0000, win::Rect::new(-3000, 0, 50, 50));
        // SAFETY: our own window. 4 = show without the focus.
        unsafe { win::ShowWindow(w, 4) };
        std::thread::sleep(Duration::from_millis(400));
        let new = e.make().unwrap();
        let id = Explorer::id(&new).unwrap();
        let (more, still) = e.look().unwrap();
        let moved = e.put(w, &new);
        std::thread::sleep(Duration::from_millis(200));
        let on = e.desk_of(w);
        let listed = e.places(&e.look().unwrap().0).contains(&(w, ids.len()));
        let all = e.all().unwrap();
        // The switch, to where we already are.
        let stay = unsafe { (e.desks.f::<extern "system" fn(Ptr, Ptr) -> i32>(9))(e.desks.0, all[now].0.0) };
        // 13 = remove it; what is on it goes to the one given.
        let gone = unsafe { (e.desks.f::<extern "system" fn(Ptr, Ptr, Ptr) -> i32>(13))(e.desks.0, new.0, all[now].0.0) };
        let after = e.look().unwrap();
        unsafe { win::DestroyWindow(w) };
        println!("moved {moved}, stay {stay:x}, removed {gone:x}");
        assert_eq!((more.len(), still, more.last()), (ids.len() + 1, now, Some(&id)));
        assert!(moved && on == Some(id) && listed);
        assert!(stay >= 0 && gone >= 0 && after == (ids, now));
    }
}
