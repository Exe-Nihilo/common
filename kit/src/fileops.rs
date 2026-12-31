//! Copying, moving, deleting, the file clipboard, dragging and Windows' own
//! right-click menu. The heavy lifting is done by Windows, so its progress
//! windows, conflict questions and Recycle Bin all work as usual.

use crate::win::{self, *};
use std::{cell::RefCell, mem::size_of, path::Path, path::PathBuf, ptr::null_mut};

#[repr(C)]
struct ExecuteInfo {
    size: u32,
    mask: u32,
    hwnd: H,
    verb: *const u16,
    file: *const u16,
    args: *const u16,
    dir: *const u16,
    show: i32,
    app: H,
    list: Ptr,
    class: *const u16,
    key: H,
    hot: u32,
    icon: H,
    process: H,
}
#[repr(C)]
struct InvokeInfo {
    size: u32,
    mask: u32,
    hwnd: H,
    verb: usize,
    args: *const u8,
    dir: *const u8,
    show: i32,
    hot: u32,
    icon: H,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragQueryFileW(d: H, i: u32, s: *mut u16, n: u32) -> u32;
    fn DragQueryPoint(d: H, p: *mut Point) -> i32;
    fn DragFinish(d: H);
    pub fn DragAcceptFiles(w: H, on: i32);
    fn SHParseDisplayName(s: *const u16, ctx: Ptr, out: *mut Ptr, want: u32, got: *mut u32) -> i32;
    fn SHCreateShellItemArrayFromIDLists(n: u32, l: *const Ptr, out: *mut Ptr) -> i32;
    fn SHDoDragDrop(w: H, data: Ptr, source: Ptr, allowed: u32, done: *mut u32) -> i32;
    fn ShellExecuteExW(i: *mut ExecuteInfo) -> i32;
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: H, out: *mut *mut u16) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    pub fn OleInitialize(r: Ptr) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Ptr, ctx: u32, iid: *const Guid, out: *mut Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
}
#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(w: H) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(f: u32, m: H) -> H;
    fn GetClipboardData(f: u32) -> H;
    fn RegisterClipboardFormatW(s: *const u16) -> u32;
    fn CreatePopupMenu() -> H;
    fn DestroyMenu(m: H) -> i32;
    fn TrackPopupMenu(m: H, flags: u32, x: i32, y: i32, r: i32, w: H, rc: *const Rect) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, n: usize) -> H;
    fn GlobalLock(m: H) -> *mut u8;
    fn GlobalUnlock(m: H) -> i32;
    fn GlobalSize(m: H) -> usize;
    fn GlobalFree(m: H) -> H;
    fn MoveFileExW(a: *const u16, b: *const u16, flags: u32) -> i32;
    fn GetCompressedFileSizeW(p: *const u16, high: *mut u32) -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(s: *const u16) -> u32;
    fn GetVolumeInformationW(root: *const u16, name: *mut u16, n: u32, serial: *mut u32, max: *mut u32, flags: *mut u32, fs: *mut u16, m: u32) -> i32;
    fn GetDiskFreeSpaceExW(root: *const u16, free: *mut u64, total: *mut u64, all: *mut u64) -> i32;
    fn FindFirstChangeNotificationW(p: *const u16, deep: i32, what: u32) -> H;
    fn FindNextChangeNotification(h: H) -> i32;
    fn FindCloseChangeNotification(h: H) -> i32;
    fn FileTimeToSystemTime(f: *const u64, s: *mut SystemTime) -> i32;
    fn SystemTimeToTzSpecificLocalTime(z: Ptr, a: *const SystemTime, b: *mut SystemTime) -> i32;
}

fn wide_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain([0]).collect()
}

// ---- copy, move, delete ----

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// The flag adds " - Copy" to names that are taken instead of asking.
    Copy(Vec<PathBuf>, PathBuf, bool),
    Move(Vec<PathBuf>, PathBuf),
    /// To the Recycle Bin.
    Recycle(Vec<PathBuf>),
    /// For good. Windows asks first.
    Erase(Vec<PathBuf>),
}

