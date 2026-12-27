//! Who may come in: the key, the six digits that give it away for a short while, and where this computer is found.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::Ipv4Addr;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// So long after it was seen last the code still counts.
const OPEN: Duration = Duration::from_secs(600);

/// What a phone proves itself with, and what it gets that for.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    /// 32 bytes by chance, as 43 letters.
    pub key: String,
    pub code: String,
}

/// Neither is for anybody's eyes.
impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(if self.is_whole() { "Link(…)" } else { "Link()" })
    }
}

impl Link {
    pub fn new() -> Link {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).expect("Windows gives random numbers");
        const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        // 6 bits for each letter; two are missing at the end.
        let bit = |i: usize| bytes.get(i / 8).map_or(0, |b| b >> (7 - i % 8) & 1) as usize;
        let key = (0..43).map(|i| LETTERS[(0..6).fold(0, |n, b| n << 1 | bit(i * 6 + b))] as char).collect();
        Link { key, code: new_code() }
    }

    pub fn is_whole(&self) -> bool {
        self.key.len() == 43 && self.key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') && self.code.len() == 6 && self.code.bytes().all(|b| b.is_ascii_digit())
    }

    pub fn renew_code(&mut self) {
        let old = std::mem::take(&mut self.code);
        while self.code.is_empty() || self.code == old {
            self.code = new_code();
        }
    }

    /// What is in the QR code. A browser never sends what is after the "#".
    pub fn text(&self, at: Ipv4Addr) -> String {
        format!("http://{at}:{}/#k={}", super::PORT, self.key)
    }
}

fn new_code() -> String {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).expect("Windows gives random numbers");
    format!("{:06}", u64::from_le_bytes(bytes) % 1_000_000)
}

/// How much of it is right can't be told from how long this takes.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (Sha256::digest(a), Sha256::digest(b));
    a.iter().zip(&b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// From {"code": "482 913"}; it may be a number, too.
pub fn code_of(body: &[u8]) -> Option<String> {
    let all: serde_json::Value = serde_json::from_slice(body).ok()?;
    let code = all.get("code")?;
    match code.as_u64() {
        Some(n) => Some(format!("{n:06}")),
        None => Some(code.as_str()?.chars().filter(|c| !c.is_whitespace()).collect()),
    }
}

/// When the code counts: while it is on the screen, and for a while after that. When it was used or guessed at, only once
/// it was shown again.
#[derive(Debug, Default)]
pub struct Door(Mutex<(bool, Option<Instant>)>);

impl Door {
    fn now(&self) -> MutexGuard<'_, (bool, Option<Instant>)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// It has come on the screen, or gone from there.
    pub fn show(&self, on: bool) {
        let mut now = self.now();
        *now = match (*now, on) {
            (_, true) => (true, Some(Instant::now())),
            // It was closed meanwhile.
            ((_, None), false) => (false, None),
            (_, false) => (false, Some(Instant::now())),
        };
    }

    pub fn is_open(&self) -> bool {
        let (shown, since) = *self.now();
        since.is_some_and(|s| shown || s.elapsed() < OPEN)
    }

    pub fn close(&self) {
        self.now().1 = None;
    }
}

/// This computer's name.
pub fn name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::fs::read_to_string("/proc/sys/kernel/hostname").map(|n| n.trim().into())).unwrap_or_default()
}

