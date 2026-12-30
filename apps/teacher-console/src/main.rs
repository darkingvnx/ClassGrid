use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use classgrid_classroom::{
    AttendanceEntry, AttendanceRegister, ChatEntry, ClassroomCommsHub, LabInventoryStore,
};
use classgrid_license::{
    collect_local_hwid, decode_key_bytes, now_unix_secs, verify_teacher_license, SeatManager,
};
use classgrid_net::file_p2p::{distribute_file_p2p, TeacherCollectServer};
use classgrid_net::multicast_fec::{encode_frame_fec, FecProfile, TokenBucketPacer};
use classgrid_net::relay_tree::{build_relay_tree, RelayPeer};
use classgrid_net::secure_transport::{
    accept_noise_server, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{ControlMessage, SeatLeasePacket, StudentCapabilities};
use classgrid_proto::file_transfer::{FileTransferControl, DEFAULT_CHUNK_SIZE};
use classgrid_proto::media::FrameKind;
use ed25519_dalek::VerifyingKey;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, Mutex};
use tracing::{info, warn};

struct ConnectedStudent {
    machine_id: String,
    media_addr: SocketAddr,
    file_p2p_addr: SocketAddr,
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
    collect_addr: SocketAddr,
    next_ticket_id: AtomicU64,
    attendance: AttendanceRegister,
    comms: ClassroomCommsHub,
    inventory: LabInventoryStore,
}

impl TeacherState {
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

