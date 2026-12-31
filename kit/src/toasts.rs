//! Notifications of any program that are still in Windows' list: the ones
//! nobody clicked or closed. A thread of its own asks for them, because
//! Windows tells only packaged programs when there is a new one. What they
//! open, their buttons and pictures are only in Windows' database.
//!
//! Snipping Tool takes its own ones back after a moment. Those are kept here.

use crate::{fileops::local_time, gfx, media::{Cover, factory, get, later, made, object, string}, win::{self, *}};
use std::{
    path::Path,
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

const STATICS: Guid = Guid(0xff6123cf, 0x4386, 0x4aa3, [0xb7, 0x3d, 0xb8, 0x04, 0xe5, 0xb6, 0x3b, 0x23]);
const LISTENER: &str = "Windows.UI.Notifications.Management.UserNotificationListener";
const CALLBACK: Guid = Guid(0x53e31837, 0x6600, 0x4a81, [0x93, 0x95, 0x75, 0xcf, 0xfe, 0x74, 0x6f, 0x94]);
/// Do not disturb. Not a public part of Windows.
const QUIET: Guid = Guid(0xf53321fa, 0x34f8, 0x4b7f, [0xb9, 0xa3, 0x36, 0x18, 0x77, 0xcb, 0x94, 0xcf]);
const IQUIET: Guid = Guid(0x6bff4732, 0x81ec, 0x4ffb, [0xae, 0x67, 0xb6, 0xc1, 0xbc, 0x29, 0x63, 0x1f]);

/// Snipping Tool.
const SNIPS: &str = "Microsoft.ScreenSketch_8wekyb3d8bbwe!App";
const EDIT: &str = "ms-screensketch:edit?";
/// As many snips are kept, for as long as Windows keeps notifications.
const KEEP: usize = 20;
const DAYS: i64 = 3 * 24 * 3600;

/// Differs after any change to the list.
const CHANGES: &str = "select count(*), max([Order]), total(Id), total(DataVersion) from Notification where Type = 'toast'";
const ROWS: &str = "select Id, DataVersion from Notification where Type = 'toast'";

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(file: *const u8, db: *mut Ptr, flags: i32, vfs: *const u8) -> i32;
    fn sqlite3_prepare_v2(db: Ptr, sql: *const u8, n: i32, s: *mut Ptr, rest: *mut *const u8) -> i32;
    fn sqlite3_step(s: Ptr) -> i32;
    fn sqlite3_column_count(s: Ptr) -> i32;
    fn sqlite3_column_blob(s: Ptr, i: i32) -> *const u8;
    fn sqlite3_column_bytes(s: Ptr, i: i32) -> i32;
    fn sqlite3_finalize(s: Ptr) -> i32;
    fn sqlite3_close_v2(db: Ptr) -> i32;
}
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetDpiForSystem() -> u32;
}
#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CoAllowSetForegroundWindow(p: Ptr, reserved: Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
}

/// What a click does.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Open {
    /// Opens the program and nothing more.
    #[default]
    App,
    Link(String),
    /// Tells the program these words, which only it understands.
    Tell(String),
    /// Takes the notification away.
    Dismiss,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub title: String,
    pub open: Open,
    /// The text it wants typed first, by its name.
    pub asks: Option<String>,
}

/// A snip, and all that is needed to show it again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub at: i64,
    pub link: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toast {
    pub id: u32,
    /// The program's name, and the id Windows starts it by.
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub text: String,
    /// Seconds since 1970.
    pub at: i64,
    /// The same in local time: year, month, day, day of the week, hour, minute.
    pub local: [u16; 6],
    pub open: Open,
    pub buttons: Vec<Button>,
    /// What its fields start with.
    pub fields: Vec<(String, String)>,
    pub picture: Option<Cover>,
    /// The file of a snip.
    pub file: String,
    /// Goes up when the program changes what it says.
    pub version: i64,
    /// The database didn't have it yet.
    pub bare: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Newest first.
    pub all: Vec<Toast>,
    /// The privacy settings of Windows don't let programs read them.
    pub refused: bool,
    /// Do not disturb, if this Windows lets us know.
    pub quiet: Option<bool>,
    pub kept: Vec<Kept>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Remove(u32),
    /// All of one program.
    App(String),
    Clear,
    Quiet(bool),
}

