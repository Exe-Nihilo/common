//! Sound devices and the volume of single apps. Windows keeps moving these
//! settings around, but the interfaces behind them have not changed in years.

use crate::win::*;
use std::ptr::{null, null_mut};

const ENUMERATOR: Guid = Guid(0xbcde0395, 0xe52f, 0x467c, [0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e]);
const IENUMERATOR: Guid = Guid(0xa95664d2, 0x9614, 0x4f35, [0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6]);
const LEVEL: Guid = Guid(0x5cdf2c82, 0x841e, 0x4546, [0x97, 0x22, 0x0c, 0xf7, 0x40, 0x78, 0x22, 0x9a]);
const SESSIONS: Guid = Guid(0x77aa99a0, 0x1bd6, 0x484f, [0x8b, 0xc7, 0x2c, 0x65, 0x4c, 0x9a, 0x9b, 0x6f]);
const SESSION2: Guid = Guid(0xbfb7ff88, 0x7239, 0x4fc9, [0x8f, 0xa2, 0x07, 0xc9, 0x50, 0xbe, 0x9c, 0x6d]);
const APP_LEVEL: Guid = Guid(0x87ce5498, 0x68d6, 0x44e5, [0x92, 0x15, 0x6d, 0xa4, 0x7e, 0xf8, 0x83, 0xd8]);
const METER: Guid = Guid(0xc02216f6, 0x8c67, 0x4b5b, [0x9d, 0x00, 0xd0, 0x08, 0xe7, 0x3e, 0x00, 0x64]);
const POLICY: Guid = Guid(0x870af99c, 0x171d, 0x4f9e, [0xaf, 0x0d, 0xe6, 0x3d, 0xf4, 0x0c, 0x2b, 0xc9]);
const IPOLICY: Guid = Guid(0xf8679f50, 0x850a, 0x41cf, [0x9c, 0x72, 0x43, 0x0f, 0x29, 0x02, 0x90, 0xc8]);
const NAME: PropKey = PropKey(Guid(0xa45c254e, 0xdf1c, 0x4efd, [0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0]), 14);

pub(crate) type Make = extern "system" fn(Ptr, *const Guid, u32, Ptr, *mut Ptr) -> i32;
type Ask = extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32;

/// Runs a call that hands out an object.
pub(crate) fn made(f: impl FnOnce(*mut Ptr) -> i32) -> Option<Com> {
    let mut p = null_mut();
    let ok = f(&mut p) >= 0;
    (ok && !p.is_null()).then(|| Com(p))
}

fn create_com(class: &Guid, iid: &Guid) -> Option<Com> {
    // SAFETY: both ids are live, the result is checked. 23 = any kind of server.
    made(|p| unsafe { CoCreateInstance(class, null_mut(), 23, iid, p) })
}

pub(crate) fn main_device(input: bool) -> Option<Com> {
    let e = create_com(&ENUMERATOR, &IENUMERATOR)?;
    // SAFETY: entry 4 is GetDefaultAudioEndpoint.
    made(|p| unsafe { (e.f::<extern "system" fn(Ptr, i32, i32, *mut Ptr) -> i32>(4))(e.0, input as i32, 1, p) })
}

fn devices() -> Vec<Com> {
    let Some(e) = create_com(&ENUMERATOR, &IENUMERATOR) else { return vec![] };
    // SAFETY: entry 3 is EnumAudioEndpoints (0 = outputs, 1 = active ones);
    // of the list, entry 3 is GetCount and 4 is Item.
    unsafe {
        let Some(l) = made(|p| (e.f::<extern "system" fn(Ptr, i32, u32, *mut Ptr) -> i32>(3))(e.0, 0, 1, p)) else { return vec![] };
        let mut n = 0u32;
        (l.f::<extern "system" fn(Ptr, *mut u32) -> i32>(3))(l.0, &mut n);
        (0..n).filter_map(|i| made(|p| (l.f::<extern "system" fn(Ptr, u32, *mut Ptr) -> i32>(4))(l.0, i, p))).collect()
    }
}

