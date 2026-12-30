use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use classgrid_proto::control::DiscoveryBeacon;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;

/// Default Administratively Scoped LAN Multicast group for ClassGrid Discovery (`TTL = 1`).
pub const DISCOVERY_MULTICAST_IP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 9);
pub const DISCOVERY_PORT: u16 = 49150;
/// Default Administratively Scoped LAN Multicast group for Screen Broadcast (`TTL = 1`).
pub const BROADCAST_MULTICAST_IP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 10);
pub const BROADCAST_MULTICAST_PORT: u16 = 49152;

/// Creates a UDP socket configured for LAN Multicast with `TTL = 1`
/// so packets never leak beyond the classroom subnet.
pub fn bind_lan_multicast_socket(port: u16, join_group: Option<Ipv4Addr>) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_broadcast(true)?;

    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    socket.bind(&bind_addr.into())?;

    if let Some(group) = join_group {
        let _ = socket.join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED);
    }

    let std_sock: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_sock)
}

/// Sends a single Discovery Beacon to both the LAN Multicast group and Subnet Broadcast.
pub async fn send_discovery_beacon(
    sock: &UdpSocket,
    beacon: &DiscoveryBeacon,
) -> std::io::Result<()> {
    let bytes = bincode::serialize(beacon)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mcast_target = SocketAddr::V4(SocketAddrV4::new(DISCOVERY_MULTICAST_IP, DISCOVERY_PORT));
    let _ = sock.send_to(&bytes, mcast_target).await;
    let bcast_target = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));
    let _ = sock.send_to(&bytes, bcast_target).await;
    Ok(())
}

/// Waits for a Teacher discovery beacon up to `timeout`, returning `(beacon, sender_addr)`.
pub async fn listen_for_beacon(
    sock: &UdpSocket,
    timeout: Duration,
) -> std::io::Result<Option<(DiscoveryBeacon, SocketAddr)>> {
    let mut buf = [0u8; 2048];
    match tokio::time::timeout(timeout, sock.recv_from(&mut buf)).await {
        Ok(Ok((n, src))) => {
            if let Ok(beacon) = bincode::deserialize::<DiscoveryBeacon>(&buf[..n]) {
                Ok(Some((beacon, src)))
            } else {
                Ok(None)
            }
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Ok(None),
    }
}
