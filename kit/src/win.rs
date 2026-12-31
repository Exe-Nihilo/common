//! The parts of Windows this shell calls, declared by hand so that no library
//! is needed, plus small safe wrappers.

#![allow(non_snake_case, clippy::upper_case_acronyms, clippy::too_many_arguments)]

use std::{ffi::c_void, mem::size_of, ptr::null_mut};

/// Window, icon, bitmap and other handles.
pub type H = isize;
pub type Ptr = *mut c_void;
pub type WndProc = extern "system" fn(H, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { l: x, t: y, r: x + w, b: y + h }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn shrink(&self, d: i32) -> Self {
        Self { l: self.l + d, t: self.t + d, r: self.r - d, b: self.b - d }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct Msg {
    hwnd: H,
    pub msg: u32,
    wp: usize,
    lp: isize,
    time: u32,
    pt: Point,
    private: u32,
}
#[repr(C)]
struct WndClass {
    style: u32,
    proc: WndProc,
    cls_extra: i32,
    wnd_extra: i32,
    instance: H,
    icon: H,
    cursor: H,
    brush: H,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
struct BlurBehind {
    flags: u32,
    enable: i32,
    region: H,
    maximised: i32,
}
#[repr(C)]
pub struct AppBarData {
    pub size: u32,
    pub hwnd: H,
    pub callback: u32,
    pub edge: u32,
    pub rc: Rect,
    pub lp: isize,
}
#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}
#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    hwnd: H,
    time: u32,
}
#[repr(C)]
pub struct BitmapInfo {
    pub size: u32,
    pub w: i32,
    pub h: i32,
    pub planes: u16,
    pub bits: u16,
    pub rest: [u32; 6],
    pub colors: [u32; 1],
}
impl BitmapInfo {
    /// Top-down, four bytes per pixel.
    pub fn rgba(w: i32, h: i32) -> Self {
        Self { size: 40, w, h: -h, planes: 1, bits: 32, rest: [0; 6], colors: [0] }
    }
}
#[repr(C)]
struct IconInfo {
    icon: i32,
    x: u32,
    y: u32,
    mask: H,
    color: H,
}
#[repr(C)]
#[derive(Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub weekday: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub ms: u16,
}
#[repr(C)]
#[derive(Default)]
pub struct PowerStatus {
    pub plugged: u8,
    pub flag: u8,
    pub percent: u8,
    pub saver: u8,
    pub left: u32,
    pub full: u32,
}
#[repr(C)]
pub struct CopyData {
    pub kind: usize,
    pub size: u32,
    pub data: *const u8,
}
#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    color: u32,
    animation: u32,
}
#[repr(C)]
struct CompositionData {
    attribute: u32,
    data: Ptr,
    size: usize,
}
#[repr(C)]
struct Margins(i32, i32, i32, i32);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PropKey(pub Guid, pub u32);