/// Blocks until done, so call it from a thread of its own.
/// Ok(false) means that the user cancelled some or all of it.
pub fn run(job: &Job, owner: H) -> Result<bool, String> {
    const CLASS: Guid = Guid(0x3ad05575, 0x8857, 0x4850, [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09]);
    const IID: Guid = Guid(0x947aab5f, 0x0a5c, 0x4c13, [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8]);
    let failed = |hr: i32| format!("Windows reported error 0x{:08X}", hr as u32);
    let shell = |p: &Path| item(&p.to_string_lossy().replace('/', "\\"), &ITEM).ok_or(format!("{} can't be found", p.display()));
    // SAFETY: function numbers and signatures follow IFileOperation. All
    // objects stay alive until the work is done.
    unsafe {
        CoInitializeEx(null_mut(), 2);
        let mut p = null_mut();
        let hr = CoCreateInstance(&CLASS, null_mut(), 23, &IID, &mut p);
        if p.is_null() {
            return Err(failed(hr));
        }
        let op = Com(p);
        // 0x40 allow undo, 0x200 no question about new folders,
        // 0x10 no question at all, 0x4000 but do warn before erasing,
        // 0x8 rename on collision, 0x80000 use the Recycle Bin.
        let flags = match job {
            Job::Copy(_, _, rename) => 0x240 | if *rename { 8 } else { 0 },
            Job::Move(..) => 0x240,
            Job::Recycle(_) => 0x40 | 0x10 | 0x4000 | 0x80000,
            Job::Erase(_) => 0x4000,
        };
        (op.f::<extern "system" fn(Ptr, u32) -> i32>(5))(op.0, flags);
        (op.f::<extern "system" fn(Ptr, H) -> i32>(9))(op.0, owner);
        type Two = extern "system" fn(Ptr, Ptr, Ptr, *const u16, Ptr) -> i32;
        type One = extern "system" fn(Ptr, Ptr, Ptr) -> i32;
        let (from, to) = match job {
            Job::Copy(f, t, _) | Job::Move(f, t) => (f, Some(shell(t)?)),
            Job::Recycle(f) | Job::Erase(f) => (f, None),
        };
        let mut items = vec![];
        for f in from {
            let i = shell(f)?;
            let hr = match &to {
                Some(t) => (op.f::<Two>(if matches!(job, Job::Move(..)) { 14 } else { 16 }))(op.0, i.0, t.0, std::ptr::null(), null_mut()),
                None => (op.f::<One>(18))(op.0, i.0, null_mut()),
            };
            if hr < 0 {
                return Err(failed(hr));
            }
            items.push(i);
        }
        let hr = (op.f::<extern "system" fn(Ptr) -> i32>(21))(op.0);
        let mut stopped = 0;
        (op.f::<extern "system" fn(Ptr, *mut i32) -> i32>(22))(op.0, &mut stopped);
        // 0x80270000 = cancelled in one of Windows' own questions.
        if hr as u32 == 0x8027_0000 || stopped != 0 {
            return Ok(false);
        }
        if hr < 0 { Err(failed(hr)) } else { Ok(true) }
    }
}

/// Renames without ever replacing something that already exists.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    // SAFETY: both strings outlive the call. 2 = may cross drives.
    if unsafe { MoveFileExW(wide_path(from).as_ptr(), wide_path(to).as_ptr(), 2) } == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

/// What a compressed or sparse file really takes up.
pub fn size_on_disk(p: &Path) -> Option<u64> {
    let mut high = 0;
    // SAFETY: the string and the number outlive the call.
    let low = unsafe { GetCompressedFileSizeW(wide_path(p).as_ptr(), &mut high) };
    // Either an error or, very rarely, a real size; then the caller's guess is close.
    (low != u32::MAX).then_some((high as u64) << 32 | low as u64)
}

// ---- clipboard and dropped files ----

const FILES: u32 = 15;

/// The layout Windows uses for a list of files: a header, then the names.
fn file_list(paths: &[PathBuf]) -> Vec<u8> {
    let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    for p in paths {
        b.extend(wide_path(p).iter().flat_map(|c| c.to_le_bytes()));
    }
    b.extend([0, 0]);
    b
}

fn memory(b: &[u8]) -> H {
    // SAFETY: writes exactly the allocated size.
    unsafe {
        let m = GlobalAlloc(2, b.len());
        let p = GlobalLock(m);
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            GlobalUnlock(m);
        }
        m
    }
}