pub struct Toasts {
    /// Counts the changes.
    state: Arc<Mutex<(u64, State)>>,
    to: Sender<Do>,
    only_look: bool,
}

impl Toasts {
    /// Starts with the snips kept last time. With `only_look` nothing in
    /// Windows is changed.
    pub fn start(kept: Vec<Kept>, only_look: bool) -> Self {
        let state = Arc::new(Mutex::new((0, State::default())));
        let (to, from) = channel();
        let shared = state.clone();
        std::thread::spawn(move || {
            // SAFETY: each thread that uses COM has to start it; 0 = shared
            // by all threads, so that nothing here waits for a window.
            unsafe { CoInitializeEx(null_mut(), 0) };
            work(&shared, &from, kept);
        });
        Self { state, to, only_look }
    }
    /// The list, if it changed since `seen`.
    pub fn read(&self, seen: &mut u64) -> Option<State> {
        let s = self.state.lock().ok()?;
        (std::mem::replace(seen, s.0) != s.0).then(|| s.1.clone())
    }
    pub fn act(&self, d: Do) {
        if !self.only_look {
            let _ = self.to.send(d);
        }
    }
    /// A click on it or one of its buttons, as in Windows' own list. Off to
    /// the side, because programs may have to start first.
    pub fn press(&self, t: &Toast, button: Option<usize>, text: String) {
        let (t, to, only_look) = (t.clone(), self.to.clone(), self.only_look);
        // SAFETY: a plain call: whoever opens next may come to the front.
        unsafe { AllowSetForegroundWindow(u32::MAX) };
        std::thread::spawn(move || {
            // SAFETY: as in `start`.
            unsafe { CoInitializeEx(null_mut(), 0) };
            // One that only opened its program stays, to be read. So do snips.
            if press(&t, button, text) && t.file.is_empty() && !only_look {
                let _ = to.send(Do::Remove(t.id));
            }
        });
    }
}

/// True when the program got to know what was clicked.
fn press(t: &Toast, button: Option<usize>, text: String) -> bool {
    let b = button.and_then(|n| t.buttons.get(n));
    let told = match b.map_or(&t.open, |b| &b.open) {
        Open::Dismiss => return true,
        Open::Link(l) => return win::open(l, ""),
        Open::Tell(words) => {
            let mut fields = t.fields.clone();
            if let Some(name) = b.and_then(|b| b.asks.as_ref()) {
                fields.retain(|f| f.0 != *name);
                fields.push((name.clone(), text));
            }
            tell(&t.app_id, words, &fields)
        }
        Open::App => false,
    };
    if !told {
        win::open(&format!("shell:AppsFolder\\{}", t.app_id), "");
    }
    told
}

fn tell(app: &str, words: &str, fields: &[(String, String)]) -> bool {
    let Some(class) = toast_activator(app) else { return false };
    let texts: Vec<[Vec<u16>; 2]> = fields.iter().map(|f| [wide(&f.0), wide(&f.1)]).collect();
    let data: Vec<[*const u16; 2]> = texts.iter().map(|t| [t[0].as_ptr(), t[1].as_ptr()]).collect();
    let (app, words) = (wide(app), wide(words));
    // SAFETY: all texts outlive the call. 4 = the program itself, started if
    // needed; 3 is Activate, the only entry of its own.
    unsafe {
        let Some(c) = made(|p| CoCreateInstance(&class, null_mut(), 4, &CALLBACK, p)) else { return false };
        CoAllowSetForegroundWindow(c.0, null_mut());
        (c.f::<extern "system" fn(Ptr, *const u16, *const u16, *const [*const u16; 2], u32) -> i32>(3))(c.0, app.as_ptr(), words.as_ptr(), data.as_ptr(), data.len() as u32) >= 0
    }
}