pub type HookProc = extern "system" fn(H, u32, H, i32, i32, u32, u32);

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(c: *const WndClass) -> u16;
    pub(crate) fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, instance: H, param: Ptr) -> H;
    pub fn DefWindowProcW(w: H, m: u32, wp: usize, lp: isize) -> isize;
    fn GetMessageW(m: *mut Msg, w: H, a: u32, b: u32) -> i32;
    fn TranslateMessage(m: *const Msg) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn PostMessageW(w: H, m: u32, wp: usize, lp: isize) -> i32;
    pub fn SendMessageTimeoutW(w: H, m: u32, wp: usize, lp: isize, flags: u32, ms: u32, out: *mut usize) -> isize;
    pub fn SendNotifyMessageW(w: H, m: u32, wp: usize, lp: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn DestroyWindow(w: H) -> i32;
    pub fn ShowWindow(w: H, cmd: i32) -> i32;
    pub fn SetWindowPos(w: H, after: H, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn SetWindowRgn(w: H, rgn: H, redraw: i32) -> i32;
    pub fn GetWindowRect(w: H, r: *mut Rect) -> i32;
    pub fn IsWindow(w: H) -> i32;
    pub fn IsWindowVisible(w: H) -> i32;
    pub fn IsIconic(w: H) -> i32;
    pub fn GetWindow(w: H, cmd: u32) -> H;
    fn SetWindowLongPtrW(w: H, i: i32, v: isize) -> isize;
    pub fn SetLayeredWindowAttributes(w: H, key: u32, alpha: u8, flags: u32) -> i32;
    fn GetLayeredWindowAttributes(w: H, key: *mut u32, alpha: *mut u8, flags: *mut u32) -> i32;
    fn RedrawWindow(w: H, r: *const Rect, rgn: H, flags: u32) -> i32;
    fn SetPropW(w: H, name: *const u16, v: H) -> i32;
    fn RemovePropW(w: H, name: *const u16) -> H;
    fn GetPropW(w: H, name: *const u16) -> H;
    pub fn IsZoomed(w: H) -> i32;
    pub fn GetClientRect(w: H, r: *mut Rect) -> i32;
    pub fn SetCapture(w: H) -> H;
    pub fn ReleaseCapture() -> i32;
    fn GetMessagePos() -> u32;
    fn DragDetect(w: H, at: Point) -> i32;
    fn GetWindowPlacement(w: H, p: *mut [i32; 11]) -> i32;
    fn SetWindowPlacement(w: H, p: *const [i32; 11]) -> i32;
    pub fn GetKeyState(k: i32) -> i16;
    pub fn ScreenToClient(w: H, p: *mut Point) -> i32;
    pub fn GetDpiForWindow(w: H) -> u32;
    pub fn GetSystemMetricsForDpi(i: i32, dpi: u32) -> i32;
    pub fn GetForegroundWindow() -> H;
    fn WindowFromPoint(p: Point) -> H;
    fn GetAncestor(w: H, what: u32) -> H;
    fn IsHungAppWindow(w: H) -> i32;
    pub fn SetForegroundWindow(w: H) -> i32;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn GetWindowLongPtrW(w: H, i: i32) -> isize;
    fn GetWindowTextW(w: H, s: *mut u16, n: i32) -> i32;
    fn GetClassNameW(w: H, s: *mut u16, n: i32) -> i32;
    pub fn GetWindowThreadProcessId(w: H, pid: *mut u32) -> u32;
    fn EnumWindows(f: extern "system" fn(H, isize) -> i32, p: isize) -> i32;
    fn EnumDisplayMonitors(dc: H, clip: *const Rect, f: extern "system" fn(H, H, *const Rect, isize) -> i32, p: isize) -> i32;
    fn GetMonitorInfoW(m: H, i: *mut MonitorInfo) -> i32;
    fn MonitorFromWindow(w: H, flags: u32) -> H;
    fn MonitorFromRect(r: *const Rect, flags: u32) -> H;
    fn MonitorFromPoint(p: Point, flags: u32) -> H;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn GetDC(w: H) -> H;
    pub fn ReleaseDC(w: H, dc: H) -> i32;
    pub fn ValidateRect(w: H, r: *const Rect) -> i32;
    pub fn SetTimer(w: H, id: usize, ms: u32, f: usize) -> usize;
    pub fn KillTimer(w: H, id: usize) -> i32;
    fn SetWindowTextW(w: H, s: *const u16) -> i32;
    fn TrackMouseEvent(t: *mut TrackMouse) -> i32;
    pub fn RegisterHotKey(w: H, id: i32, mods: u32, key: u32) -> i32;
    pub fn UnregisterHotKey(w: H, id: i32) -> i32;
    fn RegisterWindowMessageW(s: *const u16) -> u32;
    pub(crate) fn SetWindowsHookExW(kind: i32, f: extern "system" fn(i32, usize, isize) -> isize, module: H, thread: u32) -> H;
    pub(crate) fn CallNextHookEx(h: H, code: i32, wp: usize, lp: isize) -> isize;
    fn AttachThreadInput(from: u32, to: u32, on: i32) -> i32;
    fn SetFocus(w: H) -> H;
    pub(crate) fn GetAsyncKeyState(key: i32) -> i16;
    #[cfg(test)]
    pub(crate) fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
    pub(crate) fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
    pub(crate) fn SendInput(n: u32, v: *const u8, size: i32) -> u32;
    pub(crate) fn PostThreadMessageW(thread: u32, m: u32, wp: usize, lp: isize) -> i32;
    fn LoadIconW(i: H, name: usize) -> H;
    fn SetCursor(c: H) -> H;
    #[cfg(test)]
    fn PeekMessageW(m: *mut Msg, w: H, a: u32, b: u32, remove: u32) -> i32;
    fn PrivateExtractIconsW(file: *const u16, index: i32, w: i32, h: i32, out: *mut H, ids: *mut u32, n: u32, flags: u32) -> u32;
    pub fn SetWinEventHook(min: u32, max: u32, module: H, f: HookProc, pid: u32, tid: u32, flags: u32) -> H;
    fn LoadCursorW(i: H, name: usize) -> H;
    pub fn CopyIcon(i: H) -> H;
    pub fn DestroyIcon(i: H) -> i32;
    fn DrawIconEx(dc: H, x: i32, y: i32, i: H, w: i32, h: i32, step: u32, brush: H, flags: u32) -> i32;
    fn GetIconInfo(i: H, out: *mut IconInfo) -> i32;
    fn GetClassLongPtrW(w: H, i: i32) -> usize;
    fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H;
    fn SetProcessDpiAwarenessContext(c: isize) -> i32;
    pub fn LockWorkStation() -> i32;
    pub fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn CreateDIBSection(dc: H, i: *const BitmapInfo, usage: u32, bits: *mut *mut u32, section: H, off: u32) -> H;
    pub fn SelectObject(dc: H, o: H) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn DeleteDC(dc: H) -> i32;
    fn GdiFlush() -> i32;
    fn EnumFontFamiliesExW(dc: H, like: *const LogFont, f: extern "system" fn(*const LogFont, *const c_void, u32, isize) -> i32, p: isize, flags: u32) -> i32;
    pub fn BitBlt(dc: H, x: i32, y: i32, w: i32, h: i32, from: H, fx: i32, fy: i32, op: u32) -> i32;
    fn GetDIBits(dc: H, bmp: H, start: u32, lines: u32, bits: *mut u32, i: *mut BitmapInfo, usage: u32) -> i32;
    fn GetObjectW(o: H, n: i32, out: Ptr) -> i32;
    pub fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> H;
    fn CombineRgn(to: H, a: H, b: H, how: i32) -> i32;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(w: H, a: u32, v: *const c_void, n: u32) -> i32;
    fn DwmGetWindowAttribute(w: H, a: u32, v: Ptr, n: u32) -> i32;
    fn DwmEnableBlurBehindWindow(w: H, b: *const BlurBehind) -> i32;
    fn DwmExtendFrameIntoClientArea(w: H, m: *const Margins) -> i32;
}
#[link(name = "shell32")]
unsafe extern "system" {
    pub fn SHAppBarMessage(m: u32, d: *mut AppBarData) -> usize;
    fn ShellExecuteW(w: H, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize;
    fn SHCreateItemFromParsingName(name: *const u16, ctx: Ptr, iid: *const Guid, out: *mut Ptr) -> i32;
    fn SHGetPropertyStoreForWindow(w: H, iid: *const Guid, out: *mut Ptr) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoInitializeEx(r: Ptr, kind: u32) -> i32;
    pub(crate) fn CoCreateInstance(class: *const Guid, outer: Ptr, ctx: u32, iid: *const Guid, out: *mut Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
    fn PropVariantClear(p: Ptr) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    pub(crate) fn GetModuleHandleW(n: *const u16) -> H;
    fn LoadLibraryW(name: *const u16) -> H;
    #[link_name = "GetProcAddress"]
    #[allow(clashing_extern_declarations)]
    fn GetByNumber(m: H, n: usize) -> Option<unsafe extern "system" fn()>;
    #[allow(clashing_extern_declarations)]
    fn GetProcAddress(m: H, name: *const u8) -> Option<unsafe extern "system" fn(H, *mut CompositionData) -> i32>;
    pub(crate) fn GetCurrentThreadId() -> u32;
    #[link_name = "PostThreadMessageW"]
    fn PostThread(id: u32, m: u32, wp: usize, lp: isize) -> i32;
    fn SetWindowDisplayAffinity(w: H, how: u32) -> i32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn QueryFullProcessImageNameW(p: H, flags: u32, s: *mut u16, n: *mut u32) -> i32;
    pub fn CloseHandle(h: H) -> i32;
    pub fn WaitForSingleObject(h: H, ms: u32) -> u32;
    fn GetLocaleInfoEx(name: *const u16, what: u32, out: *mut u16, n: i32) -> i32;
    pub fn GetLocalTime(t: *mut SystemTime);
    pub fn GetSystemPowerStatus(s: *mut PowerStatus) -> i32;
    fn CreateMutexW(a: *const c_void, own: i32, name: *const u16) -> H;
    fn GetLastError() -> u32;
    fn GetCurrentProcess() -> H;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(k: H, sub: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: Ptr, n: *mut u32) -> i32;
    fn RegSetKeyValueW(k: H, sub: *const u16, name: *const u16, kind: u32, data: *const c_void, n: u32) -> i32;
    fn RegDeleteKeyValueW(k: H, sub: *const u16, name: *const u16) -> i32;
    fn OpenProcessToken(p: H, access: u32, out: *mut H) -> i32;
    fn LookupPrivilegeValueW(sys: *const u16, name: *const u16, out: *mut u64) -> i32;
    fn AdjustTokenPrivileges(t: H, off: i32, new: *const [u32; 4], n: u32, old: Ptr, back: Ptr) -> i32;
}
#[link(name = "shlwapi")]
unsafe extern "system" {
    fn AssocQueryStringW(flags: u32, what: i32, assoc: *const u16, extra: *const u16, out: *mut u16, n: *mut u32) -> i32;
    fn SHDeleteEmptyKeyW(k: H, sub: *const u16) -> i32;
}
#[link(name = "powrprof")]
unsafe extern "system" {
    pub fn SetSuspendState(hibernate: u8, force: u8, no_wake: u8) -> u8;
}
#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetNetworkConnectivityHint(out: *mut [i32; 4]) -> u32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(crate) fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

// ---- windows ----

pub fn register(class: &str, proc: WndProc) {
    let name = wide(class);
    // SAFETY: the class name outlives the call and the proc is 'static. Icon 1
    // is the program's own, if it has one.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let c = WndClass { style: 8, proc, cls_extra: 0, wnd_extra: 0, instance, icon: LoadIconW(instance, 1), cursor: LoadCursorW(0, 32512), brush: 0, menu: std::ptr::null(), name: name.as_ptr() };
        RegisterClassW(&c);
    }
}

pub const TOPMOST: H = -1;

pub fn create(class: &str, title: &str, ex: u32, r: Rect) -> H {
    let (c, t) = (wide(class), wide(title));
    // SAFETY: strings outlive the call. 0x80000000 = a plain popup window.
    unsafe { CreateWindowExW(ex, c.as_ptr(), t.as_ptr(), 0x8000_0000, r.l, r.t, r.w(), r.h(), 0, 0, GetModuleHandleW(std::ptr::null()), null_mut()) }
}

/// A normal window that can be resized and snapped, for programs.
pub fn create_app(class: &str, title: &str, r: Rect) -> H {
    let (c, t) = (wide(class), wide(title));
    // SAFETY: strings outlive the call. 0xC70000 = the usual window
    // style without the system buttons, which would shine through our glass.
    unsafe { CreateWindowExW(0, c.as_ptr(), t.as_ptr(), 0x00C7_0000, r.l, r.t, r.w(), r.h(), 0, 0, GetModuleHandleW(std::ptr::null()), null_mut()) }
}

/// Dark or light colours for the menus Windows draws for this program.
pub fn dark_menus(on: bool) {
    // SAFETY: both functions exist since Windows 10 1903 but only by number;
    // 135 takes one integer (2 = dark, 3 = light), 136 nothing.
    unsafe {
        let m = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if let (Some(mode), Some(flush)) = (GetByNumber(m, 135), GetByNumber(m, 136)) {
            std::mem::transmute::<unsafe extern "system" fn(), extern "system" fn(i32) -> i32>(mode)(if on { 2 } else { 3 });
            flush();
        }
    }
}

const OWN_EDGE: &str = "SanctumOwnEdge";
/// Marks a see-through window that draws its own edge. Windows paints the
/// border colour as a sheet behind such a window, so it must not get one.
/// Any program can set this property to be left alone by the shell.
pub fn mark_own_edge(w: H, on: bool) {
    let name = wide(OWN_EDGE);
    // SAFETY: the name outlives the calls.
    unsafe {
        if on {
            SetPropW(w, name.as_ptr(), 1);
            dwm(w, 34, 0xFFFF_FFFE);
        } else {
            RemovePropW(w, name.as_ptr());
        }
    }
}
pub fn has_own_edge(w: H) -> bool {
    // SAFETY: a plain query; the name outlives the call.
    unsafe { GetPropW(w, wide(OWN_EDGE).as_ptr()) != 0 }
}

/// Notes kept on a window of another program, so that what was changed can be
/// undone by any process, also after a crash.
fn note_on(w: H, name: &str) -> Option<usize> {
    // SAFETY: a plain query; the name outlives the call.
    let v = unsafe { GetPropW(w, wide(name).as_ptr()) } as usize;
    (v != 0).then(|| v - 1)
}
fn set_note(w: H, name: &str, v: Option<usize>) -> bool {
    let name = wide(name);
    // SAFETY: only a number is stored; the name outlives the calls.
    unsafe {
        match v {
            Some(v) => SetPropW(w, name.as_ptr(), (v + 1) as H) != 0,
            None => RemovePropW(w, name.as_ptr()) != 0,
        }
    }
}

const FADED: &str = "SanctumFaded";
const LAYERED: isize = 0x80000;

/// The extended style bits of a window.
pub fn ex_style(w: H) -> isize {
    // SAFETY: a plain query.
    unsafe { GetWindowLongPtrW(w, -20) }
}
/// Some windows (Claude's, for one) have the see-through flag but are solid.
pub fn solid_but_layered(w: H) -> bool {
    let (mut key, mut alpha, mut flags) = (0, 0, 0);
    // SAFETY: fills in three live numbers.
    unsafe { GetLayeredWindowAttributes(w, &mut key, &mut alpha, &mut flags) != 0 && (alpha, flags) == (255, 2) }
}

/// Whether a window can be made see-through. Some programs already do that
/// themselves; changing it would break their own drawing.
pub fn can_fade(w: H) -> bool {
    note_on(w, FADED).is_some() || (!has_own_edge(w) && (ex_style(w) & LAYERED == 0 || solid_but_layered(w)))
}

/// The window under a point of the screen.
pub fn window_at(p: Point) -> H {
    // SAFETY: plain queries. 2 = the outermost window.
    unsafe { GetAncestor(WindowFromPoint(p), 2) }
}
/// The window a dialog or menu belongs to, or the window itself.
pub fn main_of(w: H) -> H {
    // SAFETY: a plain query. 3 = through owners as well.
    unsafe { GetAncestor(w, 3) }
}

/// Makes a whole window of any program see-through; 100 makes it solid again.
/// False if Windows doesn't allow it, as with programs run as administrator.
pub fn fade(w: H, percent: u8) -> bool {
    fade_to(w, percent, false)
}
/// The same for windows that fade all the time. `ready` keeps a solid window
/// prepared for the next time, because switching that makes it flicker. Windows
/// blurs what is behind our own glass windows either way, so they can fade too.
pub fn fade_to(w: H, percent: u8, ready: bool) -> bool {
    /// Added to the note when the window had the flag before.
    const HAD: usize = 256;
    let (now, ex) = (note_on(w, FADED), ex_style(w));
    let own = ready && ex & LAYERED == 0;
    if now.is_none() && (percent >= 100 || !(own || can_fade(w))) {
        return percent >= 100;
    }
    // A program that hangs would make us wait for it.
    // SAFETY: a plain query.
    if ex & LAYERED == 0 && unsafe { IsHungAppWindow(w) } != 0 {
        return true;
    }
    let had = now.map_or(if ex & LAYERED != 0 { HAD } else { 0 }, |n| n & HAD);
    // SAFETY: works on any window handle; only see-through settings change.
    unsafe {
        let solid = || {
            if had != 0 {
                SetLayeredWindowAttributes(w, 0, 255, 2);
            } else {
                SetWindowLongPtrW(w, -20, ex & !LAYERED);
            }
            set_note(w, FADED, None);
            // Frame and everything inside, or it can stay black.
            RedrawWindow(w, std::ptr::null(), 0, 0x485);
        };
        if percent >= 100 && !ready {
            solid();
            return true;
        }
        let note = percent as usize + had;
        if now == Some(note) && ex & LAYERED != 0 {
            return true;
        }
        if !set_note(w, FADED, Some(note)) {
            return false;
        }
        if ex & LAYERED == 0 {
            SetWindowLongPtrW(w, -20, ex | LAYERED);
        }
        let ok = SetLayeredWindowAttributes(w, 0, (percent as u32 * 255 / 100) as u8, 2) != 0;
        if !ok {
            solid();
        }
        ok
    }
}

const DARK: &str = "SanctumDark";

/// Colours of the title bar Windows draws. `dark` decides its button colour.
pub fn color_title(w: H, back: u32, text: u32, dark: bool) {
    if note_on(w, DARK).is_none() {
        let mut old = 0u32;
        // SAFETY: fills in four live bytes.
        unsafe { DwmGetWindowAttribute(w, 20, (&raw mut old).cast(), 4) };
        if !set_note(w, DARK, Some((old != 0) as usize)) {
            return;
        }
    }
    dwm(w, 20, dark as u32);
    dwm(w, 35, back);
    dwm(w, 36, text);
}
pub fn plain_title(w: H) {
    if let Some(old) = note_on(w, DARK) {
        dwm(w, 20, old as u32);
        dwm(w, 35, 0xFFFF_FFFF);
        dwm(w, 36, 0xFFFF_FFFF);
        set_note(w, DARK, None);
    }
}

/// Lets our own transparency through, with optional live blur behind it.
pub fn glass(w: H, blur: theme::Blur, radius: i32, r: Rect) {
    let state = match blur {
        // The lens draws its own background.
        theme::Blur::None | theme::Blur::Glass => 0,
        theme::Blur::Soft => 3,
        theme::Blur::Strong => 4,
    };
    // SAFETY: all structs are live for the calls. Windows owns the region.
    unsafe {
        if maximised(w).1 {
            // A window with a frame: the frame would lie under everything as a
            // white sheet. An empty blur area makes it clear without one.
            DwmExtendFrameIntoClientArea(w, &Margins(0, 0, 0, 0));
            let none = CreateRoundRectRgn(0, 0, -1, -1, 0, 0);
            DwmEnableBlurBehindWindow(w, &BlurBehind { flags: 3, enable: 1, region: none, maximised: 0 });
            DeleteObject(none);
        } else {
            DwmExtendFrameIntoClientArea(w, &Margins(-1, -1, -1, -1));
        }
        // A trace of colour is needed or Windows skips the strong blur.
        let mut p = AccentPolicy { state, flags: 0, color: 0x0100_0000, animation: 0 };
        let mut d = CompositionData { attribute: 19, data: (&raw mut p).cast(), size: size_of::<AccentPolicy>() };
        // Not in the link library, so it is looked up by name.
        if let Some(set) = GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), c"SetWindowCompositionAttribute".as_ptr().cast()) {
            set(w, &mut d);
        }
        dwm(w, 33, 1);
        // Blur fills the whole window, so its corners have to be cut off.
        let region = if state != 0 && radius > 0 { CreateRoundRectRgn(0, 0, r.w() + 1, r.h() + 1, radius * 2, radius * 2) } else { 0 };
        SetWindowRgn(w, region, 1);
    }
}