fn read_list(m: H) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    // SAFETY: the buffer has room for the length Windows reports.
    unsafe {
        (0..DragQueryFileW(m, u32::MAX, null_mut(), 0))
            .map(|i| {
                let mut s = vec![0; DragQueryFileW(m, i, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(m, i, s.as_mut_ptr(), s.len() as u32);
                std::ffi::OsString::from_wide(&s[..n as usize]).into()
            })
            .collect()
    }
}

fn effect_format() -> u32 {
    // SAFETY: the string outlives the call.
    unsafe { RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr()) }
}

pub fn clip_files(w: H, paths: &[PathBuf], cut: bool) -> bool {
    // SAFETY: Windows owns the memory once it accepted it.
    unsafe {
        if OpenClipboard(w) == 0 {
            return false;
        }
        EmptyClipboard();
        let list = memory(&file_list(paths));
        let ok = SetClipboardData(FILES, list) != 0;
        if !ok {
            GlobalFree(list);
        }
        SetClipboardData(effect_format(), memory(&(if cut { 2u32 } else { 5 }).to_le_bytes()));
        CloseClipboard();
        ok
    }
}

/// The copied files and whether they were cut.
pub fn clipped_files(w: H) -> Option<(Vec<PathBuf>, bool)> {
    // SAFETY: the memory stays valid while the clipboard is open.
    unsafe {
        if OpenClipboard(w) == 0 {
            return None;
        }
        let files = match GetClipboardData(FILES) {
            0 => vec![],
            m => read_list(m),
        };
        let mut cut = false;
        let e = GetClipboardData(effect_format());
        if e != 0 && GlobalSize(e) >= 4 {
            let p = GlobalLock(e);
            cut = !p.is_null() && *(p as *const u32) & 2 != 0;
            GlobalUnlock(e);
        }
        CloseClipboard();
        (!files.is_empty()).then_some((files, cut))
    }
}