    fn all_file_p2p_addrs(&self) -> Vec<SocketAddr> {
        self.students
            .values()
            .filter(|s| s.file_p2p_addr.port() != 0)
            .map(|s| s.file_p2p_addr)
            .collect()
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
    let classroom_pass = flag_value(&args, "--classroom-key").unwrap_or("ClassGrid-Default-Room");
    let submissions_dir = PathBuf::from(
        flag_value(&args, "--submissions-dir").unwrap_or("./ClassGrid_Submissions"),
    );
    let distribute_file_opt = flag_value(&args, "--distribute-file").map(PathBuf::from);
    let auto_broadcast = args.iter().any(|a| a == "--auto-broadcast");
    let broadcast_fps: u64 = flag_value(&args, "--fps")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    let classroom_psk = Arc::new(derive_classroom_psk(classroom_pass));
    let media_cipher = Arc::new(MediaShardCipher::new(&derive_media_session_key(
        classroom_pass,
        1,
    )));

    // 1. Offline Ed25519 License Verification + Fuzzy 2-of-3 HWID check
    let pub_raw = std::fs::read_to_string(pubkey_path)?;
    let pub_bytes = decode_key_bytes(&pub_raw)?;
    let verifying_key = VerifyingKey::from_bytes(&pub_bytes)?;
    let license_token = std::fs::read_to_string(license_path)?.trim().to_string();
    let local_hwid = collect_local_hwid();
    let payload = verify_teacher_license(&license_token, &verifying_key, &local_hwid, now_unix_secs())?;

    info!(
        "Teacher License Verified: org='{}', edition={}, max_seats={}, perpetual={}, crypto=Noise_XXpsk3+ChaCha20Poly1305",
        payload.org,
        payload.edition,
        payload.max_seats,
        payload.is_perpetual()
    );

    let media_sock = Arc::new(UdpSocket::bind("127.0.0.1:0").await?);
    let teacher_media_addr = media_sock.local_addr()?;

    // 2. Start Dedicated Concurrency-Bounded File Collect Server (max 4 simultaneous disk writes)
    let collect_bind = SocketAddr::new(bind_addr.ip(), 0);
    let collect_srv =
        TeacherCollectServer::bind(collect_bind, submissions_dir, *classroom_psk, 4).await?;
    let collect_addr = collect_srv.local_addr();
    let collect_metrics = collect_srv.metrics();
    tokio::spawn(async move {
        if let Err(e) = collect_srv.run().await {
            warn!("TeacherCollectServer stopped: {e}");
        }
    });

    let state = Arc::new(Mutex::new(TeacherState {
        seat_mgr: SeatManager::new(payload.max_seats, 120, license_token),
        students: HashMap::new(),
        relay_direct_children: Vec::new(),
        relay_tree_depth: 0,
        thumbnails_received: AtomicU64::new(0),
        teacher_media_addr,
        collect_addr,
        next_ticket_id: AtomicU64::new(1),
        attendance: AttendanceRegister::start_session("SESSION-DEFAULT", "ClassGrid Lab"),
        comms: ClassroomCommsHub::new(),
        inventory: LabInventoryStore::new(),
    }));

    // 3. Optional one-shot P2P File Distribute trigger once students connect
    if let Some(src_file) = distribute_file_opt {
        let st_dist = state.clone();
        let psk_dist = classroom_psk.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let peers = { st_dist.lock().await.all_file_p2p_addrs() };
            if !peers.is_empty() {
                match distribute_file_p2p(
                    &src_file,
                    1,
                    "Teacher_Materials",
                    &peers,
                    &psk_dist,
                    4,
                    DEFAULT_CHUNK_SIZE,
                )
                .await
                {
                    Ok(rep) => info!(
                        "P2P File Distribute Complete: {} peers via {} Tier-1 relays (depth={}, {} bytes, sha256={})",
                        rep.total_peers,
                        rep.teacher_direct_peers,
                        rep.tree_depth,
                        rep.total_bytes,
                        &rep.sha256_hex[..16]
                    ),
                    Err(e) => warn!("P2P File Distribute failed: {e}"),
                }
            }
        });
    }

    // 4. Spawn Encrypted Broadcast 1-to-80 Engine
    if auto_broadcast {
        let state_bcast = state.clone();
        let sock_bcast = media_sock.clone();
        let cipher_bcast = media_cipher.clone();
        tokio::spawn(async move {
            run_broadcast_loop(state_bcast, sock_bcast, cipher_bcast, broadcast_fps).await;
        });
    }

    // 5. Periodic telemetry logger
    {
        let state_log = state.clone();
        let cm = collect_metrics.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tick.tick().await;
                let st = state_log.lock().await;
                let thumbs = st.thumbnails_received.load(Ordering::Relaxed);
                let collected = cm.completed_files.load(Ordering::Relaxed);
                info!(
                    "[Teacher Telemetry] Seats={}/{}, RelayTier1={}, TreeDepth={}, ThumbnailsRecv={}, CollectedFiles={}",
                    st.students.len(),
                    st.seat_mgr.max_seats(),
                    st.relay_direct_children.len(),
                    st.relay_tree_depth,
                    thumbs,
                    collected
                );
            }
        });
    }

    // 6. Accept Noise-Encrypted Student TCP Control Connections
    let listener = TcpListener::bind(bind_addr).await?;
    info!(
        "ClassGrid Teacher Core listening on {} (media UDP={}, file collect TCP={}, encrypted)",
        bind_addr, teacher_media_addr, collect_addr
    );

    loop {
        let (stream, peer_addr) = listener.accept().await?;
        let state_conn = state.clone();
        let psk_conn = classroom_psk.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_student_connection(stream, peer_addr, state_conn, &psk_conn).await {
                tracing::debug!("Student connection {peer_addr} ended: {e}");
            }
        });
    }
}