fn unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn work(shared: &Mutex<(u64, State)>, from: &Receiver<Do>, mut kept: Vec<Kept>) {
    let mut listener = None;
    let (mut known, mut live, mut last) = (State::default(), State::default(), None);
    let mut turn = 0u32;
    loop {
        if listener.is_none() {
            // SAFETY: 6 is the only entry of its own, Current.
            listener = factory(LISTENER, &STATICS).and_then(|f| unsafe { object(&f, 6) });
        }
        // Asking the database is cheap, so a short visit isn't missed.
        let changes = ask(CHANGES);
        let waits = live.all.iter().any(|t| t.bare && unix() - t.at < 60);
        if changes != last || waits || turn % 25 == 0 || (changes.is_none() && turn % 5 == 0) {
            if let Some(new) = listener.as_ref().and_then(|l| look(l, &live.all, &ask(ROWS))) {
                live = new;
                last = changes;
            }
        }
        if turn % 5 == 0 {
            live.quiet = quiet();
        }
        turn = turn.wrapping_add(1);
        for t in &live.all {
            if let Some(k) = snip(t).filter(|k| !kept.contains(k)) {
                kept.push(k);
            }
        }
        kept.sort_by_key(|k| std::cmp::Reverse(k.at));
        kept.truncate(KEEP);
        kept.retain(|k| unix() - k.at < DAYS && Path::new(&k.file).is_file());
        let mut new = live.clone();
        for k in kept.iter().filter(|k| !live.all.iter().any(|t| t.at == k.at && t.file == k.file)) {
            new.all.push(known.all.iter().find(|t| t.id == own_id(k) && t.file == k.file).cloned().unwrap_or_else(|| again(k)));
        }
        new.all.sort_by_key(|t| std::cmp::Reverse((t.at, t.id)));
        new.kept = kept.clone();
        if new != known {
            known = new;
            if let Ok(mut s) = shared.lock() {
                *s = (s.0 + 1, known.clone());
            }
        }
        match from.recv_timeout(Duration::from_millis(400)) {
            Ok(d) => {
                let gone = |t: &Toast| match &d {
                    Do::Remove(id) => t.id == *id,
                    Do::App(a) => t.app_id == *a,
                    Do::Clear => true,
                    Do::Quiet(_) => false,
                };
                for t in known.all.iter().filter(|t| gone(t)) {
                    kept.retain(|k| (k.at, &k.file) != (t.at, &t.file));
                    if let Some(l) = listener.as_ref().filter(|_| live.all.iter().any(|o| o.id == t.id)) {
                        // SAFETY: 13 is RemoveNotification.
                        unsafe { (l.f::<extern "system" fn(Ptr, u32) -> i32>(13))(l.0, t.id) };
                    }
                }
                live.all.retain(|t| !gone(t));
                if let Do::Quiet(on) = d {
                    set_quiet(on);
                }
                (last, turn) = (None, 0);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn quiet_settings() -> Option<Com> {
    // SAFETY: a plain request for an object. 23 = wherever it runs.
    made(|p| unsafe { CoCreateInstance(&QUIET, null_mut(), 23, &IQUIET, p) })
}

fn quiet() -> Option<bool> {
    let c = quiet_settings()?;
    let mut p: *mut u16 = null_mut();
    // SAFETY: 3 gives the name of the mode in use, which is ours to free.
    unsafe {
        if (c.f::<extern "system" fn(Ptr, *mut *mut u16) -> i32>(3))(c.0, &mut p) < 0 || p.is_null() {
            return None;
        }
        let n = (0..200).take_while(|i| *p.add(*i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(!s.ends_with(".Unrestricted"))
    }
}

fn set_quiet(on: bool) {
    let name = wide(&format!("Microsoft.QuietHoursProfile.{}", if on { "PriorityOnly" } else { "Unrestricted" }));
    if let Some(c) = quiet_settings() {
        // SAFETY: 4 takes the name of a mode.
        unsafe { (c.f::<extern "system" fn(Ptr, *const u16) -> i32>(4))(c.0, name.as_ptr()) };
    }
}

fn snip(t: &Toast) -> Option<Kept> {
    match &t.open {
        Open::Link(l) if !t.file.is_empty() => Some(Kept { at: t.at, link: l.clone(), file: t.file.clone() }),
        _ => None,
    }
}

/// Windows' own numbers are far from this high.
fn own_id(k: &Kept) -> u32 {
    k.at as u32 | 0x8000_0000
}

fn again(k: &Kept) -> Toast {
    let l = local_time(((k.at + 11_644_473_600) * 10_000_000) as u64);
    let name = Path::new(&k.file).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    // The settings file is no reason to start anything else.
    let open = if k.link.starts_with(EDIT) { Open::Link(k.link.clone()) } else { Open::App };
    Toast { id: own_id(k), app: "Snipping Tool".into(), app_id: SNIPS.into(), title: "Screenshot".into(), text: name, at: k.at, local: [l.year, l.month, l.day, l.weekday, l.hour, l.minute], open, picture: small(Path::new(&k.file)), file: k.file.clone(), ..Toast::default() }
}

/// Every object of a list.
///
/// # Safety
/// `l` must be a vector or a view of one, with objects in it.
unsafe fn each(l: &Com) -> impl Iterator<Item = Com> {
    // SAFETY: 6 and 7 are GetAt and Size in both.
    let n: u32 = unsafe { get(l, 7) }.unwrap_or(0);
    (0..n).filter_map(move |i| made(|p| unsafe { (l.f::<extern "system" fn(Ptr, u32, *mut Ptr) -> i32>(6))(l.0, i, p) }))
}

/// None when Windows didn't answer. What is known already isn't read again.
fn look(l: &Com, known: &[Toast], rows: &Option<Vec<Vec<String>>>) -> Option<State> {
    let version = |id: u32| rows.iter().flatten().find(|r| r[0] == id.to_string()).and_then(|r| r[1].parse().ok()).unwrap_or(0);
    // SAFETY: the entries are those of Windows' own header: 7 is
    // GetAccessStatus (1 = allowed) and 10 GetNotificationsAsync, where 1
    // stands for toasts. 8 of the finished operation is its result.
    unsafe {
        if get::<i32>(l, 7)? != 1 {
            return Some(State { refused: true, ..State::default() });
        }
        let op = made(|p| (l.f::<extern "system" fn(Ptr, u32, *mut Ptr) -> i32>(10))(l.0, 1, p))?;
        let list = later(op)?;
        let mut all: Vec<Toast> = each(&list)
            .filter_map(|n| {
                let (id, time) = (get::<u32>(&n, 8)?, get::<i64>(&n, 9)?);
                let (at, v) = (time / 10_000_000 - 11_644_473_600, version(id));
                // A program can put new text in place of the old.
                Some(known.iter().find(|k| (k.id, k.at, k.version) == (id, at, v) && !(k.bare && unix() - at < 60)).cloned().unwrap_or_else(|| Toast { version: v, ..read(&n, id, at, time) }))
            })
            .filter(|t| !t.title.is_empty() || !t.text.is_empty())
            .collect();
        all.sort_by_key(|t| std::cmp::Reverse((t.at, t.id)));
        Some(State { all, quiet: quiet(), ..State::default() })
    }
}

/// # Safety
/// `n` must be a UserNotification.
unsafe fn read(n: &Com, id: u32, at: i64, time: i64) -> Toast {
    // SAFETY: 6 is the notification, of which 8 is what it shows, of which 8
    // are the versions of it; 11 of one are its texts, and 6 of those the
    // words. 7 is the program: 7 its id and 8 how it is shown, 6 its name.
    let mut t = unsafe {
        let shown = object(n, 6).and_then(|n| object(&n, 8)).and_then(|v| object(&v, 8));
        let first = shown.and_then(|b| each(&b).next()).and_then(|b| object(&b, 11));
        let mut texts = first.iter().flat_map(|t| each(t)).map(|t| string(&t, 6).trim().to_owned()).filter(|t| !t.is_empty());
        let title = texts.next().unwrap_or_default();
        let text = texts.collect::<Vec<_>>().join("\n");
        let app = object(n, 7);
        let name = app.as_ref().and_then(|a| object(a, 8)).map_or(String::new(), |d| string(&d, 6));
        let l = local_time(time as u64);
        Toast { id, app: name, app_id: app.map_or(String::new(), |a| string(&a, 7)), title, text, at, local: [l.year, l.month, l.day, l.weekday, l.hour, l.minute], ..Toast::default() }
    };
    let xml = ask(&format!("select Payload from Notification where Id = {id}")).and_then(|r| r.into_iter().next()?.into_iter().next());
    t.bare = xml.is_none();
    if let Some(x) = xml.and_then(|x| parse(&x)) {
        let values = ask(&format!("select [Key], [Value] from NotificationData where NotificationId = {id}")).unwrap_or_default();
        details(&mut t, &x, &values);
        if let Some(p) = picture_of(&x, &t.app_id) {
            t.picture = small(Path::new(&p));
        }
    }
    t
}

/// What only the database knows. `values` are those the program changes while
/// the notification is there.
fn details(t: &mut Toast, x: &Node, values: &[Vec<String>]) {
    let fill = |s: &str| match s.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        Some(k) => values.iter().find(|v| v[0] == k).map_or(String::new(), |v| v[1].clone()),
        None => s.to_owned(),
    };
    t.title = fill(&t.title);
    t.text = t.text.lines().map(fill).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    for p in x.all("progress") {
        let value = fill(p.attr("value"));
        let percent = value.parse::<f64>().map_or(String::new(), |v| format!("{:.0}%", v.clamp(0.0, 1.0) * 100.0));
        let shown = Some(fill(p.attr("valueStringOverride"))).filter(|v| !v.is_empty()).unwrap_or(percent);
        let line = [fill(p.attr("title")), fill(p.attr("status")), shown].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ");
        t.text = [t.text.as_str(), &line].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    }
    let open = |kind: &str, words: &str| match kind {
        "protocol" if is_link(words) => Open::Link(words.into()),
        "protocol" => Open::App,
        "system" => Open::Dismiss,
        _ if words.is_empty() => Open::App,
        _ => Open::Tell(words.into()),
    };
    t.open = open(x.attr("activationType"), x.attr("launch"));
    let inputs = x.all("input");
    t.fields = inputs.iter().map(|i| (i.attr("id").to_owned(), i.attr("defaultInput").to_owned())).collect();
    let typed: Vec<&str> = inputs.iter().filter(|i| i.attr("type") == "text").map(|i| i.attr("id")).collect();
    let actions: Vec<&Node> = x.all("action").into_iter().filter(|a| a.attr("placement") != "contextMenu" && !(a.attr("activationType") == "system" && a.attr("arguments") == "snooze")).collect();
    // Without a button that says it's for the text, the first one sends it.
    let tied = actions.iter().any(|a| !a.attr("hint-inputId").is_empty());
    t.buttons = actions.iter().enumerate().map(|(n, a)| {
        let of = a.attr("hint-inputId");
        let asks = if tied { typed.iter().find(|i| **i == of) } else { typed.first().filter(|_| n == 0) };
        let open = open(a.attr("activationType"), a.attr("arguments"));
        let title = if a.attr("content").is_empty() { if open == Open::Dismiss { "Dismiss" } else { "Open" } } else { a.attr("content") };
        Button { title: title.into(), open, asks: asks.map(|s| s.to_string()) }
    }).collect();
    if t.app_id == SNIPS
        && let Open::Link(l) = &t.open
        && let Some(q) = l.strip_prefix(EDIT)
    {
        t.file = q.split('&').find_map(|p| p.strip_prefix("filePath=")).map_or(String::new(), plain);
    }
}

/// Something for the program that owns links of its kind, never a file.
fn is_link(s: &str) -> bool {
    let Some((kind, _)) = s.split_once(':') else { return false };
    kind.len() > 1 && !kind.eq_ignore_ascii_case("file") && kind.starts_with(|c: char| c.is_ascii_alphabetic()) && kind.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
}

/// The file of the largest picture. Those on the internet are left alone.
fn picture_of(x: &Node, app: &str) -> Option<String> {
    let all = x.all("image");
    let of = |p: &str| all.iter().find(|i| i.attr("placement").eq_ignore_ascii_case(p));
    let src = of("hero").or(of("")).or(of("inline")).or(of("appLogoOverride"))?.attr("src");
    let file = if let Some(p) = src.strip_prefix("file:///") {
        plain(p)
    } else if let Some(p) = src.strip_prefix("ms-appdata:///") {
        let (place, rest) = p.split_once('/')?;
        let dir = match place { "local" => "LocalState", "temp" => "TempState", "roaming" => "RoamingState", _ => return None };
        format!("{}\\Packages\\{}\\{dir}\\{}", std::env::var("LOCALAPPDATA").ok()?, app.split('!').next()?, plain(rest))
    } else {
        src.to_owned()
    }.replace('/', "\\");
    // On a drive of this computer.
    (file.get(1..3) == Some(":\\")).then_some(file)
}

fn small(file: &Path) -> Option<Cover> {
    // SAFETY: a plain query.
    let s = unsafe { GetDpiForSystem() }.max(96) as i32;
    gfx::picture_fit(file, 400 * s / 96, 88 * s / 96).map(|i| Cover(Arc::new(i)))
}

/// Rows from Windows' database of notifications, as text. Only reads it.
fn ask(sql: &str) -> Option<Vec<Vec<String>>> {
    let file = format!("{}\\Microsoft\\Windows\\Notifications\\wpndatabase.db\0", std::env::var("LOCALAPPDATA").ok()?);
    let (sql, mut db, mut s) = (format!("{sql}\0"), null_mut(), null_mut());
    // SAFETY: both texts end with a zero, the bytes are copied before the next
    // step, and closing nothing is allowed. 1 = only for reading, 100 = there
    // is a row, 101 = that was all.
    unsafe {
        let mut rows = None;
        if sqlite3_open_v2(file.as_ptr(), &mut db, 1, std::ptr::null()) == 0 && sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut s, null_mut()) == 0 {
            let mut v = vec![];
            let mut r = sqlite3_step(s);
            while r == 100 {
                v.push((0..sqlite3_column_count(s)).map(|i| {
                    let p = sqlite3_column_blob(s, i);
                    if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, sqlite3_column_bytes(s, i) as usize)).into_owned() }
                }).collect());
                r = sqlite3_step(s);
            }
            rows = (r == 101).then_some(v);
        }
        sqlite3_finalize(s);
        sqlite3_close_v2(db);
        rows
    }
}

/// A part of a notification's description.
#[derive(Debug, Default, PartialEq)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
}

