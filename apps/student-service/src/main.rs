use std::net::SocketAddr;
use std::time::Duration;

use classgrid_license::{decode_key_bytes, now_unix_secs, verify_seat_lease_student_side};
use classgrid_net::multicast_fec::FecFrameReassembler;
use classgrid_proto::control::{ControlMessage, StudentCapabilities};
use classgrid_proto::media::BroadcastShardPacket;
use classgrid_proto::{read_frame, write_frame};
use classgrid_sys::self_protect::harden_current_process_dacl;
use ed25519_dalek::VerifyingKey;
use tokio::net::{TcpStream, UdpSocket};
use tracing::{info, warn};

/// Entry point for `ClassGrid.Service.exe` (Windows Session 0 `NT AUTHORITY\SYSTEM`).
///
/// Responsibilities:
/// - Applies DACL process hardening (`SYSTEM`-only terminate permissions).
/// - Maintains LAN control connection + Dual-Side Ed25519 license verification.
/// - Runs zero-transcoding UDP FEC Receiver & Relay Tree forwarder.
/// - Supervises `ClassGrid.SessionHost.exe` in the interactive User Session.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    if let Err(e) = harden_current_process_dacl() {
        warn!("DACL hardening skipped (requires elevated/SYSTEM context): {e}");
    }

    let args: Vec<String> = std::env::args().collect();
    let teacher_addr: SocketAddr = flag_value(&args, "--teacher")
        .unwrap_or("127.0.0.1:49200")
        .parse()?;
    let machine_id = flag_value(&args, "--machine-id")
        .map(String::from)
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "STUDENT-01".to_string());
    let pubkey_path = flag_value(&args, "--pubkey");

    let vendor_vk = pubkey_path.map(|p| {
        let raw = std::fs::read_to_string(p).expect("failed to read vendor pubkey");
        let bytes = decode_key_bytes(&raw).expect("invalid vendor pubkey");
        VerifyingKey::from_bytes(&bytes).expect("invalid Ed25519 key")
    });

    let media_sock = UdpSocket::bind("0.0.0.0:0").await?;
    let media_port = media_sock.local_addr()?.port();
    info!(
        "ClassGrid Student Service started (machine_id={}, media_udp_port={})",
        machine_id, media_port
    );

    #[cfg(windows)]
    if let Some(host_exe) = flag_value(&args, "--session-host") {
        match classgrid_sys::win_native::win_native::spawn_session_host_in_active_session(host_exe) {
            Ok(pid) => info!("Spawned ClassGrid.SessionHost.exe in active console session (PID={pid})"),
            Err(e) => warn!("SessionHost spawn deferred: {e}"),
        }
    }

    let mut stream = TcpStream::connect(teacher_addr).await?;
    let reg = ControlMessage::Register {
        machine_id: machine_id.clone(),
        capabilities: StudentCapabilities {
            computer_name: machine_id.clone(),
            os_version: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            mac_address: [0x02, 0x00, 0x43, 0x47, 0x00, 0x01],
            nic_speed_mbps: 1000,
            cpu_cores: std::thread::available_parallelism()
                .map(|n| n.get() as u16)
                .unwrap_or(4),
            ram_total_mb: 8192,
            has_hw_h264_decode: true,
            udp_media_port: media_port,
        },
    };
    write_frame(&mut stream, &reg).await?;

    let ack: ControlMessage = read_frame(&mut stream).await?;
    match ack {
        ControlMessage::RegisterAck {
            accepted: true,
            seat_lease: Some(lease),
            ..
        } => {
            if let Some(vk) = &vendor_vk {
                let payload = verify_seat_lease_student_side(
                    &lease.vendor_license_token,
                    vk,
                    lease.seat_index,
                    now_unix_secs(),
                )?;
                info!(
                    "Dual-Side Ed25519 License Verified: org='{}', seat={}/{}",
                    payload.org, lease.seat_index, payload.max_seats
                );
            } else {
                info!("Registered with Teacher (seat={})", lease.seat_index);
            }
        }
        ControlMessage::RegisterAck { reason, .. } => {
            return Err(format!("Teacher rejected registration: {:?}", reason).into());
        }
        other => {
            return Err(format!("Unexpected handshake message: {:?}", other).into());
        }
    }

    // Main event loop: handle control commands + relay UDP FEC broadcast shards
    let mut relay_children: Vec<SocketAddr> = Vec::new();
    let mut reassembler = FecFrameReassembler::new(16);
    let mut udp_buf = vec![0u8; 2048];
    let mut hb_tick = tokio::time::interval(Duration::from_secs(5));

    loop {
        tokio::select! {
            _ = hb_tick.tick() => {
                let hb = ControlMessage::Heartbeat {
                    machine_id: machine_id.clone(),
                    timestamp_ms: now_unix_secs() * 1000,
                    cpu_usage_pct: 1,
                    ram_usage_mb: 14,
                };
                if write_frame(&mut stream, &hb).await.is_err() {
                    warn!("Lost control connection to Teacher");
                    break;
                }
            }
            ctrl = read_frame::<_, ControlMessage>(&mut stream) => {
                match ctrl {
                    Ok(ControlMessage::AssignRelayTree(assign)) => {
                        info!(
                            "Relay Tree assigned: tier={}, children={}",
                            assign.tier,
                            assign.children_addrs.len()
                        );
                        relay_children = assign.children_addrs;
                    }
                    Ok(ControlMessage::SetLockScreen { locked, message, failsafe_timeout_secs }) => {
                        info!("LockScreen={locked} (failsafe={failsafe_timeout_secs}s): {message}");
                    }
                    Ok(_) => {}
                    Err(e) => {
                        warn!("Control channel closed: {e}");
                        break;
                    }
                }
            }
            udp = media_sock.recv_from(&mut udp_buf) => {
                if let Ok((n, _src)) = udp {
                    // Zero-transcoding relay forwarding to downstream tree children first (< 0.2ms)
                    for child in &relay_children {
                        let _ = media_sock.send_to(&udp_buf[..n], child).await;
                    }
                    if let Ok(pkt) = BroadcastShardPacket::from_bytes(&udp_buf[..n]) {
                        if let Ok(Some(frame)) = reassembler.push_shard(pkt) {
                            tracing::debug!(
                                "Decoded broadcast frame_id={} ({:?}, {} bytes, fec={})",
                                frame.frame_id,
                                frame.frame_kind,
                                frame.payload.len(),
                                frame.used_fec_recovery
                            );
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}
