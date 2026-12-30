//! What the computer is connected to, and the Wi-Fi networks around it.

use crate::win::{Guid, H, Ptr, text, wide};
use std::ptr::{null, null_mut};

#[repr(C)]
struct Address {
    head: u64,
    next: *const Address,
    addr: *const u8,
    len: i32,
}
/// The start of IP_ADAPTER_ADDRESSES, up to the last part used here.
#[repr(C)]
struct Adapter {
    head: u64,
    next: *const Adapter,
    id: *const u8,
    unicast: *const Address,
    other: [Ptr; 4],
    description: *const u16,
    name: *const u16,
    mac: [u8; 8],
    mac_len: u32,
    flags: u32,
    mtu: u32,
    kind: u32,
    status: u32,
    index6: u32,
    zones: [u32; 16],
    prefix: Ptr,
    send: u64,
    receive: u64,
    wins: Ptr,
    gateway: *const Address,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Ssid {
    len: u32,
    name: [u8; 32],
}
#[repr(C)]
struct Found {
    profile: [u16; 256],
    ssid: Ssid,
    kind: u32,
    stations: u32,
    connectable: i32,
    reason: u32,
    types: u32,
    type_list: [u32; 8],
    more: i32,
    signal: u32,
    secured: i32,
    auth: u32,
    cipher: u32,
    flags: u32,
    reserved: u32,
}
#[repr(C)]
struct Card {
    id: Guid,
    name: [u16; 256],
    state: u32,
}
#[repr(C)]
struct List<T> {
    count: u32,
    index: u32,
    first: [T; 0],
}
#[repr(C)]
struct Connect {
    mode: u32,
    profile: *const u16,
    ssid: *const Ssid,
    stations: Ptr,
    kind: u32,
    flags: u32,
}

#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetAdaptersAddresses(family: u32, flags: u32, reserved: Ptr, out: *mut Adapter, size: *mut u32) -> u32;
}
#[link(name = "wlanapi")]
unsafe extern "system" {
    fn WlanOpenHandle(version: u32, r: Ptr, got: *mut u32, h: *mut H) -> u32;
    fn WlanCloseHandle(h: H, r: Ptr) -> u32;
    fn WlanEnumInterfaces(h: H, r: Ptr, out: *mut *mut List<Card>) -> u32;
    fn WlanGetAvailableNetworkList(h: H, card: *const Guid, flags: u32, r: Ptr, out: *mut *mut List<Found>) -> u32;
    fn WlanScan(h: H, card: *const Guid, ssid: Ptr, extra: Ptr, r: Ptr) -> u32;
    fn WlanConnect(h: H, card: *const Guid, how: *const Connect, r: Ptr) -> u32;
    fn WlanDisconnect(h: H, card: *const Guid, r: Ptr) -> u32;
    fn WlanFreeMemory(p: Ptr);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub name: String,
    pub wifi: bool,
    pub address: String,
    pub router: String,
    /// Bits per second.
    pub speed: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wifi {
    pub name: String,
    /// Windows' saved settings for it, or empty.
    pub profile: String,
    pub signal: u32,
    pub secured: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub links: Vec<Link>,
    pub wifi: Vec<Wifi>,
    pub has_wifi: bool,
    /// Windows shows Wi-Fi names only to programs that may know the location.
    pub refused: bool,
}

/// The first IPv4 address of a chain.
unsafe fn ipv4(mut a: *const Address) -> String {
    // SAFETY: the caller's list is still allocated; each entry says how long
    // its address is. Family 2 is IPv4, with the four numbers at offset 4.
    unsafe {
        while let Some(x) = a.as_ref() {
            if x.len >= 8 && !x.addr.is_null() && x.addr.cast::<u16>().read_unaligned() == 2 {
                let b = std::slice::from_raw_parts(x.addr.add(4), 4);
                return format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
            }
            a = x.next;
        }
    }
    String::new()
}

pub fn links() -> Vec<Link> {
    let mut size = 32 * 1024u32;
    for _ in 0..3 {
        let mut b = vec![0u64; size as usize / 8 + 1];
        // SAFETY: the buffer is as large as we say, aligned for the structs in
        // it, and lives until the names are copied. 0x8E = with gateways,
        // without the address kinds that aren't used.
        unsafe {
            let first = b.as_mut_ptr().cast::<Adapter>();
            match GetAdaptersAddresses(0, 0x8E, null_mut(), first, &mut size) {
                0 => {}
                111 => continue,
                _ => return vec![],
            }
            let (mut v, mut p) = (vec![], first as *const Adapter);
            while let Some(a) = p.as_ref() {
                let router = ipv4(a.gateway);
                // Up, and it leads somewhere: skips virtual switches.
                if a.status == 1 && !router.is_empty() {
                    let n = (0..256).take_while(|i| *a.name.add(*i) != 0).count();
                    v.push(Link { name: String::from_utf16_lossy(std::slice::from_raw_parts(a.name, n)), wifi: a.kind == 71, address: ipv4(a.unicast), router, speed: a.receive });
                }
                p = a.next;
            }
            return v;
        }
    }
    vec![]
}

/// An open connection to the Wi-Fi service and its first card.
struct Service(H, Guid);

impl Service {
    fn open() -> Option<Self> {
        let (mut got, mut h, mut list) = (0, 0, null_mut::<List<Card>>());
        // SAFETY: the list is freed after its first entry is copied.
        unsafe {
            if WlanOpenHandle(2, null_mut(), &mut got, &mut h) != 0 {
                return None;
            }
            let mut s = Self(h, Guid(0, 0, 0, [0; 8]));
            if WlanEnumInterfaces(h, null_mut(), &mut list) != 0 || list.is_null() {
                return None;
            }
            let any = (*list).count > 0;
            if any {
                s.1 = (*(&raw const (*list).first).cast::<Card>()).id;
            }
            WlanFreeMemory(list.cast());
            any.then_some(s)
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: opened once, closed once.
        unsafe { WlanCloseHandle(self.0, null_mut()) };
    }
}

pub fn read() -> Net {
    let mut n = Net { links: links(), ..Default::default() };
    let Some(s) = Service::open() else { return n };
    n.has_wifi = true;
    let mut list = null_mut::<List<Found>>();
    // SAFETY: the list has `count` entries and is freed at the end.
    unsafe {
        let e = WlanGetAvailableNetworkList(s.0, &s.1, 0, null_mut(), &mut list);
        n.refused = e == 5;
        if e != 0 || list.is_null() {
            return n;
        }
        for f in std::slice::from_raw_parts((&raw const (*list).first).cast::<Found>(), (*list).count as usize) {
            let name = String::from_utf8_lossy(&f.ssid.name[..f.ssid.len.min(32) as usize]).into_owned();
            let one = Wifi { profile: text(&f.profile), signal: f.signal, secured: f.secured != 0, connected: f.flags & 1 != 0, name };
            // A network with and without saved settings is listed twice.
            match n.wifi.iter_mut().find(|w| w.name == one.name) {
                _ if one.name.is_empty() => {}
                Some(w) if w.profile.is_empty() => *w = one,
                Some(_) => {}
                None => n.wifi.push(one),
            }
        }
        WlanFreeMemory(list.cast());
    }
    n.wifi.sort_by_key(|w| (!w.connected, w.profile.is_empty(), std::cmp::Reverse(w.signal)));
    n
}

/// Asks the card to look around; results come a few seconds later.
pub fn scan() {
    if let Some(s) = Service::open() {
        // SAFETY: the card's id is live for the call.
        unsafe { WlanScan(s.0, &s.1, null_mut(), null_mut(), null_mut()) };
    }
}

/// Joins a network Windows already knows.
pub fn join(profile: &str) -> bool {
    let (Some(s), p) = (Service::open(), wide(profile)) else { return false };
    let how = Connect { mode: 0, profile: p.as_ptr(), ssid: null(), stations: null_mut(), kind: 1, flags: 0 };
    // SAFETY: everything `how` points at outlives the call.
    unsafe { WlanConnect(s.0, &s.1, &how, null_mut()) == 0 }
}

pub fn leave() -> bool {
    // SAFETY: the card's id is live for the call.
    Service::open().is_some_and(|s| unsafe { WlanDisconnect(s.0, &s.1, null_mut()) == 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structs_match_windows_and_the_network_is_read() {
        assert_eq!((size_of::<Found>(), size_of::<Card>(), std::mem::offset_of!(Adapter, gateway)), (628, 532, 208));
        let n = read();
        println!("{} links, wifi {}, {} networks, refused {}", n.links.len(), n.has_wifi, n.wifi.len(), n.refused);
        for l in &n.links {
            assert!(!l.name.is_empty() && l.router.split('.').count() == 4);
        }
    }
}