impl Node {
    fn attr(&self, n: &str) -> &str {
        self.attrs.iter().find(|a| a.0 == n).map_or("", |a| &a.1)
    }
    /// All parts of this kind, at any depth.
    fn all(&self, n: &str) -> Vec<&Node> {
        self.kids.iter().flat_map(|k| if k.name == n { vec![k] } else { k.all(n) }).collect()
    }
}

/// Reads the tags and leaves out the text between them.
fn parse(s: &str) -> Option<Node> {
    let mut open = vec![Node::default()];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if let Some((_, r)) = ["!--", "![CDATA["].iter().zip(["-->", "]]>"]).find(|p| rest.starts_with(p.0)).map(|p| rest.split_once(p.1)).unwrap_or(None) {
            rest = r;
            continue;
        }
        // The end of the tag, not a > inside of quotes.
        let mut quote = None;
        let end = rest.find(|c| match quote {
            Some(q) => { if c == q { quote = None } false }
            None if c == '"' || c == '\'' => { quote = Some(c); false }
            None => c == '>',
        })?;
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if !tag.starts_with('/') {
            let body = tag.trim_end_matches('/').trim();
            let (name, mut a) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
            let mut n = Node { name: name.into(), ..Node::default() };
            while let Some((k, v)) = a.split_once('=') {
                let v = v.trim_start();
                let q = v.chars().next().filter(|c| "\"'".contains(*c))?;
                let (v, r) = v[1..].split_once(q)?;
                n.attrs.push((k.trim().into(), unescape(v)));
                a = r;
            }
            open.push(n);
        }
        if tag.starts_with('/') || tag.ends_with('/') {
            let n = open.pop()?;
            open.last_mut()?.kids.push(n);
        }
    }
    (open.len() == 1).then(|| open.pop()?.kids.into_iter().find(|n| n.name == "toast")).flatten()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find(';').unwrap_or(0);
        let code = rest.get(1..end).unwrap_or("");
        let c = match code {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => code.strip_prefix('#').and_then(|n| match n.strip_prefix('x') { Some(h) => u32::from_str_radix(h, 16).ok(), None => n.parse().ok() }).and_then(char::from_u32),
        };
        out.push(c.unwrap_or('&'));
        rest = &rest[if c.is_some() { end + 1 } else { 1 }..];
    }
    out + rest
}