async fn handle_student_connection(
    stream: TcpStream,
    peer_addr: SocketAddr,
    state: Arc<Mutex<TeacherState>>,
    classroom_psk: &[u8; 32],
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (mut reader, mut writer) = accept_noise_server(stream, classroom_psk).await?;

    let first: ControlMessage = reader.recv().await?;
    let (machine_id, capabilities) = match first {
        ControlMessage::Register {
            machine_id,
            capabilities,
        } => (machine_id, capabilities),
        _ => return Err("first message must be Register".into()),
    };

    let (tx, mut rx) = mpsc::channel::<ControlMessage>(64);
    let media_addr = SocketAddr::new(peer_addr.ip(), capabilities.udp_media_port);
    let file_p2p_addr = SocketAddr::new(peer_addr.ip(), capabilities.file_p2p_port);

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
                        file_p2p_addr,
                        capabilities,
                        tx: tx.clone(),
                    },
                );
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
    writer.send(&ack).await?;
    if !accepted {
        return Ok(());
    }

    let writer_handle = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if writer.send(&msg).await.is_err() {
                break;
            }
        }
    });

    loop {
        match reader.recv::<ControlMessage>().await {
            Ok(ControlMessage::Heartbeat { machine_id, .. }) => {
                let mut st = state.lock().await;
                let _ = st.seat_mgr.acquire_or_renew(&machine_id, now_unix_secs());
            }
            Ok(ControlMessage::ThumbnailFrame { .. }) => {
                let st = state.lock().await;
                st.thumbnails_received.fetch_add(1, Ordering::Relaxed);
            }
            Ok(ControlMessage::FileTransfer(FileTransferControl::CollectManifest {
                job_id,
                files,
                ..
            })) => {
                let (collect_addr, start_ticket) = {
                    let st = state.lock().await;
                    let base = st
                        .next_ticket_id
                        .fetch_add(files.len() as u64, Ordering::Relaxed);
                    (st.collect_addr, base)
                };
                for (file_idx, _) in files.iter().enumerate() {
                    let grant = ControlMessage::FileTransfer(FileTransferControl::UploadTicketGrant {
                        job_id,
                        ticket_id: start_ticket + file_idx as u64,
                        collect_addr,
                        file_index: file_idx as u16,
                        resume_from_chunk: 0,
                    });
                    let _ = tx.send(grant).await;
                }
            }
            Ok(ControlMessage::FileTransfer(FileTransferControl::TransferComplete {
                job_id,
                machine_id,
                verified_ok,
                error,
            })) => {
                info!(
                    "File transfer ack from {} (job={}, ok={}, err={:?})",
                    machine_id, job_id, verified_ok, error
                );
            }
            Ok(ControlMessage::AttendanceSubmit {
                machine_id,
                student_name,
                student_code,
                class_name,
                ..
            }) => {
                let mut st = state.lock().await;
                let comp = st
                    .students
                    .get(&machine_id)
                    .map(|s| s.capabilities.computer_name.clone())
                    .unwrap_or_else(|| machine_id.clone());
                st.attendance.record_sign_in(AttendanceEntry {
                    machine_id,
                    computer_name: comp,
                    student_name,
                    student_code,
                    class_name,
                    signed_in_unix: now_unix_secs(),
                });
            }
            Ok(ControlMessage::RaiseHandRequest {
                machine_id,
                topic,
                timestamp_ms,
            }) => {
                let mut st = state.lock().await;
                st.comms.raise_hand(machine_id, topic, timestamp_ms);
            }
            Ok(ControlMessage::ChatMessage {
                channel_id,
                sender_name,
                text,
                timestamp_ms,
            }) => {
                let mut st = state.lock().await;
                st.comms.append_chat(ChatEntry {
                    channel_id,
                    sender_name,
                    text,
                    timestamp_ms,
                });
            }
            Ok(ControlMessage::ReportInventory(inv)) => {
                let mut st = state.lock().await;
                st.inventory.upsert(inv);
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

async fn run_broadcast_loop(
    state: Arc<Mutex<TeacherState>>,
    sock: Arc<UdpSocket>,
    media_cipher: Arc<MediaShardCipher>,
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
        let is_idr = frame_id % 15 == 1;
        let (kind, payload_len) = if is_idr {
            (FrameKind::IdrKeyframe, 28_000usize)
        } else {
            (FrameKind::DeltaPFrame, 8_000usize)
        };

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
            let Ok(wire) = media_cipher.seal_packet(&shard) else {
                continue;
            };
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