/// Limits a window to these rounded boxes. Without any it is whole again.
pub fn cut(w: H, boxes: &[Rect], radius: i32) {
    // SAFETY: Windows owns the final region; the parts are deleted. 2 = both.
    unsafe {
        let mut all = 0;
        for r in boxes {
            let one = CreateRoundRectRgn(r.l, r.t, r.r + 1, r.b + 1, radius * 2, radius * 2);
            if all == 0 {
                all = one;
            } else {
                CombineRgn(all, all, one, 2);
                DeleteObject(one);
            }
        }
        SetWindowRgn(w, all, 1);
    }
}

/// A copy of what the screen shows, as any other program gets it.
#[cfg(test)]
pub fn copy(r: Rect) -> Option<Vec<u32>> {
    grab(None, r)
}

/// What the screen would show at `r` without the window `w`. The window is
/// missing from everyone's captures meanwhile; `magnify` does it better.
pub fn behind(w: H, r: Rect) -> Option<Vec<u32>> {
    grab(Some(w), r)
}

fn grab(w: Option<H>, r: Rect) -> Option<Vec<u32>> {
    if r.w() < 1 || r.h() < 1 {
        return None;
    }
    let mut px = vec![0u32; (r.w() * r.h()) as usize];
    // SAFETY: everything made here is freed here, and the bitmap has exactly
    // as many pixels as are copied. The window is left out of screen copies
    // only for this one copy (0x11), so screenshots keep showing it.
    unsafe {
        let screen = GetDC(0);
        let dc = CreateCompatibleDC(screen);
        let mut bits = null_mut();
        let dib = CreateDIBSection(dc, &BitmapInfo::rgba(r.w(), r.h()), 0, &mut bits, 0, 0);
        let mut ok = false;
        if !bits.is_null() {
            let old = SelectObject(dc, dib);
            if w.is_none_or(|w| SetWindowDisplayAffinity(w, 0x11) != 0) {
                ok = BitBlt(dc, 0, 0, r.w(), r.h(), screen, r.l, r.t, 0x00CC_0020) != 0;
                w.map(|w| SetWindowDisplayAffinity(w, 0));
            }
            GdiFlush();
            std::ptr::copy_nonoverlapping(bits, px.as_mut_ptr(), px.len());
            SelectObject(dc, old);
            DeleteObject(dib);
        }
        DeleteDC(dc);
        ReleaseDC(0, screen);
        ok.then_some(px)
    }
}

