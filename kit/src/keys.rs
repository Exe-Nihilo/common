//! Keyboard shortcuts for all of Windows: names, and a listener for those that
//! Windows has already given away. It runs on a thread of its own, because
//! Windows drops a listener that answers late. Only the shortcuts in its table
//! are acted on; no other key press is stored or passed on to anyone.

use crate::win::*;
use std::sync::{
    Mutex, Once,
    atomic::{AtomicIsize, AtomicU32, Ordering},
};

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

const NAMES: [(u32, &str); 38] = [
    (0x0D, "Enter"),
    (0x20, "Space"),
    (0x09, "Tab"),
    (0x1B, "Esc"),
    (0x08, "Backspace"),
    (0x2E, "Delete"),
    (0x2D, "Insert"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x25, "Left"),
    (0x27, "Right"),
    (0x26, "Up"),
    (0x28, "Down"),
    (0x2C, "PrintScreen"),
    (0x13, "Pause"),
    (0x91, "ScrollLock"),
    (0xB3, "Play"),
    (0xB0, "NextTrack"),
    (0xB1, "PreviousTrack"),
    (0xBE, "."),
    (0xBC, ","),
    (0xBD, "-"),
    (0xBB, "Plus"),
    (0xBF, "/"),
    (0xC0, "`"),
    (0xBA, ";"),
    (0xDE, "'"),
    (0xDB, "["),
    (0xDD, "]"),
    (0xDC, "\\"),
    (0x6A, "Num*"),
    (0x6B, "NumPlus"),
    (0x6D, "Num-"),
    (0x6E, "Num."),
    (0x6F, "Num/"),
    (0x0C, "Clear"),
];

/// `Win+Enter` to (modifiers, key code). Shortcuts without Win, Ctrl or Alt
/// would swallow normal typing, so only F13 to F24 may stand alone.
pub fn parse(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0, None);
    for part in s.split('+').map(|p| p.trim().to_lowercase()) {
        let p = part.as_str();
        match p {
            "win" | "windows" | "super" => mods |= WIN,
            "alt" => mods |= ALT,
            "ctrl" | "control" => mods |= CTRL,
            "shift" => mods |= SHIFT,
            "return" => key = Some(0x0D),
            _ if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => key = Some(p.as_bytes()[0].to_ascii_uppercase() as u32),
            _ => {
                let after = |a: &str| p.strip_prefix(a).and_then(|n| n.parse::<u32>().ok());
                key = Some(match (NAMES.iter().find(|n| n.1.eq_ignore_ascii_case(p)), after("f"), after("num")) {
                    (Some(n), ..) => n.0,
                    (_, Some(n @ 1..=24), _) => 0x6F + n,
                    (.., Some(n @ 0..=9)) => 0x60 + n,
                    _ => return None,
                });
            }
        }
    }
    key.filter(|k| mods & !SHIFT != 0 || (0x7C..=0x87).contains(k)).map(|k| (mods, k))
}

