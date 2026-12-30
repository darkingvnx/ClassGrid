use std::net::{Ipv4Addr, SocketAddrV4};
use tokio::net::UdpSocket;

/// Builds a standard 102-byte Wake-on-LAN Magic Packet:
/// `6 bytes of 0xFF` followed by `16 repetitions of the target 6-byte MAC address`.
pub fn build_wol_magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut packet = [0u8; 102];
    packet[0..6].fill(0xFF);
    for i in 0..16 {
        let start = 6 + i * 6;
        packet[start..start + 6].copy_from_slice(&mac);
    }
    packet
}

/// Sends a Wake-on-LAN Magic Packet 3 times (100ms apart) over UDP port 9
/// to the classroom subnet broadcast address.
pub async fn send_wake_on_lan(mac: [u8; 6], broadcast_ip: Ipv4Addr) -> std::io::Result<()> {
    let packet = build_wol_magic_packet(mac);
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)).await?;
    sock.set_broadcast(true)?;
    let target = SocketAddrV4::new(broadcast_ip, 9);
    for _ in 0..3 {
        sock.send_to(&packet, target).await?;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Ok(())
}

/// Executes OS shutdown or restart on Windows via `InitiateSystemShutdownExW`.
#[cfg(windows)]
pub fn execute_system_power(reboot: bool, delay_secs: u32, force: bool) -> std::io::Result<()> {
    use windows::core::PWSTR;
    use windows::Win32::System::Shutdown::{
        InitiateSystemShutdownExW, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_APPLICATION,
    };

    let mut msg: Vec<u16> = "ClassGrid classroom administrator initiated system power action."
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        InitiateSystemShutdownExW(
            PWSTR::null(),
            PWSTR(msg.as_mut_ptr()),
            delay_secs,
            force,
            reboot,
            SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_FLAG_PLANNED,
        )
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string()))?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn execute_system_power(_reboot: bool, _delay_secs: u32, _force: bool) -> std::io::Result<()> {
    Ok(())
}