pub fn window_rect(w: H) -> Rect {
    let mut r = Rect::default();
    // SAFETY: fills in one Rect; it stays empty for a window that is gone.
    unsafe { GetWindowRect(w, &mut r) };
    r
}

pub fn thread_id() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetCurrentThreadId() }
}
/// Makes another thread's `run_loop` go round once.
pub fn wake(thread: u32) {
    // SAFETY: an empty message; fails harmlessly if the thread is gone.
    unsafe { PostThread(thread, 0, 0, 0) };
}

#[repr(C)]
struct LogFont {
    numbers: [i32; 5],
    /// Slant, lines, character set, quality; the last holds the kind of widths.
    bytes: [u8; 8],
    name: [u16; 32],
}

/// Installed fonts whose letters are all as wide as each other.
pub fn code_fonts() -> Vec<String> {
    extern "system" fn each(f: *const LogFont, _: *const c_void, kind: u32, p: isize) -> i32 {
        // SAFETY: Windows passes a font, and `p` is the list below.
        let (f, all) = unsafe { (&*f, &mut *(p as *mut Vec<String>)) };
        let name = text(&f.name);
        // Only outline fonts (4) can be drawn; @ marks sideways ones.
        if kind & 4 != 0 && f.bytes[7] & 3 == 1 && !name.starts_with('@') {
            all.push(name);
        }
        1
    }
    let mut all: Vec<String> = vec![];
    // SAFETY: `all` outlives the call, which ends with the last font.
    unsafe {
        let dc = GetDC(0);
        let any = LogFont { numbers: [0; 5], bytes: [0; 8], name: [0; 32] };
        EnumFontFamiliesExW(dc, &any, each, &raw mut all as isize, 0);
        ReleaseDC(0, dc);
    }
    all.sort();
    all.dedup();
    all
}

thread_local! {
    /// Where on the screen the left button went down, as Windows packs it, and
    /// whether that may turn into moving the window.
    static PRESS: std::cell::Cell<(u32, bool)> = const { std::cell::Cell::new((0, false)) };
}

/// The left button went down. Until `may_move` it is a click like any other.
pub fn pressed() {
    // SAFETY: a plain query.
    PRESS.set((unsafe { GetMessagePos() }, false));
}
/// What was pressed belongs to the title bar: dragged, it moves the window.
pub fn may_move() {
    PRESS.set((PRESS.get().0, true));
}
/// Whether the press has become a drag, and if so where it began. Says so once.
pub fn moves(w: H) -> Option<isize> {
    let (from, may) = PRESS.get();
    // SAFETY: plain queries.
    let (now, dpi) = unsafe { (GetMessagePos(), GetDpiForWindow(w)) };
    let part = |v: u32, by: u32| (v >> by) as i16 as i32;
    let far = (0..2).any(|n| (part(now, n * 16) - part(from, n * 16)).abs() > 5 * dpi as i32 / 96);
    (may && far).then(|| {
        PRESS.set((from, false));
        from as i32 as isize
    })
}
/// The empty part of the title bar was pressed at `at`: moves the window too.
/// Waits until the mouse moves or lets go, as Windows does there itself.
pub fn drag_empty(w: H, at: isize) {
    // SAFETY: own window.
    if unsafe { DragDetect(w, Point { x: at as i16 as i32, y: (at >> 16) as i16 as i32 }) } != 0 {
        move_window(w, at);
    }
}

/// Whether it is snapped to a part of the screen. Not in the link library.
fn arranged(w: H) -> bool {
    // SAFETY: looked up by name, and that is how it is declared.
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), c"IsWindowArranged".as_ptr().cast());
        f.is_some_and(|f| std::mem::transmute::<_, extern "system" fn(H) -> i32>(f)(w) != 0)
    }
}

/// Lets Windows move the window until the button is let go, with snapping and
/// all. Windows holds it where the mouse is by now, not at `from`, where it was
/// pressed. So first the window goes to where that place is under the mouse. One
/// that fills the screen or a half of it gets its own size back in the same
/// step; left to Windows that comes later and is seen as a flicker.
pub fn move_window(w: H, from: isize) {
    // SAFETY: own window. 0xF012 = move it by its title bar.
    unsafe {
        ReleaseCapture();
        let (mut p, mut r) = (Point::default(), Rect::default());
        GetCursorPos(&mut p);
        GetWindowRect(w, &mut r);
        let (mut x, y) = (from as i16 as i32 - r.l, (from >> 16) as i16 as i32 - r.t);
        // Size, flags, how it is shown, two places, and the usual rectangle.
        let mut own = [44, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        if (IsZoomed(w) != 0 || arranged(w)) && GetWindowPlacement(w, &mut own) != 0 {
            let (all, wide, high) = (r.r - r.l, own[9] - own[7], own[10] - own[8]);
            // Buttons stay as far from their side of the window as they were.
            x = if x < wide / 2 { x } else if all - x < wide / 2 { wide - (all - x) } else { x * wide / all };
            // It counts from where the taskbar leaves room.
            let (dx, dy) = room(MonitorFromWindow(w, 2)).map_or((0, 0), |(k, a)| (k.l - a.l, k.t - a.t));
            (own[7], own[8]) = (p.x - x - dx, p.y - y - dy);
            (own[2], own[9], own[10]) = (1, own[7] + wide, own[8] + high);
            // 3 = without the animation.
            let still = |on: u32| DwmSetWindowAttribute(w, 3, (&raw const on).cast(), 4);
            still(1);
            SetWindowPlacement(w, &own);
            still(0);
        }
        // 0x15 = same size, same order, without taking the focus.
        SetWindowPos(w, 0, p.x - x, p.y - y, 0, 0, 0x15);
        DefWindowProcW(w, 0x112, 0xF012, from);
    }
}

/// Border (34), caption (35), caption text (36), corner style (33)...
pub fn dwm(w: H, attribute: u32, value: u32) {
    // SAFETY: passes a pointer to four live bytes.
    unsafe { DwmSetWindowAttribute(w, attribute, (&raw const value).cast(), 4) };
}

pub fn run_loop(mut after: impl FnMut()) {
    // SAFETY: a plain message loop on this thread.
    unsafe {
        let mut m: Msg = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
            after();
        }
    }
}