/// The other way round. None for keys without a name here.
pub fn name(mods: u32, key: u32) -> Option<String> {
    let k = match key {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key)?.to_string(),
        0x60..=0x69 => format!("Num{}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => NAMES.iter().find(|n| n.0 == key)?.1.into(),
    };
    let held = [(WIN, "Win+"), (CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+")];
    Some(held.iter().filter(|m| mods & m.0 != 0).map(|m| m.1).collect::<String>() + &k)
}

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// Sends `TOLD` with this number to our window.
    Tell(usize),
    /// Presses these keys instead.
    Press(u32, u32),
    Nothing,
}

/// The message for `Do::Tell`.
pub const TOLD: u32 = 0x8003;
/// While catching: the keys that were pressed, as (modifiers, key).
pub const CAUGHT: u32 = 0x8004;

#[derive(Default)]
struct Engine {
    table: Vec<(u32, u32, Do)>,
    /// What the Windows key does alone. None = the Start menu, as usual.
    alone: Option<Do>,
    catching: bool,
    /// Keys whose press was kept, so their release is kept as well.
    kept: Vec<u32>,
    /// The Windows key is down and nothing else was pressed since.
    lone: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Answer {
    /// Other programs don't get to see this key.
    keep: bool,
    act: Option<Do>,
    caught: bool,
    /// Keeps the Start menu closed when the Windows key is let go. It also
    /// lets this program bring a window to the front.
    mask: bool,
}

impl Engine {
    fn key(&mut self, key: u32, down: bool, mods: u32) -> Answer {
        let is_win = matches!(key, 0x5B | 0x5C);
        if is_win || matches!(key, 0x10..=0x12 | 0xA0..=0xA5) {
            if !is_win {
                self.lone = false;
                return Answer::default();
            }
            if down {
                self.lone = mods == 0 || (mods == WIN && self.lone);
                return Answer::default();
            }
            let act = if self.catching { Some(Do::Nothing) } else { self.alone }.filter(|_| std::mem::take(&mut self.lone));
            return Answer { mask: act.is_some(), act, ..Default::default() };
        }
        if !down {
            let i = self.kept.iter().position(|k| *k == key);
            return Answer { keep: i.map(|i| self.kept.swap_remove(i)).is_some(), ..Default::default() };
        }
        self.lone = false;
        let act = self.table.iter().find(|t| (t.0, t.1) == (mods, key)).map(|t| t.2);
        if !self.catching && act.is_none() {
            return Answer::default();
        }
        // Held down it repeats, but it counts once.
        let first = !self.kept.contains(&key);
        if first {
            self.kept.push(key);
        }
        Answer { keep: true, act: act.filter(|_| first && !self.catching), caught: first && self.catching, mask: first }
    }
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
static START: Once = Once::new();
/// Marks key presses of our own.
const OWN: usize = 0x5A4C_7455;
const PRESS: u32 = 0x8005;

fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    f(ENGINE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// Replaces all shortcuts that are listened for. `w` gets the messages.
pub fn set(w: H, table: Vec<(u32, u32, Do)>, alone: Option<Do>) {
    let any = !table.is_empty() || alone.is_some();
    with(|e| (e.table, e.alone) = (table, alone));
    WINDOW.store(w, Ordering::Relaxed);
    if any {
        listen();
    }
}

/// The next shortcut pressed goes to `w` instead of doing anything.
pub fn catch(w: H, on: bool) {
    with(|e| e.catching = on);
    if on {
        WINDOW.store(w, Ordering::Relaxed);
        listen();
    }
}

fn listen() {
    START.call_once(|| {
        std::thread::spawn(|| {
            // SAFETY: a system-wide keyboard hook, served by this thread's loop
            // for as long as the program runs.
            unsafe {
                THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
                SetWindowsHookExW(13, hook, GetModuleHandleW(std::ptr::null()), 0);
            }
            run_messages(|m, wp, lp| {
                if m == PRESS {
                    press(wp as u32, lp as u32);
                }
            });
        });
    });
}

#[repr(C)]
struct Press {
    key: u32,
    scan: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

fn held(k: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(k) < 0 }
}

extern "system" fn hook(code: i32, wp: usize, lp: isize) -> isize {
    // SAFETY: for code 0 Windows passes this struct.
    unsafe {
        let p = &*(lp as *const Press);
        if code == 0 && p.extra != OWN {
            let mods = held(0x12) as u32 * ALT | held(0x11) as u32 * CTRL | held(0x10) as u32 * SHIFT | (held(0x5B) || held(0x5C)) as u32 * WIN;
            let a = with(|e| e.key(p.key, wp == 0x100 || wp == 0x104, mods));
            if a.mask {
                tap(0xE8);
            }
            let w = WINDOW.load(Ordering::Relaxed);
            if a.caught {
                PostMessageW(w, CAUGHT, mods as usize, p.key as isize);
            }
            match a.act {
                Some(Do::Tell(n)) => drop(PostMessageW(w, TOLD, n, 0)),
                // Not from in here: Windows is still waiting for the answer.
                Some(Do::Press(m, k)) => drop(PostThreadMessageW(THREAD.load(Ordering::Relaxed), PRESS, m as usize, k as isize)),
                _ => {}
            }
            if a.keep {
                return 1;
            }
        }
        CallNextHookEx(0, code, wp, lp)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    kind: usize,
    key: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
    rest: [u32; 2],
}

fn input(key: u32, down: bool) -> Input {
    let far = matches!(key, 0x21..=0x28 | 0x2C..=0x2E | 0x5B | 0x5C | 0xA3 | 0xA5);
    // SAFETY: a plain lookup.
    let scan = unsafe { MapVirtualKeyW(key, 0) } as u16;
    // 1 = keyboard; flags 1 = a key outside the main block, 2 = released.
    Input { kind: 1, key: key as u16, scan, flags: far as u32 | (!down as u32) << 1, time: 0, extra: OWN, rest: [0; 2] }
}

/// All at once, so nothing the fingers do can end up in between.
fn send(v: &[Input]) {
    // SAFETY: the length is that of the list, the size that of one entry.
    unsafe { SendInput(v.len() as u32, v.as_ptr().cast(), size_of::<Input>() as i32) };
}

/// 0xE8 is a key that doesn't exist, so programs ignore it.
fn tap(key: u32) {
    send(&[input(key, true), input(key, false)]);
}

/// Presses a shortcut while other modifiers may still be held down.
fn press(mods: u32, key: u32) {
    let now: Vec<u32> = [0xA2, 0xA3, 0xA4, 0xA5, 0xA0, 0xA1, 0x5B, 0x5C].into_iter().filter(|k| held(*k as i32)).collect();
    let v: Vec<Input> = steps(&now, mods, key).into_iter().map(|(k, down)| input(k, down)).collect();
    send(&v);
}

fn steps(now: &[u32], mods: u32, key: u32) -> Vec<(u32, bool)> {
    let bit = |k: u32| match k {
        0xA2 | 0xA3 => CTRL,
        0xA4 | 0xA5 => ALT,
        0xA0 | 0xA1 => SHIFT,
        _ => WIN,
    };
    let wrong: Vec<u32> = now.iter().copied().filter(|k| mods & bit(*k) == 0).collect();
    let missing: Vec<u32> = [0xA2, 0xA4, 0xA0, 0x5B].into_iter().filter(|k| mods & bit(*k) != 0 && !now.iter().any(|n| bit(*n) == bit(*k))).collect();
    // Alt or Win let go alone would open a menu.
    let mask = |v: &mut Vec<(u32, bool)>| {
        if !wrong.is_empty() {
            v.extend([(0xE8, true), (0xE8, false)]);
        }
    };
    let mut v = vec![];
    mask(&mut v);
    v.extend(wrong.iter().map(|k| (*k, false)));
    v.extend(missing.iter().map(|k| (*k, true)));
    v.extend([(key, true), (key, false)]);
    v.extend(missing.iter().rev().map(|k| (*k, false)));
    // Back to what the fingers are still doing.
    v.extend(wrong.iter().map(|k| (*k, true)));
    mask(&mut v);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_codes_match() {
        assert_eq!(parse("Win+Enter"), Some((8, 13)));
        assert_eq!(parse("ctrl + alt + F12"), Some((3, 0x7B)));
        assert_eq!((parse("k"), parse("shift+k"), parse("win+nope"), parse(""), parse("F5")), (None, None, None, None, None));
        assert_eq!(parse("F13"), Some((0, 0x7C)));
        for key in 0..=0xFF {
            if let Some(n) = name(WIN | SHIFT, key) {
                assert_eq!(parse(&n), Some((WIN | SHIFT, key)), "{n}");
            }
        }
        assert_eq!(name(15, 0x44).as_deref(), Some("Win+Ctrl+Alt+Shift+D"));
        assert_eq!((name(8, 0x5B), name(0, 0xE8)), (None, None));
    }

    #[test]
    fn only_listed_shortcuts_are_kept() {
        const W: u32 = 0x5B;
        let mut e = Engine { table: vec![(WIN, 0x42, Do::Tell(3)), (WIN, 0x44, Do::Nothing)], ..Default::default() };
        assert_eq!(e.key(W, true, 0), Answer::default());
        assert_eq!(e.key(0x42, true, WIN), Answer { keep: true, act: Some(Do::Tell(3)), caught: false, mask: true });
        // Repeats while it's held, then the release.
        assert_eq!(e.key(0x42, true, WIN), Answer { keep: true, ..Default::default() });
        assert!(e.key(0x42, false, WIN).keep && !e.key(0x42, false, WIN).keep);
        assert_eq!(e.key(W, false, WIN), Answer::default());
        // Other modifiers, or none: normal typing.
        for m in [0, SHIFT, WIN | SHIFT, CTRL] {
            assert_eq!(e.key(0x42, true, m), Answer::default());
        }
        assert!(e.key(0x44, true, WIN).keep);
    }

    #[test]
    fn the_windows_key_alone() {
        const W: u32 = 0x5B;
        let mut e = Engine { alone: Some(Do::Tell(0)), ..Default::default() };
        e.key(W, true, 0);
        e.key(W, true, WIN);
        assert_eq!(e.key(W, false, WIN), Answer { act: Some(Do::Tell(0)), mask: true, ..Default::default() });
        // Together with another key, listed or not, it is not alone.
        e.key(W, true, 0);
        e.key(0x44, true, WIN);
        e.key(0x44, false, WIN);
        assert_eq!(e.key(W, false, WIN), Answer::default());
        e.key(W, true, 0);
        e.key(0xA0, true, WIN);
        assert_eq!(e.key(W, false, WIN), Answer::default());
    }

    #[test]
    fn catching_takes_any_shortcut_and_runs_none() {
        let mut e = Engine { table: vec![(WIN, 0x42, Do::Tell(3))], catching: true, ..Default::default() };
        assert_eq!(e.key(0x42, true, WIN), Answer { keep: true, act: None, caught: true, mask: true });
        e.catching = false;
        // Let go after the catching ended: still ours.
        assert!(e.key(0x42, false, WIN).keep);
    }

    #[test]
    fn other_modifiers_step_aside() {
        // Win+Q stands for Alt+F4.
        assert_eq!(steps(&[0x5C], ALT, 0x73), [(0xE8, true), (0xE8, false), (0x5C, false), (0xA4, true), (0x73, true), (0x73, false), (0xA4, false), (0x5C, true), (0xE8, true), (0xE8, false)]);
        // Win+Q for Win+D: nothing to change but the letter.
        assert_eq!(steps(&[0x5B], WIN, 0x44), [(0x44, true), (0x44, false)]);
        assert_eq!(size_of::<Input>(), 40);
    }

    /// Presses real keys, though only ones no keyboard has.
    #[test]
    #[ignore = "presses keys"]
    fn shortcuts_arrive() {
        extern "system" fn proc(w: H, m: u32, wp: usize, lp: isize) -> isize {
            if m == TOLD {
                GOT.fetch_add(1 << (8 * wp), Ordering::Relaxed);
            }
            // SAFETY: the default for everything else.
            unsafe { DefWindowProcW(w, m, wp, lp) }
        }
        static GOT: AtomicU32 = AtomicU32::new(0);
        register("SanctumKeyTest", proc);
        let w = create("SanctumKeyTest", "", 0, Rect::default());
        // F20 presses Ctrl+Shift+F22, which our own mark keeps from the table.
        set(w, vec![(CTRL, 0x7E, Do::Tell(0)), (CTRL, 0x83, Do::Press(CTRL | SHIFT, 0x85)), (CTRL | SHIFT, 0x85, Do::Tell(1))], None);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let other = |k: u8, up: u32| unsafe { keybd_event(k, 0, up, 0) };
        for (k, up) in [(0xA2, 0), (0x7E, 0), (0x7E, 2), (0x83, 0), (0x83, 2), (0xA2, 2)] {
            other(k, up);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let end = std::time::Instant::now() + std::time::Duration::from_millis(400);
        while std::time::Instant::now() < end {
            pump();
        }
        assert_eq!(GOT.load(Ordering::Relaxed), 1);
        assert!([0x10, 0x11, 0x12, 0x5B].iter().all(|k| !held(*k)), "a key is stuck");
    }
}
