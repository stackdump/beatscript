//! Which address reaches a host (docs/NET-PROTOCOL.md §2.1). A host can be reached on its home
//! LAN or, away from home, over a VPN (WireGuard). The host says which addresses it has
//! ([`local_routes`], sent in `hello` as `routes`), the peer keeps them with the pairing token,
//! and every peer resolves them by one rule:
//!
//! 1. The candidates, in order ([`candidates`]): the LAN by name (mDNS `<host>.local`), the LAN
//!    by its last-known IP addresses, then the VPN addresses.
//! 2. Probe them all at once with a short timeout each ([`probe`]): a TCP connect and a `hello`
//!    that must name the same host id. The winner is the first candidate **in that order** that
//!    answered, so home is preferred whenever it answers, and the VPN costs no extra wait when
//!    it doesn't.
//! 3. Keep the winner while it works. Probe again when the connection fails, and when the
//!    peer's network changes (the phone's ConnectivityManager callback: `Link::reprobe`).
//!
//! The host answers only peers on the LAN or the VPN ([`allowed_peer`]): private, link-local,
//! CGNAT (100.64/10, where some VPNs live) and loopback addresses, never a public one.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use djengine::json::{JsonObject, JsonValue};

/// How a route reaches the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The home network: Wi-Fi or Ethernet.
    Lan,
    /// A VPN tunnel (WireGuard and the like).
    Vpn,
    /// This machine (127.0.0.1).
    Local,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Lan => "lan",
            Kind::Vpn => "vpn",
            Kind::Local => "local",
        }
    }
    /// What a status line shows.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Lan => "Home LAN",
            Kind::Vpn => "VPN",
            Kind::Local => "this machine",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "lan" => Kind::Lan,
            "vpn" => Kind::Vpn,
            "local" => Kind::Local,
            _ => return None,
        })
    }
    /// How long a probe on this route may take. A VPN through a relay answers in ~100 ms
    /// once its handshake is done, which can take a round trip or two first.
    pub fn timeout(self) -> Duration {
        match self {
            Kind::Lan | Kind::Local => Duration::from_millis(900),
            Kind::Vpn => Duration::from_millis(3000),
        }
    }
}

/// One way to the host: `host` is an IP address or a name (`studio.local`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Route {
    pub kind: Kind,
    pub host: String,
    pub port: u16,
}

impl Route {
    pub fn new(kind: Kind, host: impl Into<String>, port: u16) -> Route {
        Route { kind, host: host.into(), port }
    }

    /// `host:port`, an IPv6 address in brackets.
    pub fn spec(&self) -> String {
        match self.host.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => format!("[{v6}]:{}", self.port),
            _ => format!("{}:{}", self.host, self.port),
        }
    }

    /// A name, not an address (mDNS or DNS).
    pub fn is_name(&self) -> bool {
        self.host.parse::<IpAddr>().is_err()
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(JsonObject::from_pairs([
            ("kind", self.kind.name().into()),
            ("host", JsonValue::str(self.host.clone())),
            ("port", JsonValue::int(self.port as i64)),
        ]))
    }

    pub fn from_json(v: &JsonValue) -> Option<Route> {
        let kind = Kind::parse(v.get("kind")?.as_str()?)?;
        let host = v.get("host")?.as_str()?.trim();
        let port = v.get("port").and_then(JsonValue::as_f64).unwrap_or(super::proto::DEFAULT_PORT as f64);
        if host.is_empty() || host.len() > 253 || !(1.0..=65535.0).contains(&port) {
            return None;
        }
        Some(Route::new(kind, host, port as u16))
    }
}

pub fn routes_to_json(r: &[Route]) -> JsonValue {
    JsonValue::Array(r.iter().map(Route::to_json).collect())
}

/// The `routes` of a `hello` (or a stored host). Unknown kinds and bad entries are skipped.
pub fn routes_from_json(v: Option<&JsonValue>) -> Vec<Route> {
    v.and_then(JsonValue::as_array)
        .map(|a| a.iter().filter_map(Route::from_json).take(16).collect())
        .unwrap_or_default()
}