/// Hands over messages that were posted to this thread instead of a window.
pub(crate) fn run_messages(mut f: impl FnMut(u32, usize, isize)) {
    // SAFETY: a plain message loop on this thread.
    unsafe {
        let mut m: Msg = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            f(m.msg, m.wp, m.lp);
        }
    }
}

/// Handles what is waiting, without waiting for more.
#[cfg(test)]
pub(crate) fn pump() {
    // SAFETY: a plain message loop on this thread.
    unsafe {
        let mut m: Msg = std::mem::zeroed();
        while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {
            DispatchMessageW(&m);
        }
    }
}

/// Mouse pointers by Windows' own numbers.
pub const ARROW: usize = 32512;
pub fn pointer(which: usize) {
    // SAFETY: a pointer that belongs to Windows.
    unsafe { SetCursor(LoadCursorW(0, which)) };
}

pub fn track_leave(w: H) {
    // SAFETY: the struct is live for the call.
    unsafe { TrackMouseEvent(&mut TrackMouse { size: size_of::<TrackMouse>() as u32, flags: 2, hwnd: w, time: 0 }) };
}

pub fn register_message(name: &str) -> u32 {
    // SAFETY: the string outlives the call.
    unsafe { RegisterWindowMessageW(wide(name).as_ptr()) }
}

pub fn set_title(w: H, s: &str) {
    // SAFETY: the string outlives the call.
    unsafe { SetWindowTextW(w, wide(s).as_ptr()) };
}
pub fn title(w: H) -> String {
    let mut b = [0; 512];
    // SAFETY: the buffer length is passed along.
    unsafe { GetWindowTextW(w, b.as_mut_ptr(), 512) };
    text(&b)
}
pub fn class(w: H) -> String {
    let mut b = [0; 256];
    // SAFETY: the buffer length is passed along.
    unsafe { GetClassNameW(w, b.as_mut_ptr(), 256) };
    text(&b)
}
pub fn pid(w: H) -> u32 {
    let mut p = 0;
    // SAFETY: writes one u32.
    unsafe { GetWindowThreadProcessId(w, &mut p) };
    p
}
pub fn exe(w: H) -> Option<String> {
    process_file(pid(w))
}
pub fn process_file(process: u32) -> Option<String> {
    // SAFETY: the handle is closed once, and the buffer size is passed along.
    unsafe {
        let p = OpenProcess(0x1000, 0, process);
        if p == 0 {
            return None;
        }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(p);
        ok.then(|| text(&b))
    }
}

pub fn windows() -> Vec<H> {
    extern "system" fn each(w: H, p: isize) -> i32 {
        // SAFETY: `p` is the Vec below, alive during the enumeration.
        unsafe { (*(p as *mut Vec<H>)).push(w) };
        1
    }
    let mut v: Vec<H> = vec![];
    // SAFETY: see above.
    unsafe { EnumWindows(each, &raw mut v as isize) };
    v
}

/// Windows a person would expect to see on a taskbar.
pub fn is_app_window(w: H) -> bool {
    // Hidden by Windows, for example on another virtual desktop.
    let mut cloaked = 0u32;
    // SAFETY: fills in one number.
    is_app(w) && {
        unsafe { DwmGetWindowAttribute(w, 14, (&raw mut cloaked).cast(), 4) };
        cloaked == 0
    }
}

/// The same, on any virtual desktop.
pub fn is_app(w: H) -> bool {
    // SAFETY: read-only queries, valid for any window handle.
    unsafe {
        if IsWindowVisible(w) == 0 {
            return false;
        }
        let ex = GetWindowLongPtrW(w, -20) as u32;
        let (tool, app, no_activate) = (ex & 0x80 != 0, ex & 0x40000 != 0, ex & 0x0800_0000 != 0);
        if tool || (!app && (no_activate || GetWindow(w, 4) != 0)) {
            return false;
        }
        !title(w).is_empty() && class(w) != "Progman"
    }
}

pub fn find_all(class: &str) -> Vec<H> {
    let (c, mut v, mut last) = (wide(class), vec![], 0);
    loop {
        // SAFETY: the class string is live.
        last = unsafe { FindWindowExW(0, last, c.as_ptr(), std::ptr::null()) };
        if last == 0 || v.contains(&last) {
            return v;
        }
        v.push(last);
    }
}

/// Shows or hides a window and nothing else. Hiding with ShowWindow hands the
/// focus on, and a game in full screen gives up when that moves.
pub fn show_quietly(w: H, on: bool) {
    // SAFETY: works on any handle. 0x17 = keep place, size, order and focus.
    unsafe { SetWindowPos(w, 0, 0, 0, 0, 0, if on { 0x57 } else { 0x97 }) };
}

pub fn activate(w: H) {
    // SAFETY: works on any handle.
    unsafe {
        if IsIconic(w) != 0 {
            ShowWindow(w, 9);
        }
        SetForegroundWindow(w);
    }
}

/// Brings a window of another program to the front, also when the last key
/// or click wasn't meant for us.
pub fn bring(w: H) {
    unsafe extern "system" {
        fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
    }
    // SAFETY: works on any handle; the threads are joined only for the switch.
    unsafe {
        let me = GetCurrentThreadId();
        let front = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let join = front != 0 && front != me && AttachThreadInput(me, front, 1) != 0;
        if IsIconic(w) != 0 {
            ShowWindow(w, 9);
        }
        SetForegroundWindow(w);
        if join {
            AttachThreadInput(me, front, 0);
        }
        if GetForegroundWindow() != w {
            // Windows listens to whoever pressed the last key. No keyboard
            // has F24, so no program minds it.
            keybd_event(0x87, 0, 0, 0);
            keybd_event(0x87, 0, 2, 0);
            SetForegroundWindow(w);
        }
    }
}

/// The build number of Windows, as in 10.0.26200.
pub fn build() -> u32 {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetNtVersionNumbers(major: *mut u32, minor: *mut u32, build: *mut u32);
    }
    let (mut a, mut b, mut c) = (0, 0, 0);
    // SAFETY: fills in three numbers. The top bits say what kind of build.
    unsafe { RtlGetNtVersionNumbers(&mut a, &mut b, &mut c) };
    c & 0xFFFF
}

/// Gives our own window the keyboard. Windows may refuse that to a program in
/// the background, but not when it shares input with the window in front.
pub fn focus(w: H) {
    // SAFETY: the two threads are only joined for the moment of the switch.
    unsafe {
        let me = GetCurrentThreadId();
        let front = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let join = front != 0 && front != me && AttachThreadInput(me, front, 1) != 0;
        ShowWindow(w, 5);
        SetForegroundWindow(w);
        SetFocus(w);
        if join {
            AttachThreadInput(me, front, 0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub handle: H,
    pub area: Rect,
    pub scale: f32,
}

#[link(name = "shcore")]
unsafe extern "system" {
    fn GetDpiForMonitor(m: H, kind: i32, x: *mut u32, y: *mut u32) -> i32;
}

pub fn monitors() -> Vec<Monitor> {
    extern "system" fn each(m: H, _: H, _: *const Rect, p: isize) -> i32 {
        // SAFETY: `p` is the Vec below, alive during the enumeration.
        unsafe {
            let mut i = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
            let (mut x, mut y) = (96, 96);
            if GetMonitorInfoW(m, &mut i) != 0 {
                GetDpiForMonitor(m, 0, &mut x, &mut y);
                (*(p as *mut Vec<Monitor>)).push(Monitor { handle: m, area: i.monitor, scale: x as f32 / 96.0 });
            }
        }
        1
    }
    let mut v: Vec<Monitor> = vec![];
    // SAFETY: see above.
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), each, &raw mut v as isize) };
    v
}