/// Undoes the %20 of links.
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let code = if b[i] == b'%' { s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) } else { None };
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made_of(app: &str, xml: &str, values: &[[&str; 2]]) -> Toast {
        let mut t = Toast { app_id: app.into(), title: "T".into(), ..Toast::default() };
        details(&mut t, &parse(xml).expect("readable"), &values.iter().map(|v| v.map(String::from).to_vec()).collect::<Vec<_>>());
        t
    }

    #[test]
    fn snips_lead_to_their_file() {
        let x = |launch: &str| made_of(SNIPS, &format!(r#"<toast launch="{launch}" activationType="protocol"><visual/></toast>"#), &[]);
        let s = x("ms-screensketch:edit?&amp;filePath=C%3A%5CMy%20pictures%5C%C3%A9%201.png&amp;source=Toast");
        assert_eq!(s.file, "C:\\My pictures\\é 1.png");
        let k = snip(&s).unwrap();
        assert_eq!(k.link, "ms-screensketch:edit?&filePath=C%3A%5CMy%20pictures%5C%C3%A9%201.png&source=Toast");
        let b = again(&k);
        assert_eq!((&b.open, &b.file), (&s.open, &s.file));
        assert_eq!(again(&Kept { link: "https://example.com".into(), ..k }).open, Open::App);
        assert_eq!(snip(&x("ms-screensketch:edit?source=Toast&amp;sharedAccessToken=1")), None);
        assert_eq!(plain("100%"), "100%");
    }

    #[test]
    fn buttons_do_what_they_say() {
        let t = made_of("x", r#"<?xml version="1.0"?><!-- <toast> --><toast launch='a&amp;b=&#49;&quot;>'><visual><binding><text>a &lt; b</text></binding></visual><actions>
            <input id="reply" type="text"/><input id="when" type="selection" defaultInput="15"><selection id="15" content="x"/></input>
            <action content="Send" arguments="send" hint-inputId="reply" activationType="background"/>
            <action content="Web" arguments="https://example.com/?a=1&amp;b" activationType="protocol"/>
            <action content="Bad" arguments="C:\bad.exe" activationType="protocol"/>
            <action content="Later" arguments="snooze" activationType="system"/><action content="" arguments="dismiss" activationType="system"/>
            <action content="Mute" arguments="mute" placement="contextMenu"/></actions></toast>"#, &[]);
        assert_eq!(t.open, Open::Tell("a&b=1\">".into()));
        assert_eq!(t.fields, [("reply".to_string(), String::new()), ("when".into(), "15".into())]);
        let b: Vec<_> = t.buttons.iter().map(|b| (b.title.as_str(), &b.open, b.asks.as_deref())).collect();
        assert_eq!(b, [("Send", &Open::Tell("send".into()), Some("reply")), ("Web", &Open::Link("https://example.com/?a=1&b".into()), None), ("Bad", &Open::App, None), ("Dismiss", &Open::Dismiss, None)]);
        assert!(!is_link("file:///C:/x.exe") && !is_link("\\\\server\\x") && !is_link("C:\\x") && is_link("ms-settings:sound"));
        assert_eq!(parse("<toast><a></toast>"), None);
    }

    #[test]
    fn progress_shows_as_text() {
        let t = made_of("x", r#"<toast><visual><binding><progress title="file.zip" value="{v}" status="{s}"/></binding></visual></toast>"#, &[["v", "0.456"], ["s", "Downloading"]]);
        assert_eq!(t.text, "file.zip  Downloading  46%");
        assert_eq!(picture_of(&parse(r#"<toast><image src="https://example.com/a.png"/></toast>"#).unwrap(), "x"), None);
        assert_eq!(picture_of(&parse(r#"<toast><image placement="appLogoOverride" src="a"/><image src="file:///C:/a%20b.png"/></toast>"#).unwrap(), "x").as_deref(), Some("C:\\a b.png"));
    }

    /// Only looks, and says nothing about what is in them.
    #[test]
    fn windows_answers() {
        // SAFETY: as in `start`.
        unsafe { CoInitializeEx(null_mut(), 0) };
        // SAFETY: as in `work`.
        let l = factory(LISTENER, &STATICS).and_then(|f| unsafe { object(&f, 6) }).expect("the listener");
        let from = std::time::Instant::now();
        let s = look(&l, &[], &ask(ROWS)).expect("the list");
        let first = from.elapsed();
        assert_eq!(look(&l, &s.all, &ask(ROWS)).map(|a| a.all.len()), Some(s.all.len()));
        println!("{} in {first:?}, again {:?}; without a name {}, without an id {}", s.all.len(), from.elapsed() - first, s.all.iter().filter(|t| t.app.is_empty()).count(), s.all.iter().filter(|t| t.app_id.is_empty()).count());
        println!("{} with buttons, {} with a picture, {} with a link; do not disturb {:?}", s.all.iter().filter(|t| !t.buttons.is_empty()).count(), s.all.iter().filter(|t| t.picture.is_some()).count(), s.all.iter().filter(|t| matches!(t.open, Open::Link(_))).count(), quiet());
        assert!(ask(CHANGES).is_some() && ask("select [Key], [Value] from NotificationData").is_some());
        assert!(s.all.is_sorted_by(|a, b| a.at >= b.at));
        assert!(s.all.iter().all(|t| t.at > 1_600_000_000 && t.local[0] >= 2020 && t.local[4] < 24));
    }

    /// Takes a throwaway notification off the list, never a real one: only
    /// runs with its title in `SANCTUM_TOAST`.
    #[test]
    #[ignore = "needs a notification to try it on"]
    fn one_can_be_removed() {
        let title = std::env::var("SANCTUM_TOAST").expect("a title");
        let (l, mut seen, mut s) = (Toasts::start(vec![], false), 0, State::default());
        let mut until = |what: &str, f: &dyn Fn(&State) -> bool| {
            let from = std::time::Instant::now();
            while !f(&s) {
                assert!(from.elapsed().as_secs() < 8, "{what}");
                std::thread::sleep(Duration::from_millis(20));
                s = l.read(&mut seen).unwrap_or_else(|| s.clone());
            }
            s.clone()
        };
        let all = until("there", &|s| s.all.iter().any(|t| t.title == title)).all;
        let own = all.iter().find(|t| t.title == title).unwrap();
        assert_eq!(own.text, "One\nTwo");
        l.act(Do::Remove(own.id));
        let left = until("gone", &|s| s.all.iter().all(|t| t.id != own.id)).all;
        assert!(all.iter().filter(|t| t.id != own.id).all(|t| left.contains(t)));
    }
}