/// `host[:port]` → (host, port), the default port when none. `[v6]:port` and bare IPv6 too.
pub fn split_spec(spec: &str) -> (String, u16) {
    let s = spec.trim();
    if let Ok(a) = s.parse::<SocketAddr>() {
        return (a.ip().to_string(), a.port());
    }
    if let Ok(ip) = s.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        return (ip.to_string(), super::proto::DEFAULT_PORT);
    }
    match s.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => match p.parse::<u16>() {
            Ok(p) => (h.to_string(), p),
            Err(_) => (s.to_string(), super::proto::DEFAULT_PORT),
        },
        _ => (s.to_string(), super::proto::DEFAULT_PORT),
    }
}

// ---- addresses ---------------------------------------------------------------------------

fn v4_of(ip: IpAddr) -> Option<Ipv4Addr> {
    match ip {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    }
}

/// 100.64.0.0/10, carrier-grade NAT space: where some VPNs (Tailscale) number their peers.
pub fn is_cgnat(ip: IpAddr) -> bool {
    v4_of(ip).is_some_and(|v| v.octets()[0] == 100 && (v.octets()[1] & 0xC0) == 64)
}

/// Loopback, private (RFC 1918 / IPv6 ULA), link-local or CGNAT: an address only the LAN or a
/// VPN can come from. The host refuses every other peer.
pub fn allowed_peer(ip: IpAddr) -> bool {
    if let Some(v) = v4_of(ip) {
        return v.is_loopback() || v.is_private() || v.is_link_local() || is_cgnat(IpAddr::V4(v));
    }
    match ip {
        IpAddr::V6(v6) => {
            let s = v6.segments()[0];
            v6.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
        IpAddr::V4(_) => false,
    }
}

/// What kind of route an interface is, from its name and address. None: not one to advertise
/// or to count (loopback, link-local, a public address, a VM's or a container's bridge, Apple's
/// peer-to-peer links).
pub fn iface_kind(name: &str, ip: IpAddr) -> Option<Kind> {
    if ip.is_loopback() {
        return Some(Kind::Local);
    }
    let v4 = v4_of(ip)?; // advertise IPv4 only: what every phone resolves and routes the same way
    if v4.is_link_local() || v4.is_unspecified() || !allowed_peer(IpAddr::V4(v4)) {
        return None;
    }
    let n = name.to_ascii_lowercase();
    const SKIP: [&str; 12] = ["bridge", "vnic", "vmnet", "docker", "veth", "br-", "virbr", "awdl", "llw", "anpi", "lxc", "vboxnet"];
    if SKIP.iter().any(|p| n.starts_with(p)) {
        return None;
    }
    const TUNNEL: [&str; 7] = ["utun", "wg", "tun", "tap", "ppp", "ipsec", "tailscale"];
    if TUNNEL.iter().any(|p| n.starts_with(p)) || is_cgnat(IpAddr::V4(v4)) {
        return Some(Kind::Vpn);
    }
    Some(Kind::Lan)
}

/// This machine's interfaces with an address: (name, address).
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn interfaces() -> Vec<(String, IpAddr)> {
    let mut out = Vec::new();
    // SAFETY: getifaddrs fills a list we walk read-only and free once; each entry's name is a
    // NUL-terminated string and its address, when not null, a sockaddr of the family it says.
    unsafe {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let mut p = head;
        while !p.is_null() {
            let ifa = &*p;
            p = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_string_lossy().into_owned();
            let ip = match (*ifa.ifa_addr).sa_family as i32 {
                libc::AF_INET => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::V6(std::net::Ipv6Addr::from(sa.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            out.push((name, ip));
        }
        libc::freeifaddrs(head);
    }
    out
}

#[cfg(not(unix))]
pub fn interfaces() -> Vec<(String, IpAddr)> {
    Vec::new()
}

/// This machine's name on the LAN by mDNS (`<name>.local`), when it has one: the first label of
/// its host name. macOS publishes it with Bonjour, Linux with Avahi.
#[allow(unsafe_code)]
pub fn mdns_name() -> Option<String> {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: gethostname writes at most buf.len() bytes, NUL-terminated when it fits.
        let ok = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) } == 0;
        if !ok {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let name = String::from_utf8_lossy(&buf[..end]).to_string();
        let first = name.split('.').next().unwrap_or("").trim().to_ascii_lowercase();
        let ok = !first.is_empty()
            && first != "localhost"
            && first.len() <= 63
            && first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        ok.then(|| format!("{first}.local"))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The routes a host listening on `port` advertises, from its interfaces: the LAN by `mdns`
/// name first (when given), then each LAN address, then each VPN address.
pub fn routes_from(ifaces: &[(String, IpAddr)], port: u16, mdns: Option<&str>) -> Vec<Route> {
    let mut lan: Vec<Route> = Vec::new();
    let mut vpn: Vec<Route> = Vec::new();
    for (name, ip) in ifaces {
        let kind = match iface_kind(name, *ip) {
            Some(k @ (Kind::Lan | Kind::Vpn)) => k,
            _ => continue,
        };
        let r = if kind == Kind::Lan { &mut lan } else { &mut vpn };
        let route = Route::new(kind, ip.to_string(), port);
        if !r.contains(&route) {
            r.push(route);
        }
    }
    let mut out = Vec::new();
    if let Some(m) = mdns.filter(|_| !lan.is_empty()) {
        out.push(Route::new(Kind::Lan, m, port));
    }
    out.extend(lan);
    out.extend(vpn);
    out
}

/// This machine's routes now (interfaces change: Wi-Fi joins, a tunnel comes up).
pub fn local_routes(port: u16) -> Vec<Route> {
    routes_from(&interfaces(), port, mdns_name().as_deref())
}

/// The kind of the route a connection came in on, from the local address it reached.
pub fn via_of(local: IpAddr, ifaces: &[(String, IpAddr)]) -> Kind {
    let ip = v4_of(local).map_or(local, IpAddr::V4);
    if ip.is_loopback() {
        return Kind::Local;
    }
    ifaces
        .iter()
        .find(|(_, a)| v4_of(*a).map_or(*a, IpAddr::V4) == ip)
        .and_then(|(n, a)| iface_kind(n, *a))
        .unwrap_or(if is_cgnat(ip) { Kind::Vpn } else { Kind::Lan })
}

// ---- the peer's side: candidates and the probe -------------------------------------------

/// The ordered candidates for a host: its LAN names, its LAN addresses, then its VPN
/// addresses. `first`: an address just found (SSDP) or typed, freshest of its kind, so it leads
/// its group; its kind is the advertised one when the host listed it, else Lan (a CGNAT
/// address: Vpn).
pub fn candidates(first: Option<&str>, known: &[Route]) -> Vec<Route> {
    let mut all: Vec<Route> = Vec::new();
    let mut lead: Option<Route> = None;
    if let Some(f) = first.map(str::trim).filter(|f| !f.is_empty()) {
        let (host, port) = split_spec(f);
        let kind = known
            .iter()
            .find(|r| r.host.eq_ignore_ascii_case(&host))
            .map(|r| r.kind)
            .unwrap_or_else(|| match host.parse::<IpAddr>() {
                Ok(ip) if ip.is_loopback() => Kind::Local,
                Ok(ip) if is_cgnat(ip) => Kind::Vpn,
                _ => Kind::Lan,
            });
        lead = Some(Route::new(kind, host, port));
    }
    let rank = |r: &Route| match (r.kind, r.is_name()) {
        (Kind::Local, _) => 0,
        (Kind::Lan, true) => 1,
        (Kind::Lan, false) => 2,
        (Kind::Vpn, true) => 3,
        (Kind::Vpn, false) => 4,
    };
    for group in 0..=4 {
        if let Some(l) = lead.as_ref().filter(|l| rank(l) == group) {
            all.push(l.clone());
        }
        for r in known.iter().filter(|r| rank(r) == group) {
            if !all.iter().any(|a| a.host.eq_ignore_ascii_case(&r.host) && a.port == r.port) {
                all.push(r.clone());
            }
        }
    }
    all
}

/// Resolve `r` to one socket address (IPv4 first). Blocks on a name (mDNS can take a while).
pub fn resolve(r: &Route) -> Result<SocketAddr, String> {
    let addrs: Vec<SocketAddr> = (r.host.as_str(), r.port)
        .to_socket_addrs()
        .map_err(|e| format!("{}: {e}", r.host))?
        .collect();
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| addrs.first())
        .copied()
        .ok_or_else(|| format!("{}: no address", r.host))
}

/// What one candidate's probe found: the address it reached.
pub type Check = dyn Fn(&Route, Duration) -> Result<SocketAddr, String> + Send + Sync;

/// The winner of a probe.
#[derive(Clone, Debug, PartialEq)]
pub struct Probed {
    pub route: Route,
    pub addr: SocketAddr,
    /// How long it took to pick it.
    pub took: Duration,
}

/// Probe `cands` all at once, each within its kind's timeout, and pick the first **in their
/// order** that answered: a later one that answers first waits only until every earlier one
/// has failed or run out of time. `check` connects and checks it is the right host
/// ([`check_hello`] in a real link). Err: every candidate's failure, in order.
pub fn probe(cands: &[Route], check: Arc<Check>) -> Result<Probed, Vec<String>> {
    if cands.is_empty() {
        return Err(vec!["no address for the desktop yet: find it on the Wi-Fi or type its address".into()]);
    }
    let t0 = Instant::now();
    let (tx, rx) = mpsc::channel::<(usize, Result<SocketAddr, String>)>();
    for (i, c) in cands.iter().enumerate() {
        let (tx, c, check) = (tx.clone(), c.clone(), check.clone());
        let _ = std::thread::Builder::new().name("djnet-probe".into()).spawn(move || {
            let r = check(&c, c.kind.timeout());
            let _ = tx.send((i, r));
        });
    }
    drop(tx);
    let deadline = |i: usize| t0 + cands[i].kind.timeout() + Duration::from_millis(200);
    let mut got: Vec<Option<Result<SocketAddr, String>>> = vec![None; cands.len()];
    loop {
        // settled: the first in order that is not a failure (a timed-out one counts as failed)
        let now = Instant::now();
        let mut pending_before = false;
        for i in 0..cands.len() {
            match &got[i] {
                Some(Ok(a)) => {
                    if !pending_before {
                        return Ok(Probed { route: cands[i].clone(), addr: *a, took: t0.elapsed() });
                    }
                    break;
                }
                Some(Err(_)) => {}
                None if now >= deadline(i) => {}
                None => pending_before = true,
            }
        }
        let all_done = (0..cands.len()).all(|i| got[i].is_some() || now >= deadline(i));
        if all_done {
            let errs = cands
                .iter()
                .zip(&got)
                .map(|(c, g)| match g {
                    Some(Err(e)) => format!("{} {}: {e}", c.kind.label(), c.spec()),
                    _ => format!("{} {}: no answer in {} ms", c.kind.label(), c.spec(), c.kind.timeout().as_millis()),
                })
                .collect();
            return Err(errs);
        }
        let wake = (0..cands.len())
            .filter(|&i| got[i].is_none())
            .map(deadline)
            .filter(|d| *d > now)
            .min()
            .unwrap_or(now + Duration::from_millis(10));
        match rx.recv_timeout(wake.saturating_duration_since(now)) {
            Ok((i, r)) => got[i] = Some(r),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // every thread has answered; mark the silent ones failed
                for g in got.iter_mut().filter(|g| g.is_none()) {
                    *g = Some(Err("no answer".into()));
                }
            }
        }
    }
}

/// The real check: resolve, connect within `timeout`, send a probe `hello` and read its
/// answer. It must be a djnet host, and the one with id `want` when given.
pub fn check_hello(r: &Route, timeout: Duration, want: Option<&str>) -> Result<SocketAddr, String> {
    use std::io::{BufRead, BufReader, Write};
    let t0 = Instant::now();
    let addr = resolve(r)?;
    let left = timeout.saturating_sub(t0.elapsed()).max(Duration::from_millis(50));
    let s = std::net::TcpStream::connect_timeout(&addr, left).map_err(|e| e.to_string())?;
    let left = timeout.saturating_sub(t0.elapsed()).max(Duration::from_millis(50));
    let _ = s.set_read_timeout(Some(left));
    let _ = s.set_write_timeout(Some(left));
    let _ = s.set_nodelay(true);
    let req = JsonValue::Object(JsonObject::from_pairs([
        ("id", JsonValue::int(1)),
        ("method", "hello".into()),
        (
            "params",
            JsonValue::Object(JsonObject::from_pairs([
                ("proto", super::proto::PROTO.into()),
                ("version", JsonValue::int(super::proto::VERSION as i64)),
                ("min_version", JsonValue::int(super::proto::MIN_VERSION as i64)),
                ("probe", true.into()),
            ])),
        ),
    ]));
    let mut w = s.try_clone().map_err(|e| e.to_string())?;
    w.write_all(format!("{}\n", req.js_stringified()).as_bytes()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let v = JsonValue::parse(line.trim()).map_err(|_| "not a djnet host".to_string())?;
    let res = v.get("result").ok_or_else(|| {
        v.get("error").and_then(JsonValue::as_str).unwrap_or("not a djnet host").to_string()
    })?;
    if res.get("proto").and_then(JsonValue::as_str) != Some(super::proto::PROTO) {
        return Err("not a djnet host".into());
    }
    let id = res.get("id").and_then(JsonValue::as_str).unwrap_or("");
    if let Some(w) = want.filter(|w| !w.is_empty()) {
        if id != w {
            return Err(format!("another desktop answers there ({})", res.get("name").and_then(JsonValue::as_str).unwrap_or("?")));
        }
    }
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn only_the_lan_and_vpns_are_let_in() {
        for a in ["127.0.0.1", "10.1.2.3", "172.16.0.9", "192.168.4.20", "169.254.1.1", "100.100.1.1", "::1", "fd12::1", "fe80::1", "::ffff:192.168.1.5"] {
            assert!(allowed_peer(ip(a)), "{a}");
        }
        for a in ["8.8.8.8", "203.0.113.7", "100.128.0.1", "172.32.0.1", "2001:db8::1", "::ffff:8.8.8.8"] {
            assert!(!allowed_peer(ip(a)), "{a}");
        }
    }

    #[test]
    fn interfaces_are_sorted_into_lan_vpn_and_neither() {
        assert_eq!(iface_kind("en0", ip("192.168.1.20")), Some(Kind::Lan));
        assert_eq!(iface_kind("wlan0", ip("10.0.0.7")), Some(Kind::Lan));
        assert_eq!(iface_kind("utun3", ip("10.9.0.3")), Some(Kind::Vpn));
        assert_eq!(iface_kind("wg0", ip("10.9.0.3")), Some(Kind::Vpn));
        assert_eq!(iface_kind("en5", ip("100.101.2.3")), Some(Kind::Vpn), "CGNAT space is a VPN's");
        assert_eq!(iface_kind("bridge100", ip("10.211.55.2")), None, "a VM's bridge");
        assert_eq!(iface_kind("en0", ip("203.0.113.5")), None, "a public address is never advertised");
        assert_eq!(iface_kind("en0", ip("169.254.3.3")), None);
        assert_eq!(iface_kind("en0", ip("fe80::1")), None);
        assert_eq!(iface_kind("lo0", ip("127.0.0.1")), Some(Kind::Local));
    }

    #[test]
    fn a_host_advertises_its_name_then_lan_then_vpn() {
        let ifs: Vec<(String, IpAddr)> = [("lo0", "127.0.0.1"), ("utun0", "10.9.0.3"), ("en0", "192.168.1.20"), ("en0", "fe80::4"), ("bridge100", "10.211.55.2"), ("en0", "192.168.1.20")]
            .iter()
            .map(|(n, a)| (n.to_string(), ip(a)))
            .collect();
        let r = routes_from(&ifs, 8795, Some("studio.local"));
        assert_eq!(
            r,
            vec![
                Route::new(Kind::Lan, "studio.local", 8795),
                Route::new(Kind::Lan, "192.168.1.20", 8795),
                Route::new(Kind::Vpn, "10.9.0.3", 8795),
            ]
        );
        // away from home, with only the tunnel up: no LAN name either
        let away = routes_from(&ifs[..2], 8795, Some("studio.local"));
        assert_eq!(away, vec![Route::new(Kind::Vpn, "10.9.0.3", 8795)]);
        assert_eq!(via_of(ip("10.9.0.3"), &ifs), Kind::Vpn);
        assert_eq!(via_of(ip("192.168.1.20"), &ifs), Kind::Lan);
        assert_eq!(via_of(ip("::ffff:192.168.1.20"), &ifs), Kind::Lan);
        assert_eq!(via_of(ip("127.0.0.1"), &ifs), Kind::Local);
        let j = routes_to_json(&r);
        assert_eq!(routes_from_json(Some(&j)), r);
    }

    #[test]
    fn candidates_go_lan_name_lan_address_vpn() {
        let known = vec![
            Route::new(Kind::Vpn, "10.9.0.3", 8795),
            Route::new(Kind::Lan, "192.168.1.20", 8795),
            Route::new(Kind::Lan, "studio.local", 8795),
        ];
        let c = candidates(None, &known);
        assert_eq!(c.iter().map(Route::spec).collect::<Vec<_>>(), ["studio.local:8795", "192.168.1.20:8795", "10.9.0.3:8795"]);
        // a fresh address found on the Wi-Fi leads the LAN addresses, after the name
        let c = candidates(Some("192.168.1.31:8795"), &known);
        assert_eq!(c.iter().map(Route::spec).collect::<Vec<_>>(), ["studio.local:8795", "192.168.1.31:8795", "192.168.1.20:8795", "10.9.0.3:8795"]);
        // one already known keeps its advertised kind and is not listed twice
        let c = candidates(Some("10.9.0.3"), &known);
        assert_eq!(c.len(), 3);
        assert_eq!(c[2], Route::new(Kind::Vpn, "10.9.0.3", 8795));
        // nothing known: what was typed, as it was typed
        assert_eq!(candidates(Some("studio.local"), &[]), vec![Route::new(Kind::Lan, "studio.local", 8795)]);
        assert_eq!(candidates(Some("100.90.1.2:9000"), &[]), vec![Route::new(Kind::Vpn, "100.90.1.2", 9000)]);
        assert_eq!(split_spec("[fd00::5]:8795"), ("fd00::5".into(), 8795));
        assert_eq!(split_spec("fd00::5"), ("fd00::5".into(), 8795));
        assert_eq!(Route::new(Kind::Lan, "fd00::5", 1).spec(), "[fd00::5]:1");
    }

    /// A fake network: each host answers after a delay, or fails.
    fn fake(table: Vec<(&'static str, u64, bool)>) -> Arc<Check> {
        Arc::new(move |r: &Route, timeout: Duration| {
            let (_, ms, ok) = table.iter().find(|(h, _, _)| *h == r.host).copied().unwrap_or(("", 0, false));
            let wait = Duration::from_millis(ms);
            std::thread::sleep(wait.min(timeout));
            if ok && wait <= timeout {
                Ok(SocketAddr::new("192.0.2.1".parse().unwrap(), r.port))
            } else {
                Err(if wait > timeout { "timed out".into() } else { "refused".into() })
            }
        })
    }

    fn routes() -> Vec<Route> {
        vec![
            Route::new(Kind::Lan, "studio.local", 8795),
            Route::new(Kind::Lan, "192.168.1.20", 8795),
            Route::new(Kind::Vpn, "10.9.0.3", 8795),
        ]
    }

    #[test]
    fn at_home_the_lan_wins_even_when_the_vpn_answers_first() {
        let p = probe(&routes(), fake(vec![("studio.local", 120, true), ("192.168.1.20", 30, true), ("10.9.0.3", 5, true)])).unwrap();
        assert_eq!(p.route.host, "studio.local");
        assert!(p.took >= Duration::from_millis(110), "it waited for the LAN name: {:?}", p.took);
    }

    #[test]
    fn a_name_that_does_not_resolve_falls_to_the_last_known_lan_address() {
        let p = probe(&routes(), fake(vec![("studio.local", 10, false), ("192.168.1.20", 40, true), ("10.9.0.3", 5, true)])).unwrap();
        assert_eq!(p.route.host, "192.168.1.20");
    }

    #[test]
    fn away_from_home_the_vpn_wins_as_soon_as_the_lan_has_failed() {
        // the LAN name and address fail fast (no route), the VPN answers through its relay
        let p = probe(&routes(), fake(vec![("studio.local", 20, false), ("192.168.1.20", 30, false), ("10.9.0.3", 150, true)])).unwrap();
        assert_eq!(p.route.kind, Kind::Vpn);
        assert!(p.took < Duration::from_millis(600), "{:?}", p.took);
        // a LAN address that just hangs costs at most the LAN timeout
        let p = probe(&routes(), fake(vec![("studio.local", 20, false), ("192.168.1.20", 10_000, true), ("10.9.0.3", 50, true)])).unwrap();
        assert_eq!(p.route.kind, Kind::Vpn);
        assert!(p.took < Kind::Lan.timeout() + Duration::from_millis(500), "{:?}", p.took);
    }

    #[test]
    fn nothing_answers_and_every_route_says_why() {
        let e = probe(&routes(), fake(vec![("studio.local", 5, false), ("192.168.1.20", 5, false), ("10.9.0.3", 5, false)])).unwrap_err();
        assert_eq!(e.len(), 3);
        assert!(e[0].starts_with("Home LAN studio.local:8795"), "{e:?}");
        assert!(e[2].starts_with("VPN 10.9.0.3:8795"), "{e:?}");
        assert!(probe(&[], fake(vec![])).is_err());
    }

    #[test]
    fn the_real_check_talks_to_a_djnet_host_and_checks_its_id() {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().take(2).flatten() {
                let mut line = String::new();
                let mut r = BufReader::new(s.try_clone().unwrap());
                r.read_line(&mut line).unwrap();
                assert!(line.contains("\"probe\":true"), "{line}");
                let mut w = s;
                w.write_all(b"{\"id\":1,\"result\":{\"proto\":\"djnet\",\"id\":\"host-a\",\"name\":\"studio\"}}\n").unwrap();
            }
        });
        let r = Route::new(Kind::Local, "127.0.0.1", port);
        assert_eq!(check_hello(&r, Duration::from_secs(2), Some("host-a")).unwrap().port(), port);
        let e = check_hello(&r, Duration::from_secs(2), Some("host-b")).unwrap_err();
        assert!(e.contains("another desktop"), "{e}");
        // nothing listening
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        assert!(check_hello(&Route::new(Kind::Lan, "127.0.0.1", dead_port), Duration::from_millis(500), None).is_err());
    }
}