/// The day a week starts with in the user's region, 0 = Sunday.
pub fn first_weekday() -> i32 {
    let mut b = [0u16; 4];
    // SAFETY: the buffer length is passed along. 0x100C counts from Monday.
    unsafe { GetLocaleInfoEx(std::ptr::null(), 0x100C, b.as_mut_ptr(), 4) };
    (b[0].saturating_sub(48) as i32 + 1) % 7
}

pub fn cursor() -> Point {
    let mut p = Point::default();
    // SAFETY: writes one Point.
    unsafe { GetCursorPos(&mut p) };
    p
}

/// Keeps a window above another one of ours, and hides it along with that.
pub fn belongs_to(w: H, owner: H) {
    // SAFETY: our own windows. -8 = the owner.
    unsafe { SetWindowLongPtrW(w, -8, owner) };
}

/// What bars leave free of the main screen.
pub fn free_screen() -> Option<Rect> {
    // SAFETY: a plain query. 1 = the main screen.
    room(unsafe { MonitorFromPoint(Point { x: 0, y: 0 }, 1) }).map(|r| r.0)
}

/// Whether a window is maximised, and whether it still has a frame. Programs
/// take the frame off to fill the screen.
pub fn maximised(w: H) -> (bool, bool) {
    // SAFETY: plain queries. -16 = style, 0xC4_0000 = title bar or sizing edge.
    unsafe { (IsZoomed(w) != 0, GetWindowLongPtrW(w, -16) & 0xC4_0000 != 0) }
}

pub fn fills_a_screen(w: H, auto_hide: bool) -> bool {
    let r = window_rect(w);
    monitors().iter().any(|m| fills(r, m.area, maximised(w), auto_hide))
}

/// Whether a window covers a screen on purpose, as games and videos do. A
/// maximised window can cover it too: always when the bar takes no room, and
/// for a moment after pinning it.
pub fn fills(r: Rect, screen: Rect, (zoomed, framed): (bool, bool), auto_hide: bool) -> bool {
    let a = screen;
    !(zoomed && (framed || auto_hide)) && r.l <= a.l && r.t <= a.t && r.r >= a.r && r.b >= a.b
}

/// True while a mouse button is down, in any window.
pub fn mouse_held() -> bool {
    // SAFETY: plain queries.
    unsafe { GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0 }
}

pub fn monitor_at(p: Point) -> Option<Monitor> {
    // SAFETY: plain query.
    let m = unsafe { MonitorFromPoint(p, 2) };
    monitors().into_iter().find(|x| x.handle == m)
}

/// What a window has just been told about its next place and size.
#[repr(C)]
pub struct WindowPos {
    hwnd: H,
    after: H,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    flags: u32,
}

/// Whether Windows' taskbar slides in when the mouse is at the edge. Sanctum
/// sets it to that as well, but then hides it.
fn taskbar_slides() -> bool {
    let mut d = AppBarData { size: size_of::<AppBarData>() as u32, hwnd: 0, callback: 0, edge: 0, rc: Rect::default(), lp: 0 };
    // SAFETY: plain queries with live arguments. 4 = how the taskbar is set.
    unsafe { SHAppBarMessage(4, &mut d) & 1 != 0 && find_all("Shell_TrayWnd").iter().any(|w| IsWindowVisible(*w) != 0) }
}

/// Windows pushes a maximised window with a title bar over the edges when it
/// covers the whole screen. The thin border is a part of the title bar, so
/// without it the window stays where it is.
fn border(w: H, on: bool) {
    // SAFETY: own window. -16 = style, 0x80_0000 = that border, 0x40_0000 = the
    // rest of the title bar, which menus don't have.
    unsafe {
        let old = GetWindowLongPtrW(w, -16);
        let new = if on { old | 0x80_0000 } else { old & !0x80_0000 };
        if new != old && old & 0x40_0000 != 0 {
            SetWindowLongPtrW(w, -16, new);
        }
    }
}

/// Where a maximised window goes, and its screen. A line stays free for a
/// taskbar that slides in there.
fn room(monitor: H) -> Option<(Rect, Rect)> {
    let mut i = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
    // SAFETY: fills in one struct.
    let ok = unsafe { GetMonitorInfoW(monitor, &mut i) } != 0;
    i.work.b -= (i.work == i.monitor && taskbar_slides()) as i32;
    ok.then_some((i.work, i.monitor))
}

/// Windows lets a maximised window hang over the screen's edges, and its blur
/// fails there. This makes it fill the free screen instead. For message 0x46,
/// which comes before a window moves.
///
/// # Safety
/// `w` is a window of this thread and `lp` came with that message.
pub unsafe fn before_move(w: H, wp: usize, lp: isize) -> isize {
    // SAFETY: see above.
    unsafe {
        let zoomed = IsZoomed(w) != 0;
        if IsIconic(w) == 0 {
            border(w, !zoomed);
        }
        let result = DefWindowProcW(w, 0x46, wp, lp);
        if zoomed {
            fit_maximised(&mut *(lp as *mut WindowPos));
        }
        result
    }
}

/// Only this part of `before_move`, for programs that still call it themselves.
pub fn fit_maximised(p: &mut WindowPos) {
    let r = Rect::new(p.x, p.y, p.w, p.h);
    // SAFETY: a plain query. 1 and 2 in the flags = keeps its size, its place.
    // A minimised window is far outside.
    if p.flags & 3 == 0 && p.x > -30000 && let Some((k, _)) = room(unsafe { MonitorFromRect(&r, 2) }) {
        (p.x, p.y, p.w, p.h) = (k.l, k.t, k.w(), k.h());
    }
}

/// The same, for when Windows asks how large and where it is when maximised:
/// the second and third pair, seen from the screen's corner.
pub fn fit_limits(w: H, p: &mut [[i32; 2]; 5]) {
    // SAFETY: a plain query.
    if let Some((k, a)) = room(unsafe { MonitorFromWindow(w, 2) }) {
        p[1] = [k.w(), k.h()];
        p[2] = [k.l - a.l, k.t - a.t];
    }
}

pub fn dpi_aware() {
    // SAFETY: -4 = sharp on every monitor.
    unsafe { SetProcessDpiAwarenessContext(-4) };
}

/// Waits until a process has ended.
pub fn wait_for(process: u32, ms: u32) {
    // SAFETY: waits on a handle we own.
    unsafe {
        let h = OpenProcess(0x0010_0000, 0, process);
        if h != 0 {
            WaitForSingleObject(h, ms);
            CloseHandle(h);
        }
    }
}

/// False when another copy already runs.
pub fn only_copy(name: &str) -> bool {
    // SAFETY: the handle is kept open on purpose until the process ends.
    unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) != 0 && GetLastError() != 183 }
}

// ---- running things ----

pub fn open(file: &str, args: &str) -> bool {
    let (f, a) = (wide(file), wide(args));
    // SAFETY: strings outlive the call.
    unsafe { ShellExecuteW(0, std::ptr::null(), f.as_ptr(), if args.is_empty() { std::ptr::null() } else { a.as_ptr() }, std::ptr::null(), 1) > 32 }
}

/// The same, starting in a folder.
pub fn open_in(file: &str, args: &str, dir: &std::path::Path) -> bool {
    let (f, a, d) = (wide(file), wide(args), wide(&dir.to_string_lossy()));
    // SAFETY: strings outlive the call.
    unsafe { ShellExecuteW(0, std::ptr::null(), f.as_ptr(), if args.is_empty() { std::ptr::null() } else { a.as_ptr() }, d.as_ptr(), 1) > 32 }
}

/// The program Windows opens web pages with: (name, path).
pub fn browser() -> Option<(String, String)> {
    let get = |what: i32| {
        let (mut b, mut n) = ([0u16; 512], 512u32);
        // SAFETY: the buffer length is passed along.
        let ok = unsafe { AssocQueryStringW(0, what, wide("https").as_ptr(), std::ptr::null(), b.as_mut_ptr(), &mut n) } == 0;
        ok.then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(512)]))
    };
    Some((get(4)?, get(2)?))
}

