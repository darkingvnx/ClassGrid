use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use classgrid_license::{
    collect_local_hwid, decode_key_bytes, now_unix_secs, verify_teacher_license, SeatManager,
};
use classgrid_net::multicast_fec::{encode_frame_fec, FecProfile, TokenBucketPacer};
use classgrid_net::relay_tree::{build_relay_tree, RelayPeer};
use classgrid_proto::control::{
    ControlMessage, SeatLeasePacket, StudentCapabilities,
};
use classgrid_proto::media::FrameKind;
use classgrid_proto::{read_frame, write_frame};
use ed25519_dalek::VerifyingKey;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, Mutex};
use tracing::{info, warn};

struct ConnectedStudent {
    machine_id: String,
    media_addr: SocketAddr,
    capabilities: StudentCapabilities,
    tx: mpsc::Sender<ControlMessage>,
}

struct TeacherState {
    seat_mgr: SeatManager,
    students: HashMap<String, ConnectedStudent>,
    relay_direct_children: Vec<SocketAddr>,
    relay_tree_depth: u8,
    thumbnails_received: AtomicU64,
    teacher_media_addr: SocketAddr,
}

impl TeacherState {
    /// Recomputes the balanced K=5 Hierarchical Relay Tree across all connected students
    /// and pushes `AssignRelayTree` to every node over the Control Channel.
    fn rebuild_and_push_relay_tree(&mut self, stream_id: u32) {
        let peers: Vec<RelayPeer> = self
            .students
            .values()
            .map(|s| RelayPeer {
                machine_id: s.machine_id.clone(),
                media_addr: s.media_addr,
                capabilities: s.capabilities.clone(),
                avg_rtt_ms: 0.5,
                cpu_idle_pct: 90,
            })
            .collect();

        let plan = build_relay_tree(stream_id, self.teacher_media_addr, &peers, 5);
        self.relay_direct_children = plan.teacher_direct_children;
        self.relay_tree_depth = plan.max_depth;

        for (machine_id, assign) in plan.assignments {
            if let Some(student) = self.students.get(&machine_id) {
                let _ = student.tx.try_send(ControlMessage::AssignRelayTree(assign));
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let bind_addr: SocketAddr = flag_value(&args, "--bind")
        .unwrap_or("127.0.0.1:49200")
        .parse()?;
    let license_path = flag_value(&args, "--license").expect("missing --license <path.cglic>");
    let pubkey_path = flag_value(&args, "--pubkey").expect("missing --pubkey <vendor.pub>");
    let auto_broadcast = args.iter().any(|a| a == "--auto-broadcast");
    let broadcast_fps: u64 = flag_value(&args, "--fps")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    // 1. Offline Ed25519 License Verification + Fuzzy 2-of-3 HWID check
    let pub_raw = std::fs::read_to_string(pubkey_path)?;
    let pub_bytes = decode_key_bytes(&pub_raw)?;
    let verifying_key = VerifyingKey::from_bytes(&pub_bytes)?;
    let license_token = std::fs::read_to_string(license_path)?.trim().to_string();
    let local_hwid = collect_local_hwid();
    let payload = verify_teacher_license(&license_token, &verifying_key, &local_hwid, now_unix_secs())?;

    info!(
        "Teacher License Verified: org='{}', edition={}, max_seats={}, perpetual={}",
        payload.org,
        payload.edition,
        payload.max_seats,
        payload.is_perpetual()
    );

    let media_sock = Arc::new(UdpSocket::bind("127.0.0.1:0").await?);
    let teacher_media_addr = media_sock.local_addr()?;

    let state = Arc::new(Mutex::new(TeacherState {
        seat_mgr: SeatManager::new(payload.max_seats, 120, license_token),
        students: HashMap::new(),
        relay_direct_children: Vec::new(),
        relay_tree_depth: 0,
        thumbnails_received: AtomicU64::new(0),
        teacher_media_addr,
    }));

    // 2. Spawn Broadcast 1-to-80 Engine (FEC + Token-Bucket Pacer + Hierarchical Relay Tree K=5)
    if auto_broadcast {
        let state_bcast = state.clone();
        let sock_bcast = media_sock.clone();
        tokio::spawn(async move {
            run_broadcast_loop(state_bcast, sock_bcast, broadcast_fps).await;
        });
    }

    // 3. Periodic telemetry logger
    {
        let state_log = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tick.tick().await;
                let st = state_log.lock().await;
                let thumbs = st.thumbnails_received.load(Ordering::Relaxed);
                info!(
                    "[Teacher Telemetry] Seats={}/{}, RelayTier1={}, TreeDepth={}, ThumbnailsRecv={}",
                    st.students.len(),
                    st.seat_mgr.max_seats(),
                    st.relay_direct_children.len(),
                    st.relay_tree_depth,
                    thumbs
                );
            }
        });
    }

    // 4. Accept Student TCP Control Connections
    let listener = TcpListener::bind(bind_addr).await?;
    info!(
        "ClassGrid Teacher Core listening on {} (media UDP={})",
        bind_addr, teacher_media_addr
    );

