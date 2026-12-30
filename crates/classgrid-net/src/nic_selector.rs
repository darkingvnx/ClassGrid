//! Multi-NIC Physical Adapter Selector & Explicit `IP_MULTICAST_IF` Binding (C2).
//!
//! Solves the #1 classroom deployment trap: Teacher laptops or Lab PCs with VMware,
//! VirtualBox, Docker, Hyper-V, Radmin VPN, or Wi-Fi + Ethernet where binding `0.0.0.0`
//! causes Windows to route Multicast/Discovery out the wrong virtual interface!

use std::net::{Ipv4Addr, SocketAddrV4};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;

const VIRTUAL_KEYWORDS: &[&str] = &[
    "vmware",
    "vmnet",
    "virtualbox",
    "vbox",
    "vethernet",
    "hyper-v",
    "docker",
    "wsl",
    "radmin",
    "zerotier",
    "tailscale",
    "wireguard",
    "hamachi",
    "tap-windows",
    "loopback",
    "npcap",
    "bluetooth",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkAdapterInfo {
    pub name: String,
    pub description: String,
    pub ipv4: Ipv4Addr,
    pub subnet_mask: Ipv4Addr,
    pub is_up: bool,
    pub is_ethernet: bool,
}

/// Returns `true` if an adapter name or description belongs to a virtual/VPN/loopback NIC.
pub fn is_virtual_adapter(name: &str, description: &str) -> bool {
    let combined = format!("{} {}", name, description).to_ascii_lowercase();
    VIRTUAL_KEYWORDS.iter().any(|kw| combined.contains(kw))
}

/// Returns `true` for RFC 1918 private classroom LAN addresses (`10/8`, `172.16/12`, `192.168/16`).
pub fn is_rfc1918_lan(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)
}

/// Computes the exact subnet directed broadcast address (e.g., `192.168.1.10 / 255.255.255.0` -> `192.168.1.255`)
/// used for Wake-on-LAN Magic Packets and Subnet Discovery Beacons.
pub fn directed_broadcast_ipv4(ip: Ipv4Addr, mask: Ipv4Addr) -> Ipv4Addr {
    let ip_u = u32::from(ip);
    let mask_u = u32::from(mask);
    Ipv4Addr::from(ip_u | !mask_u)
}

/// Selects the optimal physical LAN adapter on a Multi-NIC host:
/// 1. Excludes down interfaces, loopback, link-local (`169.254.x.x`), and virtual/VPN adapters.
/// 2. Strongly prefers physical wired Ethernet over Wi-Fi, and RFC 1918 private subnets.
pub fn select_best_lan_adapter(adapters: &[NetworkAdapterInfo]) -> Option<NetworkAdapterInfo> {
    adapters
        .iter()
        .filter(|a| {
            a.is_up
                && !a.ipv4.is_loopback()
                && !a.ipv4.is_link_local()
                && !a.ipv4.is_unspecified()
                && !is_virtual_adapter(&a.name, &a.description)
        })
        .max_by_key(|a| {
            let mut score = 0i32;
            if a.is_ethernet {
                score += 10_000;
            } else {
                score += 2_000; // physical Wi-Fi fallback
            }
            if is_rfc1918_lan(a.ipv4) {
                score += 1_000;
            }
            score
        })
        .cloned()
}

/// Binds a LAN Multicast UDP socket explicitly pinned to `interface_ip` (`IP_MULTICAST_IF`)
/// with `IP_MULTICAST_TTL = 1` so Windows never routes packets through VMware/Docker virtual NICs.
pub fn bind_multicast_on_interface(
    port: u16,
    interface_ip: Ipv4Addr,
    join_group: Option<Ipv4Addr>,
) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_multicast_if_v4(&interface_ip)?;
    socket.set_broadcast(true)?;

    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    socket.bind(&bind_addr.into())?;

    if let Some(group) = join_group {
        let _ = socket.join_multicast_v4(&group, &interface_ip);
    }

    let std_sock: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_sock)
}