/// Windows only lets programs that ask for it shut the computer down.
pub fn allow_shutdown() {
    // SAFETY: structs match the documented layouts.
    unsafe {
        let (mut token, mut luid) = (0, 0u64);
        if OpenProcessToken(GetCurrentProcess(), 0x28, &mut token) != 0 {
            LookupPrivilegeValueW(std::ptr::null(), wide("SeShutdownPrivilege").as_ptr(), &mut luid);
            AdjustTokenPrivileges(token, 0, &[1, luid as u32, (luid >> 32) as u32, 2], 0, null_mut(), null_mut());
            CloseHandle(token);
        }
    }
}

/// 0 = offline, 1 = no internet, 2 = online.
pub fn network() -> u8 {
    let mut hint = [0; 4];
    // SAFETY: the buffer is larger than the struct Windows fills in.
    let ok = unsafe { GetNetworkConnectivityHint(&mut hint) } == 0;
    match hint[0] {
        _ if !ok => 0,
        3 | 4 => 2,
        2 => 1,
        _ => 0,
    }
}

// ---- registry (current user only) ----

const HKCU: H = 0x8000_0001_u32 as i32 as isize;

pub fn reg_get(key: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    let (k, n) = (wide(key), wide(name));
    // SAFETY: the first call asks for the size, the second fills that many bytes.
    unsafe {
        let (mut kind, mut size) = (0, 0);
        // 0x1000FFFF: any type, and don't expand %VARIABLES%.
        if RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), 0x1000_FFFF, &mut kind, null_mut(), &mut size) != 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        (RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), 0x1000_FFFF, &mut kind, data.as_mut_ptr().cast(), &mut size) == 0).then(|| {
            data.truncate(size as usize);
            (kind, data)
        })
    }
}
pub fn reg_set(key: &str, name: &str, kind: u32, data: &[u8]) -> bool {
    // SAFETY: the data length is passed along.
    unsafe { RegSetKeyValueW(HKCU, wide(key).as_ptr(), wide(name).as_ptr(), kind, data.as_ptr().cast(), data.len() as u32) == 0 }
}
pub fn reg_del(key: &str, name: &str) {
    // SAFETY: strings outlive the call.
    unsafe { RegDeleteKeyValueW(HKCU, wide(key).as_ptr(), wide(name).as_ptr()) };
}
/// Removes the key only when nothing is left in it.
pub fn reg_del_empty(key: &str) {
    // SAFETY: the string outlives the call.
    unsafe { SHDeleteEmptyKeyW(HKCU, wide(key).as_ptr()) };
}
pub fn reg_text(s: &str) -> Vec<u8> {
    wide(s).iter().flat_map(|c| c.to_le_bytes()).collect()
}

// ---- COM ----

pub struct Com(pub Ptr);

impl Com {
    /// Reads entry `i` of the object's function table.
    ///
    /// # Safety
    /// `F` must be the exact signature of that entry.
    pub unsafe fn f<F: Copy>(&self, i: usize) -> F {
        // SAFETY: a COM pointer points at a pointer to its function table.
        unsafe { std::mem::transmute_copy(&*(*(self.0 as *const *const *const c_void)).add(i)) }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: entry 2 is always Release, and we own one reference.
        unsafe { (self.f::<extern "system" fn(Ptr) -> u32>(2))(self.0) };
    }
}

/// Takes ownership of a string Windows allocated.
pub(crate) unsafe fn take(p: *mut u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: Windows returns a zero-terminated string that we must free.
    unsafe {
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(s)
    }
}

pub const ITEM2: Guid = Guid(0x7e9fb0d3, 0x919f, 0x4307, [0xab, 0x2e, 0x9b, 0x18, 0x60, 0x31, 0x0c, 0x93]);
const ENUM_ITEMS: Guid = Guid(0x70629033, 0xe363, 0x4a28, [0xa5, 0x67, 0x0d, 0xb7, 0x80, 0x06, 0xe6, 0xd7]);
const ITEMS: Guid = Guid(0x94f60519, 0x2850, 0x4924, [0xaa, 0x5a, 0xd1, 0x5e, 0x84, 0x86, 0x80, 0x39]);
const IMAGES: Guid = Guid(0xbcc18b79, 0xba16, 0x442f, [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b]);
const STORE: Guid = Guid(0x886d8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);
const LINK_TARGET: PropKey = PropKey(Guid(0xb9b4b3fc, 0x2b51, 0x4a42, [0xb5, 0xd8, 0x32, 0x41, 0x46, 0xaf, 0xcf, 0x25]), 2);
const APP_ID: PropKey = PropKey(Guid(0x9f4c2855, 0x9f79, 0x4b39, [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3]), 5);

pub fn item(path: &str, iid: &Guid) -> Option<Com> {
    let mut out = null_mut();
    // SAFETY: the string outlives the call.
    unsafe { SHCreateItemFromParsingName(wide(path).as_ptr(), null_mut(), iid, &mut out) };
    (!out.is_null()).then(|| Com(out))
}

fn item_name(i: &Com, kind: u32) -> Option<String> {
    let mut p = null_mut();
    // SAFETY: entry 5 of IShellItem is GetDisplayName.
    unsafe {
        (i.f::<extern "system" fn(Ptr, u32, *mut *mut u16) -> i32>(5))(i.0, kind, &mut p);
        take(p)
    }
}

/// What a program registered to be told about clicks on its notifications.
pub fn toast_activator(id: &str) -> Option<Guid> {
    #[link(name = "ole32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn CLSIDFromString(s: *const u16, out: *mut Guid) -> i32;
    }
    const ITEM2: Guid = Guid(0x7e9fb0d3, 0x919f, 0x4307, [0xab, 0x2e, 0x9b, 0x18, 0x60, 0x31, 0x0c, 0x93]);
    const ACTIVATOR: PropKey = PropKey(APP_ID.0, 26);
    let (k, n) = (wide(&format!("AppUserModelId\\{id}")), wide("CustomActivator"));
    let (mut b, mut size, mut kind) = ([0u16; 64], 126u32, 0);
    let mut g = Guid(0, 0, 0, [0; 8]);
    // SAFETY: the size of the buffer is passed along, with room for a zero;
    // 0x80000000 = the classes of all programs, 2 = text.
    unsafe {
        if RegGetValueW(0x8000_0000_u32 as i32 as isize, k.as_ptr(), n.as_ptr(), 2, &mut kind, b.as_mut_ptr().cast(), &mut size) == 0 && CLSIDFromString(b.as_ptr(), &mut g) >= 0 {
            return Some(g);
        }
    }
    // Older ones have it in their shortcut in the Start menu.
    let mut dirs: Vec<_> = ["APPDATA", "PROGRAMDATA"].iter().filter_map(std::env::var_os).map(|d| std::path::Path::new(&d).join("Microsoft\\Windows\\Start Menu\\Programs")).collect();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(p);
                continue;
            }
            if p.extension().is_none_or(|x| x != "lnk") {
                continue;
            }
            let Some(i) = item(&p.to_string_lossy(), &ITEM2) else { continue };
            let mut s = null_mut();
            // SAFETY: entries 16 and 13 of IShellItem2 are GetString and GetCLSID.
            unsafe {
                (i.f::<extern "system" fn(Ptr, *const PropKey, *mut *mut u16) -> i32>(16))(i.0, &APP_ID, &mut s);
                if take(s).is_some_and(|s| s.eq_ignore_ascii_case(id)) && (i.f::<extern "system" fn(Ptr, *const PropKey, *mut Guid) -> i32>(13))(i.0, &ACTIVATOR, &mut g) == 0 && g.0 != 0 {
                    return Some(g);
                }
            }
        }
    }
    None
}