pub fn clear_clipboard(w: H) {
    // SAFETY: plain calls in the documented order.
    unsafe {
        if OpenClipboard(w) != 0 {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}

pub fn clip_text(w: H, s: &str) {
    let b: Vec<u8> = wide(s).iter().flat_map(|c| c.to_le_bytes()).collect();
    // SAFETY: as in clip_files. 13 = UTF-16 text.
    unsafe {
        if OpenClipboard(w) != 0 {
            EmptyClipboard();
            SetClipboardData(13, memory(&b));
            CloseClipboard();
        }
    }
}

/// Copies the picture in a file, not the file. False leaves the clipboard alone.
pub fn clip_picture(w: H, file: &Path) -> bool {
    let Some((wide_, high, px)) = crate::gfx::picture_file(file) else { return false };
    // A header, then the rows from the bottom up. 1 = one layer, 32 bits.
    let mut b: Vec<u8> = [40, wide_, high, 1 | 32 << 16, 0, px.len() as i32 * 4, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
    b.reserve(px.len() * 4);
    for row in px.chunks(wide_ as usize).rev() {
        b.extend(row.iter().flat_map(|p| p.to_le_bytes()));
    }
    // Programs that know it take the file's own bytes, with see-through parts.
    let png = std::fs::read(file).ok().filter(|b| b.starts_with(b"\x89PNG"));
    // SAFETY: as in clip_files. 8 = a bitmap without a screen.
    unsafe {
        if OpenClipboard(w) == 0 {
            return false;
        }
        EmptyClipboard();
        let m = memory(&b);
        let ok = SetClipboardData(8, m) != 0;
        if !ok {
            GlobalFree(m);
        }
        if let Some(p) = png {
            SetClipboardData(RegisterClipboardFormatW(wide("PNG").as_ptr()), memory(&p));
        }
        CloseClipboard();
        ok
    }
}

pub fn clipped_text(w: H) -> Option<String> {
    // SAFETY: reads at most the size of the memory block.
    unsafe {
        if OpenClipboard(w) == 0 {
            return None;
        }
        let m = GetClipboardData(13);
        let p = if m == 0 { null_mut() } else { GlobalLock(m) };
        let s = (!p.is_null()).then(|| {
            let all = std::slice::from_raw_parts(p as *const u16, GlobalSize(m) / 2);
            let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
            GlobalUnlock(m);
            s
        });
        CloseClipboard();
        s
    }
}

/// Files as if they had been dropped at the top left corner, for tests.
pub fn pack(paths: &[PathBuf]) -> H {
    memory(&file_list(paths))
}

/// Files dropped on a window (WM_DROPFILES) and where.
pub fn dropped(d: H) -> (Vec<PathBuf>, Point) {
    let mut p = Point::default();
    let v = read_list(d);
    // SAFETY: the handle came with the message and is released once.
    unsafe {
        DragQueryPoint(d, &mut p);
        DragFinish(d);
    }
    (v, p)
}

// ---- dragging out and Windows' own menu ----

const ITEM: Guid = Guid(0x43826d1e, 0xe718, 0x42ee, [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe]);

fn together(paths: &[PathBuf], handler: &Guid, iid: &Guid) -> Option<Com> {
    // SAFETY: every id list is freed once; entry 3 of IShellItemArray is
    // BindToHandler.
    unsafe {
        let mut ids = vec![];
        for p in paths {
            let mut id = null_mut();
            SHParseDisplayName(wide_path(p).as_ptr(), null_mut(), &mut id, 0, null_mut());
            if !id.is_null() {
                ids.push(id);
            }
        }
        let mut a = null_mut();
        if !ids.is_empty() {
            SHCreateShellItemArrayFromIDLists(ids.len() as u32, ids.as_ptr(), &mut a);
        }
        ids.into_iter().for_each(|i| CoTaskMemFree(i));
        if a.is_null() {
            return None;
        }
        let a = Com(a);
        let mut out = null_mut();
        (a.f::<extern "system" fn(Ptr, Ptr, *const Guid, *const Guid, *mut Ptr) -> i32>(3))(a.0, null_mut(), handler, iid, &mut out);
        (!out.is_null()).then(|| Com(out))
    }
}

/// Lets the user drag files to any program. Returns once they let go.
pub fn drag(w: H, paths: &[PathBuf]) {
    const DATA: Guid = Guid(0xb8c0bd9f, 0xed24, 0x455c, [0x83, 0xe6, 0xd5, 0x39, 0x0c, 0x4f, 0xe8, 0xc4]);
    const IID: Guid = Guid(0x0000010e, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    if let Some(d) = together(paths, &DATA, &IID) {
        // Preparing can take a moment the first time. If the button is up by
        // now, the files would land wherever the mouse happens to be.
        // SAFETY: a plain query. 1 = left button, or 2 when they are swapped.
        if unsafe { GetAsyncKeyState(1) >= 0 && GetAsyncKeyState(2) >= 0 } {
            return;
        }
        let mut done = 0;
        // SAFETY: Windows supplies the drag source when none is given.
        unsafe { SHDoDragDrop(w, d.0, null_mut(), 7, &mut done) };
    }
}

thread_local! {
    /// The open menu, which draws its own submenus through our window.
    static MENU: RefCell<Option<Com>> = const { RefCell::new(None) };
}

/// Pass WM_INITMENUPOPUP, WM_DRAWITEM and WM_MEASUREITEM here.
pub fn menu_message(m: u32, wp: usize, lp: isize) -> bool {
    MENU.with_borrow(|c| {
        // SAFETY: entry 6 of IContextMenu2 is HandleMenuMsg.
        c.as_ref().is_some_and(|c| unsafe { (c.f::<extern "system" fn(Ptr, u32, usize, isize) -> i32>(6))(c.0, m, wp, lp) } == 0)
    })
}

/// The menu object, the filled menu and the number of its entries.
fn query_menu(paths: &[PathBuf]) -> Option<(Com, H, i32)> {
    const UI: Guid = Guid(0x3981e225, 0xf559, 0x11d3, [0x8e, 0x3a, 0x00, 0xc0, 0x4f, 0x68, 0x37, 0xd5]);
    const IID: Guid = Guid(0x000214e4, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    const IID2: Guid = Guid(0x000214f4, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    let c = together(paths, &UI, &IID)?;
    // SAFETY: entry 0 is always QueryInterface; the newer version of the
    // object, which draws icons, has QueryContextMenu as entry 3 as well.
    unsafe {
        let mut p = null_mut();
        (c.f::<extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32>(0))(c.0, &IID2, &mut p);
        if p.is_null() {
            return None;
        }
        let c = Com(p);
        let m = CreatePopupMenu();
        let r = (c.f::<extern "system" fn(Ptr, H, u32, u32, u32, u32) -> i32>(3))(c.0, m, 0, 1, 0x7FFF, 0);
        Some((c, m, r & 0xFFFF))
    }
}

/// Shows Windows' full right-click menu, with what other programs added.
pub fn windows_menu(w: H, paths: &[PathBuf], at: Point) {
    let Some((c, m, _)) = query_menu(paths) else { return };
    let raw = c.0;
    // SAFETY: entry 4 of IContextMenu is InvokeCommand. `raw` stays alive in
    // MENU until the end.
    unsafe {
        let invoke = c.f::<extern "system" fn(Ptr, *const InvokeInfo) -> i32>(4);
        MENU.set(Some(c));
        let id = TrackPopupMenu(m, 0x100, at.x, at.y, 0, w, std::ptr::null());
        if id > 0 {
            invoke(raw, &InvokeInfo { size: size_of::<InvokeInfo>() as u32, mask: 0, hwnd: w, verb: id as usize - 1, args: std::ptr::null(), dir: std::ptr::null(), show: 1, hot: 0, icon: 0 });
        }
        DestroyMenu(m);
    }
    MENU.set(None);
}

/// Opens a file. Verbs: "" for the usual, "openas" to choose a program,
/// "properties" for its details.
pub fn execute(w: H, path: &Path, verb: &str) -> bool {
    let (p, v) = (wide_path(path), wide(verb));
    let dir = path.parent().map(wide_path);
    let mut i = ExecuteInfo {
        size: size_of::<ExecuteInfo>() as u32,
        mask: if verb == "properties" { 0xC } else { 0 },
        hwnd: w,
        verb: if verb.is_empty() { std::ptr::null() } else { v.as_ptr() },
        file: p.as_ptr(),
        args: std::ptr::null(),
        dir: dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
        show: 1,
        app: 0,
        list: null_mut(),
        class: std::ptr::null(),
        key: 0,
        hot: 0,
        icon: 0,
        process: 0,
    };
    // SAFETY: all strings outlive the call.
    unsafe { ShellExecuteExW(&mut i) != 0 }
}

// ---- places ----

pub fn known_folders() -> Vec<(&'static str, &'static str, PathBuf)> {
    const LIST: [(&str, &str, Guid); 6] = [
        ("Desktop", "\u{E8FC}", Guid(0xB4BFCC3A, 0xDB2C, 0x424C, [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41])),
        ("Documents", "\u{E8A5}", Guid(0xFDD39AD0, 0x238F, 0x46AF, [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7])),
        ("Downloads", "\u{E896}", Guid(0x374DE290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B])),
        ("Pictures", "\u{E91B}", Guid(0x33E28130, 0x4E1E, 0x4676, [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB])),
        ("Music", "\u{E8D6}", Guid(0x4BD8D571, 0x6D19, 0x48D3, [0xBE, 0x97, 0x42, 0x22, 0x20, 0x08, 0x0E, 0x43])),
        ("Videos", "\u{E8B2}", Guid(0x18989B1D, 0x99B5, 0x455B, [0x84, 0x1C, 0xAB, 0x7C, 0x74, 0xE4, 0xDD, 0xFC])),
    ];
    LIST.iter()
        .filter_map(|(name, glyph, id)| {
            let mut p = null_mut();
            // SAFETY: Windows allocates the string and `take` frees it.
            let path = unsafe {
                SHGetKnownFolderPath(id, 0, 0, &mut p);
                win::take(p)
            }?;
            Some((*name, *glyph, PathBuf::from(path)))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub root: PathBuf,
    pub name: String,
    pub free: u64,
    pub total: u64,
}

/// Can wait on sleeping disks, so call it from a thread.
pub fn drives() -> Vec<Drive> {
    // SAFETY: all buffers are live locals with their sizes passed along.
    unsafe {
        let bits = GetLogicalDrives();
        (0..26u8)
            .filter(|i| bits & (1 << i) != 0)
            .filter_map(|i| {
                let letter = (b'A' + i) as char;
                let root = format!("{letter}:\\");
                let r = wide(&root);
                let (mut b, mut free, mut total) = ([0u16; 64], 0, 0);
                // Empty card readers and DVD drives have no size.
                if GetDiskFreeSpaceExW(r.as_ptr(), &mut free, &mut total, null_mut()) == 0 {
                    return None;
                }
                GetVolumeInformationW(r.as_ptr(), b.as_mut_ptr(), 64, null_mut(), null_mut(), null_mut(), null_mut(), 0);
                let label = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
                let label = if !label.is_empty() { label } else if GetDriveTypeW(r.as_ptr()) == 4 { "Network".into() } else { "Drive".into() };
                Some(Drive { name: format!("{label} ({letter}:)"), root: root.into(), free, total })
            })
            .collect()
    }
}

/// Whether a folder is on another computer.
pub fn remote(p: &Path) -> bool {
    let root: std::path::PathBuf = p.components().take(2).collect();
    // SAFETY: the string outlives the call. 4 = network drive.
    p.starts_with(r"\\") || unsafe { GetDriveTypeW(wide_path(&root).as_ptr()) } == 4
}

/// Tells when something in a folder changes. Must be made on a thread that
/// lives as long as the watch.
pub struct Watch(H);
// SAFETY: a plain kernel handle, usable from any thread.
unsafe impl Send for Watch {}

impl Watch {
    pub fn new(p: &Path) -> Option<Self> {
        // SAFETY: names, sizes and write times (1 | 2 | 8 | 16), not subfolders.
        let h = unsafe { FindFirstChangeNotificationW(wide_path(p).as_ptr(), 0, 0x1B) };
        (h != -1 && h != 0).then(|| Self(h))
    }
    pub fn changed(&self) -> bool {
        // SAFETY: our own handle; a zero wait never blocks.
        unsafe { WaitForSingleObject(self.0, 0) == 0 && FindNextChangeNotification(self.0) != 0 }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: closed exactly once.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

/// Windows' file time as local time.
pub fn local_time(t: u64) -> SystemTime {
    let (mut a, mut b) = (SystemTime::default(), SystemTime::default());
    // SAFETY: plain conversions between live locals.
    unsafe {
        FileTimeToSystemTime(&t, &mut a);
        SystemTimeToTzSpecificLocalTime(null_mut(), &a, &mut b);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, s: Ptr) -> H;
        fn SetProcessWindowStation(s: H) -> i32;
        fn CreateDesktopW(name: *const u16, d: Ptr, m: Ptr, flags: u32, access: u32, s: Ptr) -> H;
        fn SetThreadDesktop(d: H) -> i32;
    }

    /// Only does something in the process that the next test starts.
    #[test]
    fn clipboard_child() {
        if std::env::var_os("SATCHEL_CLIP_CHILD").is_none() {
            return;
        }
        // A window station of our own has its own clipboard, so the user's
        // is never touched.
        unsafe {
            let s = CreateWindowStationW(std::ptr::null(), 0, 0x37F, null_mut());
            assert!(s != 0 && SetProcessWindowStation(s) != 0);
            let d = CreateDesktopW(wide("test").as_ptr(), null_mut(), null_mut(), 0, 0x1FF, null_mut());
            assert!(d != 0 && SetThreadDesktop(d) != 0);
            let w = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), 0, 0, 0, 1, 1, 0, 0, 0, null_mut());
            assert!(w != 0);
            assert_eq!(clipped_files(w), None, "must start empty");
            let v = vec![PathBuf::from("C:\\a b\\é.txt"), PathBuf::from("D:\\x")];
            assert!(clip_files(w, &v, true));
            assert_eq!(clipped_files(w), Some((v.clone(), true)));
            assert!(clip_files(w, &v, false));
            assert_eq!(clipped_files(w), Some((v, false)));
            clip_text(w, "héllo");
            assert_eq!((clipped_text(w).as_deref(), clipped_files(w)), (Some("héllo"), None));
            // A blue and a red pixel above a green and a white one.
            crate::gfx::start();
            let f = std::env::temp_dir().join(format!("satchel-clip-{}.bmp", std::process::id()));
            let rows: [u8; 16] = [0, 255, 0, 255, 255, 255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0];
            let head: Vec<u8> = [70i32, 0, 54, 40, 2, 2, 1 | 24 << 16, 0, 16, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
            fs::write(&f, [b"BM", &head[..], &rows[..]].concat()).unwrap();
            assert!(!clip_picture(w, Path::new("C:\\not there.png")));
            assert_eq!(clipped_text(w).as_deref(), Some("héllo"), "a failure changes nothing");
            assert!(clip_picture(w, &f));
            fs::remove_file(&f).unwrap();
            assert!(OpenClipboard(w) != 0);
            let m = GetClipboardData(8);
            let b = std::slice::from_raw_parts(GlobalLock(m), 56).to_vec();
            GlobalUnlock(m);
            CloseClipboard();
            assert_eq!(b[4..12], [2, 0, 0, 0, 2, 0, 0, 0]);
            assert_eq!(b[40..], [0, 255, 0, 255, 255, 255, 255, 255, 255, 0, 0, 255, 0, 0, 255, 255]);
            clear_clipboard(w);
            assert_eq!(clipped_text(w), None);
        }
    }

    #[test]
    fn clipboard_round_trip() {
        let o = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "fileops::tests::clipboard_child"]).env("SATCHEL_CLIP_CHILD", "1").output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    }

    #[test]
    fn file_lists_are_understood_by_windows() {
        let v = vec![PathBuf::from("C:\\a b\\é.txt"), PathBuf::from("D:\\x")];
        let m = memory(&file_list(&v));
        assert_eq!(read_list(m), v);
        unsafe { GlobalFree(m) };
    }

    #[test]
    fn copy_move_rename_and_recycle_really_work() {
        let d = std::env::temp_dir().join(format!("satchel-ops-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("to")).unwrap();
        fs::create_dir_all(d.join("tree/deep")).unwrap();
        fs::write(d.join("a.txt"), "one").unwrap();
        fs::write(d.join("tree/deep/b.txt"), "two").unwrap();
        let w = Watch::new(&d).unwrap();
        assert!(!w.changed());

        assert_eq!(run(&Job::Copy(vec![d.join("a.txt"), d.join("tree")], d.join("to"), false), 0), Ok(true));
        assert_eq!(fs::read_to_string(d.join("to/tree/deep/b.txt")).unwrap(), "two");
        // A copy next to the original gets a new name and leaves it alone.
        assert_eq!(run(&Job::Copy(vec![d.join("a.txt")], d.clone(), true), 0), Ok(true));
        assert_eq!(fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with('a')).count(), 2);
        assert!(w.changed());

        assert_eq!(run(&Job::Move(vec![d.join("tree")], d.join("to/tree")), 0), Ok(true));
        assert!(!d.join("tree").exists() && d.join("to/tree/tree/deep/b.txt").exists());

        fs::write(d.join("c.txt"), "three").unwrap();
        assert!(rename(&d.join("c.txt"), &d.join("a.txt")).is_err(), "must not replace a file");
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "one");
        rename(&d.join("c.txt"), &d.join("C.TXT")).unwrap();

        assert_eq!(run(&Job::Recycle(vec![d.join("C.TXT")]), 0), Ok(true));
        assert!(!d.join("c.txt").exists());
        assert!(run(&Job::Recycle(vec![d.join("missing")]), 0).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn windows_offers_its_menu_and_drag_data() {
        unsafe { OleInitialize(null_mut()) };
        let me = vec![std::env::current_exe().unwrap()];
        const DATA: Guid = Guid(0xb8c0bd9f, 0xed24, 0x455c, [0x83, 0xe6, 0xd5, 0x39, 0x0c, 0x4f, 0xe8, 0xc4]);
        const IID: Guid = Guid(0x0000010e, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
        assert!(together(&me, &DATA, &IID).is_some());
        assert!(together(&[], &DATA, &IID).is_none());
        let (c, m, n) = query_menu(&me).unwrap();
        assert!(n > 3, "{n} entries");
        unsafe { DestroyMenu(m) };
        drop(c);
    }

    #[test]
    fn places_exist() {
        assert_eq!(known_folders().len(), 6);
        assert!(drives().iter().any(|d| d.root == Path::new("C:\\") && d.total > d.free));
        assert_eq!(local_time(133_000_000_000_000_000).year, 2022);
    }
}