    loop {
        let (stream, peer_addr) = listener.accept().await?;
        let state_conn = state.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_student_connection(stream, peer_addr, state_conn).await {
                tracing::debug!("Student connection {peer_addr} ended: {e}");
            }
        });
    }
}

async fn handle_student_connection(
    stream: TcpStream,
    peer_addr: SocketAddr,
    state: Arc<Mutex<TeacherState>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (mut reader, mut writer) = stream.into_split();

    let first: ControlMessage = read_frame(&mut reader).await?;
    let (machine_id, capabilities) = match first {
        ControlMessage::Register {
            machine_id,
            capabilities,
        } => (machine_id, capabilities),
        _ => return Err("first message must be Register".into()),
    };

    let (tx, mut rx) = mpsc::channel::<ControlMessage>(64);
    let media_addr = SocketAddr::new(peer_addr.ip(), capabilities.udp_media_port);

    let ack = {
        let mut st = state.lock().await;
        match st.seat_mgr.acquire_or_renew(&machine_id, now_unix_secs()) {
            Ok(seat) => {
                let lease = SeatLeasePacket {
                    seat_index: seat.seat_index,
                    lease_expires_unix: seat.lease_expires_unix,
                    vendor_license_token: st.seat_mgr.vendor_license_token().to_string(),
                };
                st.students.insert(
                    machine_id.clone(),
                    ConnectedStudent {
                        machine_id: machine_id.clone(),
                        media_addr,
                        capabilities,
                        tx,
                    },
                );
                // Rebalance K=5 Relay Tree whenever classroom roster changes
                st.rebuild_and_push_relay_tree(1);
                ControlMessage::RegisterAck {
                    accepted: true,
                    reason: None,
                    seat_lease: Some(lease),
                    heartbeat_interval_ms: 5000,
                }
            }
            Err(e) => ControlMessage::RegisterAck {
                accepted: false,
                reason: Some(e.to_string()),
                seat_lease: None,
                heartbeat_interval_ms: 5000,
            },
        }
    };

    let accepted = matches!(ack, ControlMessage::RegisterAck { accepted: true, .. });
    write_frame(&mut writer, &ack).await?;
    if !accepted {
        return Ok(());
    }

    // Writer task for outbound Teacher -> Student control messages
    let writer_handle = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_frame(&mut writer, &msg).await.is_err() {
                break;
            }
        }
    });

    // Reader loop for inbound Student -> Teacher control/thumbnail messages
    loop {
        match read_frame::<_, ControlMessage>(&mut reader).await {
            Ok(ControlMessage::Heartbeat { machine_id, .. }) => {
                let mut st = state.lock().await;
                let _ = st.seat_mgr.acquire_or_renew(&machine_id, now_unix_secs());
            }
            Ok(ControlMessage::ThumbnailFrame { .. }) => {
                let st = state.lock().await;
                st.thumbnails_received.fetch_add(1, Ordering::Relaxed);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }

    writer_handle.abort();
    {
        let mut st = state.lock().await;
        st.students.remove(&machine_id);
        st.seat_mgr.release(&machine_id);
        st.rebuild_and_push_relay_tree(1);
    }
    Ok(())
}

/// Pushes FEC-encoded frames paced via Token Bucket to ONLY the Tier-1 Relay Super-Nodes
/// (max 5 streams out of Teacher NIC -> handles 80+ machines smoothly on 100Mbps switches).
async fn run_broadcast_loop(
    state: Arc<Mutex<TeacherState>>,
    sock: Arc<UdpSocket>,
    fps: u64,
) {
    let interval = Duration::from_millis((1000 / fps.max(1)).max(16));
    let mut tick = tokio::time::interval(interval);
    let mut frame_id = 0u32;
    let mut pacer = TokenBucketPacer::new_mbps(40.0, 12.0);
    let start = Instant::now();

    loop {
        tick.tick().await;
        let targets: Vec<SocketAddr> = {
            let st = state.lock().await;
            if st.relay_direct_children.is_empty() {
                continue;
            }
            st.relay_direct_children.clone()
        };

        frame_id = frame_id.wrapping_add(1);
        // Periodic IDR Keyframe every 15 frames (~1.5s at 10fps)
        let is_idr = frame_id % 15 == 1;
        let (kind, payload_len) = if is_idr {
            (FrameKind::IdrKeyframe, 28_000usize)
        } else {
            (FrameKind::DeltaPFrame, 8_000usize)
        };

        // Synthetic deterministic frame payload (allows clients to verify bit-exact FEC recovery)
        let mut payload = vec![0u8; payload_len];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = ((frame_id as usize + i) % 251) as u8;
        }

        let ts_us = start.elapsed().as_micros() as u32;
        let shards = match encode_frame_fec(1, frame_id, kind, &payload, ts_us, FecProfile::default()) {
            Ok(s) => s,
            Err(e) => {
                warn!("FEC encode error: {e}");
                continue;
            }
        };

        for shard in shards {
            let wire = shard.to_bytes();
            let wait = pacer.reserve(wire.len() * targets.len());
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
            for target in &targets {
                let _ = sock.send_to(&wire, target).await;
            }
        }
    }
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}