pub(crate) fn id(d: &Com) -> Option<String> {
    let mut p = null_mut();
    // SAFETY: entry 5 is GetId; `take` frees the string.
    unsafe {
        (d.f::<extern "system" fn(Ptr, *mut *mut u16) -> i32>(5))(d.0, &mut p);
        take(p)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub main: bool,
}

/// Speakers, headphones and so on.
pub fn outputs() -> Vec<Output> {
    let main = main_device(false).as_ref().and_then(id);
    devices()
        .iter()
        .filter_map(|d| {
            // SAFETY: entry 4 is OpenPropertyStore, 0 = read only.
            let s = made(|p| unsafe { (d.f::<extern "system" fn(Ptr, u32, *mut Ptr) -> i32>(4))(d.0, 0, p) })?;
            let id = id(d)?;
            Some(Output { name: prop_text(&s, &NAME)?, main: main.as_ref() == Some(&id), id })
        })
        .collect()
}

/// Sends the sound of all apps to another device.
pub fn use_output(id: &str) -> bool {
    let Some(p) = create_com(&POLICY, &IPOLICY) else { return false };
    let id = wide(id);
    // SAFETY: entry 13 is SetDefaultEndpoint. The three roles are system
    // sounds, music and calls. Not documented, but the same since Windows 7.
    (0..3).all(|role| unsafe { (p.f::<extern "system" fn(Ptr, *const u16, i32) -> i32>(13))(p.0, id.as_ptr(), role) } >= 0)
}

/// The volume of a whole device. Looked up every time, so it follows the
/// current device.
pub struct Volume(Com);

impl Volume {
    pub fn get() -> Option<Self> {
        Self::of(false)
    }
    pub fn microphone() -> Option<Self> {
        Self::of(true)
    }
    fn of(input: bool) -> Option<Self> {
        let d = main_device(input)?;
        // SAFETY: entry 3 of a device is Activate.
        made(|p| unsafe { (d.f::<Make>(3))(d.0, &LEVEL, 23, null_mut(), p) }).map(Self)
    }
    /// (0..=100, muted)
    pub fn read(&self) -> (u32, bool) {
        let (mut v, mut m) = (0f32, 0i32);
        // SAFETY: entries 9 and 15 are GetMasterVolumeLevelScalar and GetMute.
        unsafe {
            (self.0.f::<extern "system" fn(Ptr, *mut f32) -> i32>(9))(self.0.0, &mut v);
            (self.0.f::<extern "system" fn(Ptr, *mut i32) -> i32>(15))(self.0.0, &mut m);
        }
        ((v * 100.0).round() as u32, m != 0)
    }
    pub fn set(&self, percent: u32) {
        // SAFETY: entry 7 is SetMasterVolumeLevelScalar.
        unsafe { (self.0.f::<extern "system" fn(Ptr, f32, *const Guid) -> i32>(7))(self.0.0, percent.min(100) as f32 / 100.0, null()) };
    }
    pub fn mute(&self, on: bool) {
        // SAFETY: entry 14 is SetMute.
        unsafe { (self.0.f::<extern "system" fn(Ptr, i32, *const Guid) -> i32>(14))(self.0.0, on as i32, null()) };
    }
}

/// An app that has sound open.
#[derive(Clone, Debug, PartialEq)]
pub struct AppSound {
    /// The program, or empty for Windows' own sounds.
    pub program: String,
    pub percent: u32,
    pub muted: bool,
}

/// Goes through every app's sound on every device.
fn sessions(mut each: impl FnMut(&str, &Com)) {
    for d in devices() {
        // SAFETY: Activate, then entry 5 of the manager is GetSessionEnumerator,
        // whose entries 3 and 4 are GetCount and GetSession. Of a session,
        // entry 0 is QueryInterface, 3 GetState (2 = gone), 14 GetProcessId and
        // 15 IsSystemSoundsSession (0 = yes).
        unsafe {
            let Some(m) = made(|p| (d.f::<Make>(3))(d.0, &SESSIONS, 23, null_mut(), p)) else { continue };
            let Some(l) = made(|p| (m.f::<extern "system" fn(Ptr, *mut Ptr) -> i32>(5))(m.0, p)) else { continue };
            let mut n = 0i32;
            (l.f::<extern "system" fn(Ptr, *mut i32) -> i32>(3))(l.0, &mut n);
            for i in 0..n {
                let Some(s) = made(|p| (l.f::<extern "system" fn(Ptr, i32, *mut Ptr) -> i32>(4))(l.0, i, p)) else { continue };
                let Some(c) = made(|p| (s.f::<Ask>(0))(s.0, &SESSION2, p)) else { continue };
                let Some(v) = made(|p| (s.f::<Ask>(0))(s.0, &APP_LEVEL, p)) else { continue };
                let (mut state, mut pid) = (0i32, 0u32);
                (c.f::<extern "system" fn(Ptr, *mut i32) -> i32>(3))(c.0, &mut state);
                (c.f::<extern "system" fn(Ptr, *mut u32) -> i32>(14))(c.0, &mut pid);
                let system = (c.f::<extern "system" fn(Ptr) -> i32>(15))(c.0) == 0;
                if state == 2 {
                    continue;
                }
                match process_file(pid) {
                    _ if system => each("", &v),
                    Some(p) => each(&p, &v),
                    None => {}
                }
            }
        }
    }
}

/// One entry per program, however many sounds it has open.
pub fn apps() -> Vec<AppSound> {
    let mut v: Vec<AppSound> = vec![];
    sessions(|program, s| {
        let (mut level, mut muted) = (0f32, 0i32);
        // SAFETY: entries 4 and 6 are GetMasterVolume and GetMute.
        unsafe {
            (s.f::<extern "system" fn(Ptr, *mut f32) -> i32>(4))(s.0, &mut level);
            (s.f::<extern "system" fn(Ptr, *mut i32) -> i32>(6))(s.0, &mut muted);
        }
        let now = AppSound { program: program.into(), percent: (level * 100.0).round() as u32, muted: muted != 0 };
        match v.iter_mut().find(|a| a.program.eq_ignore_ascii_case(program)) {
            // The loudest one counts, and muted means all of them.
            Some(a) => (a.percent, a.muted) = (a.percent.max(now.percent), a.muted && now.muted),
            None => v.push(now),
        }
    });
    v
}

fn peak(m: &Com) -> f32 {
    let mut v = 0f32;
    // SAFETY: entry 3 is GetPeakValue.
    unsafe { (m.f::<extern "system" fn(Ptr, *mut f32) -> i32>(3))(m.0, &mut v) };
    v
}

/// How loud everything together is right now, from 0 to 1.
pub fn level() -> f32 {
    // SAFETY: entry 3 of a device is Activate.
    main_device(false).and_then(|d| made(|p| unsafe { (d.f::<Make>(3))(d.0, &METER, 23, null_mut(), p) })).map_or(0.0, |m| peak(&m))
}

/// The program behind a media player that Windows only gives an id for.
pub struct Player {
    pub program: String,
    pub percent: u32,
    pub muted: bool,
    meters: Vec<Com>,
}

impl Player {
    /// How loud it is right now, from 0 to 1, before its own volume.
    pub fn level(&self) -> f32 {
        self.meters.iter().map(peak).fold(0.0, f32::max)
    }
}

/// Whether a player's id can stand for this program. Ids are the name of the
/// program, a Store app, or the program and a web app in it.
fn plays_as(id: &str, program: &str) -> bool {
    let (id, program) = (id.to_lowercase(), program.to_lowercase());
    let stem = |s: &str| s.rsplit('\\').next().unwrap_or(s).trim_end_matches(".exe").to_owned();
    let file = stem(&program);
    if file.is_empty() || id.is_empty() {
        return false;
    }
    // Firefox goes by a number.
    if id.starts_with("308046b0af4a39cb") {
        return file == "firefox";
    }
    if let Some((package, app)) = id.split_once('!') {
        let name = package.rsplit_once('_').map_or(package, |p| p.0);
        return app == file || program.contains(&format!("\\{name}_"));
    }
    stem(&id) == file || id.starts_with(&format!("{file}.")) || (file == "msedge" && id.starts_with("msedge"))
}

pub fn player(id: &str) -> Option<Player> {
    let mut found: Option<Player> = None;
    sessions(|program, s| {
        if !plays_as(id, program) || found.as_ref().is_some_and(|f| !f.program.eq_ignore_ascii_case(program)) {
            return;
        }
        let (mut level, mut muted) = (0f32, 0i32);
        // SAFETY: entries 4 and 6 are GetMasterVolume and GetMute; every
        // session also has a meter.
        let meter = unsafe {
            (s.f::<extern "system" fn(Ptr, *mut f32) -> i32>(4))(s.0, &mut level);
            (s.f::<extern "system" fn(Ptr, *mut i32) -> i32>(6))(s.0, &mut muted);
            made(|p| (s.f::<Ask>(0))(s.0, &METER, p))
        };
        let f = found.get_or_insert_with(|| Player { program: program.into(), percent: 0, muted: true, meters: vec![] });
        f.percent = f.percent.max((level * 100.0).round() as u32);
        f.muted &= muted != 0;
        f.meters.extend(meter);
    });
    found
}

pub fn set_app(program: &str, percent: Option<u32>, muted: Option<bool>) {
    sessions(|p, s| {
        if !p.eq_ignore_ascii_case(program) {
            return;
        }
        // SAFETY: entries 3 and 5 are SetMasterVolume and SetMute.
        unsafe {
            if let Some(v) = percent {
                (s.f::<extern "system" fn(Ptr, f32, *const Guid) -> i32>(3))(s.0, v.min(100) as f32 / 100.0, null());
            }
            if let Some(m) = muted {
                (s.f::<extern "system" fn(Ptr, i32, *const Guid) -> i32>(5))(s.0, m as i32, null());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_found_by_their_id() {
        let brave = r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe";
        for id in ["Brave", "Brave._crx_cinhimbnkkaeohfgghhkl", "brave.exe"] {
            assert!(plays_as(id, brave), "{id}");
        }
        let store = r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.2.3_x64__zpdnekdrzrea0\Spotify.exe";
        assert!(plays_as("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", store) && plays_as("Spotify.exe", store));
        assert!(plays_as("308046B0AF4A39CB", r"C:\Firefox\firefox.exe") && plays_as("MSEdge", r"C:\msedge.exe"));
        assert!(!plays_as("Spotify.exe", brave) && !plays_as("Brave", store) && !plays_as("", brave) && !plays_as("x", ""));
    }

    /// Changes nothing: everything is set to what it already is.
    #[test]
    fn real_devices_and_apps_answer() {
        unsafe { CoInitializeEx(null_mut(), 2) };
        let o = outputs();
        println!("{o:?}\n{:?}", apps());
        if let Some(m) = o.iter().find(|o| o.main) {
            assert!(!m.name.is_empty() && use_output(&m.id));
            assert_eq!(outputs(), o);
        }
        let before = apps();
        if let Some(a) = before.first() {
            set_app(&a.program, Some(a.percent), Some(a.muted));
            assert_eq!(apps().iter().find(|b| b.program == a.program), Some(a));
        }
    }
}