/// Every app in the Start menu as (name, id). Launch with `shell:AppsFolder\id`.
pub fn start_apps() -> Vec<(String, String)> {
    let mut v = vec![];
    let Some(folder) = item("shell:AppsFolder", &ITEM2) else { return v };
    let mut out = null_mut();
    // SAFETY: entry 3 of IShellItem is BindToHandler, entry 3 of IEnumShellItems is Next.
    unsafe {
        (folder.f::<extern "system" fn(Ptr, Ptr, *const Guid, *const Guid, *mut Ptr) -> i32>(3))(folder.0, null_mut(), &ITEMS, &ENUM_ITEMS, &mut out);
        if out.is_null() {
            return v;
        }
        let list = Com(out);
        loop {
            let (mut one, mut got) = (null_mut(), 0);
            (list.f::<extern "system" fn(Ptr, u32, *mut Ptr, *mut u32) -> i32>(3))(list.0, 1, &mut one, &mut got);
            if got == 0 || one.is_null() {
                return v;
            }
            let i = Com(one);
            if let (Some(name), Some(id)) = (item_name(&i, 0), item_name(&i, 0x8001_8001)) {
                v.push((name, id));
            }
        }
    }
}

/// (target program, app id) of a shortcut.
pub fn link_target(path: &str) -> (Option<String>, Option<String>) {
    let Some(i) = item(path, &ITEM2) else { return (None, None) };
    let get = |k: &PropKey| {
        let mut p = null_mut();
        // SAFETY: entry 17 of IShellItem2 is GetString.
        unsafe {
            (i.f::<extern "system" fn(Ptr, *const PropKey, *mut *mut u16) -> i32>(17))(i.0, k, &mut p);
            take(p)
        }
    };
    (get(&LINK_TARGET), get(&APP_ID))
}

pub fn window_app_id(w: H) -> Option<String> {
    let mut out = null_mut();
    // SAFETY: we own the store Windows hands out.
    unsafe {
        SHGetPropertyStoreForWindow(w, &STORE, &mut out);
        if out.is_null() {
            return None;
        }
        prop_text(&Com(out), &APP_ID)
    }
}

/// A text from an IPropertyStore.
pub(crate) fn prop_text(s: &Com, key: &PropKey) -> Option<String> {
    // SAFETY: entry 5 is GetValue; the variant is 24 bytes and freed after use.
    unsafe {
        let mut v = [0u64; 3];
        (s.f::<extern "system" fn(Ptr, *const PropKey, Ptr) -> i32>(5))(s.0, key, v.as_mut_ptr().cast());
        // 31 = a UTF-16 string.
        let r = if v[0] as u16 == 31 && v[1] != 0 {
            let p = v[1] as *const u16;
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
        } else {
            None
        };
        PropVariantClear(v.as_mut_ptr().cast());
        r.filter(|s| !s.is_empty())
    }
}

// ---- pictures ----

/// Straight (not premultiplied) red, green, blue, alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[u8; 4]>,
}

fn bitmap(b: H, premultiplied: bool) -> Option<Image> {
    // SAFETY: the pixel buffer matches the size in the header.
    unsafe {
        let mut info = [0i32; 8];
        if GetObjectW(b, 32, info.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (w, h) = (info[1], info[2].abs());
        if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
            return None;
        }
        let mut raw = vec![0u32; (w * h) as usize];
        let dc = GetDC(0);
        let ok = GetDIBits(dc, b, 0, h as u32, raw.as_mut_ptr(), &mut BitmapInfo::rgba(w, h), 0);
        ReleaseDC(0, dc);
        if ok == 0 {
            return None;
        }
        // Old pictures have no transparency and leave that byte empty.
        let solid = raw.iter().all(|p| p >> 24 == 0);
        let px = raw.iter().map(|p| {
            let [b, g, r, a] = p.to_le_bytes();
            let a = if solid { 255 } else { a };
            let un = |c: u8| if premultiplied && a > 0 && !solid { (c as u32 * 255 / a as u32).min(255) as u8 } else { c };
            [un(r), un(g), un(b), a]
        });
        Some(Image { w, h, px: px.collect() })
    }
}

/// The icon of any file, shortcut or `shell:AppsFolder\...` entry.
pub fn file_icon(path: &str, size: i32) -> Option<Image> {
    // Windows keeps showing the old icon of a program that was built again,
    // so those we build are read straight from the file.
    let own = std::path::Path::new(&path.to_lowercase()).parent().is_some_and(|p| p.ends_with("target\\release"));
    if own && let Some(i) = own_icon(path, size) {
        return Some(i);
    }
    file_image(path, size, 4)
}

fn own_icon(path: &str, size: i32) -> Option<Image> {
    let (mut i, mut id) = (0, 0);
    // SAFETY: asks for one icon and has room for one.
    unsafe {
        if PrivateExtractIconsW(wide(path).as_ptr(), 0, size, size, &mut i, &mut id, 1, 0) != 1 || i == 0 {
            return None;
        }
        let r = icon_image(i, size);
        DestroyIcon(i);
        r
    }
}

/// A real preview of a picture, video or document, if Windows can make one.
pub fn thumbnail(path: &str, size: i32) -> Option<Image> {
    file_image(path, size, 8)
}

fn file_image(path: &str, size: i32, flags: i32) -> Option<Image> {
    let i = item(path, &IMAGES)?;
    let mut b: H = 0;
    // SAFETY: entry 3 of IShellItemImageFactory is GetImage; SIZE is two i32
    // passed by value, which is one 64-bit register.
    unsafe {
        (i.f::<extern "system" fn(Ptr, [i32; 2], i32, *mut H) -> i32>(3))(i.0, [size, size], flags, &mut b);
        if b == 0 {
            return None;
        }
        let r = bitmap(b, true);
        DeleteObject(b);
        r
    }
}

pub fn icon_image(i: H, size: i32) -> Option<Image> {
    if i == 0 {
        return None;
    }
    // Drawn over black and over white: the difference gives the transparency,
    // which also works for old icons that use a mask.
    let over = |back: u32| -> Option<Vec<u32>> {
        // SAFETY: the bitmap is read before it is deleted, and the DC is ours.
        unsafe {
            let dc = CreateCompatibleDC(0);
            let mut bits = null_mut();
            let b = CreateDIBSection(dc, &BitmapInfo::rgba(size, size), 0, &mut bits, 0, 0);
            if b == 0 {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, b);
            let px = std::slice::from_raw_parts_mut(bits, (size * size) as usize);
            px.fill(back);
            let ok = DrawIconEx(dc, 0, 0, i, size, size, 0, 0, 3);
            let v = px.to_vec();
            SelectObject(dc, old);
            DeleteObject(b);
            DeleteDC(dc);
            (ok != 0).then_some(v)
        }
    };
    let (black, white) = (over(0)?, over(0x00FF_FFFF)?);
    let px = black.iter().zip(&white).map(|(k, w)| {
        let ([b, g, r, _], [_, wg, _, _]) = (k.to_le_bytes(), w.to_le_bytes());
        let a = 255 - wg.saturating_sub(g);
        let un = |c: u8| if a > 0 { (c as u32 * 255 / a as u32).min(255) as u8 } else { 0 };
        [un(r), un(g), un(b), a]
    });
    Some(Image { w: size, h: size, px: px.collect() })
}

pub fn window_icon(w: H, size: i32) -> Option<Image> {
    Some(big_icon(w)).filter(|i| *i != 0).and_then(|i| icon_image(i, size))
}

/// The icon a window shows, or 0. It belongs to that window.
pub fn big_icon(w: H) -> H {
    // SAFETY: icons returned by a window belong to it, so nothing is freed.
    unsafe {
        for kind in [1, 2, 0] {
            let mut i = 0;
            SendMessageTimeoutW(w, 0x7F, kind, 0, 2, 100, &mut i);
            if i != 0 {
                return i as H;
            }
        }
        [-14, -34].into_iter().map(|c| GetClassLongPtrW(w, c)).find(|i| *i != 0).unwrap_or(0) as H
    }
}

/// True when the handle is a usable icon.
pub fn is_icon(i: H) -> bool {
    // SAFETY: the two bitmaps are copies that we must delete.
    unsafe {
        let mut info: IconInfo = std::mem::zeroed();
        let ok = i != 0 && GetIconInfo(i, &mut info) != 0;
        if ok {
            DeleteObject(info.mask);
            DeleteObject(info.color);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_files_are_not_a_crash() {
        unsafe { CoInitializeEx(null_mut(), 2) };
        assert!(file_icon("C:\\no such file.exe", 32).is_none());
        assert_eq!(link_target("C:\\gone.lnk"), (None, None));
    }
}