/// Where it is in the home's network: the address of a card that leads out of it. Those of virtual machines don't count.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn address() -> Option<Ipv4Addr> {
    use windows::Win32::NetworkManagement::IpHelper::{GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};
    let [ethernet, wifi, loopback, tunnel] = [6, 71, 24, 131];
    let mut size = 32 * 1024u32;
    let mut room: Vec<u64> = vec![];
    // It may have grown between two questions.
    for _ in 0..4 {
        room = vec![0; size as usize / 8 + 1];
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        // SAFETY: there is as much room as it is told, aligned for what comes into it.
        match unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(room.as_mut_ptr().cast()), &mut size) } {
            0 => break,
            111 => room.clear(), // ERROR_BUFFER_OVERFLOW: now it is known how much
            _ => return None,
        }
    }
    // SAFETY: Windows filled these in; the lists end with a null, and all of it lies in `room`.
    let read = |a: &SOCKET_ADDRESS| unsafe {
        let at = a.lpSockaddr.cast::<SOCKADDR_IN>();
        (!at.is_null() && (*at).sin_family == AF_INET).then(|| Ipv4Addr::from((*at).sin_addr.S_un.S_addr.to_ne_bytes()))
    };
    let mut best: Option<(u32, Ipv4Addr)> = None;
    let mut card = if room.is_empty() { std::ptr::null() } else { room.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>() };
    // SAFETY: as above.
    while let Some(c) = unsafe { card.as_ref() } {
        card = c.Next;
        // SAFETY: as above.
        let label = unsafe { format!("{} {}", c.FriendlyName.to_string().unwrap_or_default(), c.Description.to_string().unwrap_or_default()) }.to_lowercase();
        let is_virtual = ["vethernet", "virtualbox", "vmware", "hyper-v", "wsl", "loopback", "bluetooth"].iter().any(|v| label.contains(v));
        if c.OperStatus != IfOperStatusUp || is_virtual || [loopback, tunnel].contains(&c.IfType) {
            continue;
        }
        let mut way = c.FirstGatewayAddress;
        let mut leads_out = false;
        // SAFETY: as above.
        while let Some(w) = unsafe { way.as_ref() } {
            leads_out |= read(&w.Address).is_some_and(|a| !a.is_unspecified());
            way = w.Next;
        }
        let mut one = c.FirstUnicastAddress;
        // SAFETY: as above.
        while let Some(o) = unsafe { one.as_ref() }.filter(|_| leads_out) {
            one = o.Next;
            if let Some(at) = read(&o.Address).filter(|a| !a.is_loopback() && !a.is_link_local()) {
                let rank = !at.is_private() as u32 * 2 + ![ethernet, wifi].contains(&c.IfType) as u32;
                if best.is_none_or(|(r, _)| rank < r) {
                    best = Some((rank, at));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The address of a card in the home's network. The one with which this computer goes out, unless that is a tunnel's: the
/// phone can't come in through that.
#[cfg(not(windows))]
pub fn address() -> Option<Ipv4Addr> {
    // Nothing is sent for this.
    let out = || {
        let way = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        way.connect("192.0.2.1:9").ok()?;
        match way.local_addr().ok()?.ip() {
            std::net::IpAddr::V4(at) if !at.is_loopback() && !at.is_unspecified() => Some(at),
            _ => None,
        }
    };
    choose(&cards(), out())
}

#[cfg(not(windows))]
fn choose(cards: &[(String, Ipv4Addr)], out: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
    let others = ["tun", "tap", "wg", "ppp", "tailscale", "zt", "nordlynx", "proton", "docker", "podman", "br-", "virbr", "veth", "vmnet", "vboxnet", "waydroid", "lxc"];
    let real = cards.iter().filter(|(name, at)| !others.iter().any(|o| name.starts_with(o)) && !at.is_loopback() && !at.is_link_local());
    let best = real.min_by_key(|(name, at)| (Some(*at) != out, !at.is_private(), !["en", "eth", "wl"].iter().any(|k| name.starts_with(k))));
    best.map(|b| b.1).or(out)
}

/// The network cards that are on, by name.
#[cfg(not(windows))]
#[allow(unsafe_code)]
fn cards() -> Vec<(String, Ipv4Addr)> {
    let (mut first, mut all) = (std::ptr::null_mut(), vec![]);
    // SAFETY: it makes a list and says where that begins.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return all;
    }
    let mut next = first;
    // SAFETY: the list ends with a null and is there until it is given back below; an address of this kind is a sockaddr_in.
    while let Some(card) = unsafe { next.as_ref() } {
        next = card.ifa_next;
        let is_on = card.ifa_flags & libc::IFF_UP as u32 != 0;
        // SAFETY: as above.
        if is_on && !card.ifa_addr.is_null() && unsafe { (*card.ifa_addr).sa_family } as i32 == libc::AF_INET {
            // SAFETY: as above.
            let (name, at) = unsafe { (std::ffi::CStr::from_ptr(card.ifa_name), card.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned()) };
            all.push((name.to_string_lossy().into_owned(), Ipv4Addr::from(at.sin_addr.s_addr.to_ne_bytes())));
        }
    }
    // SAFETY: it is given back once, and nothing of it is kept.
    unsafe { libc::freeifaddrs(first) };
    all
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_phone_gets_an_address_it_can_reach() {
        let of = |all: &[(&str, [u8; 4])]| all.iter().map(|(n, a)| (n.to_string(), Ipv4Addr::from(*a))).collect::<Vec<_>>();
        let all = of(&[("lo", [127, 0, 0, 1]), ("docker0", [172, 17, 0, 1]), ("tun0", [10, 8, 0, 2]), ("eth1", [169, 254, 3, 4]), ("wlan0", [192, 168, 1, 20]), ("enp3s0", [192, 168, 1, 7])]);
        let [vpn, wifi, wire] = [[10, 8, 0, 2], [192, 168, 1, 20], [192, 168, 1, 7]].map(Ipv4Addr::from);
        assert_eq!((choose(&all, Some(wire)), choose(&all, Some(wifi))), (Some(wire), Some(wifi)));
        assert_eq!((choose(&all, Some(vpn)), choose(&all[..4], Some(vpn)), choose(&all[..2], None)), (Some(wifi), Some(vpn), None));
        assert!(cards().iter().any(|c| c.1.is_loopback()));
    }
}
