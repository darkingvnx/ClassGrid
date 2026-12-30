//! Reusable Teacher Console Core API (`TeacherController`) — Ready for Tauri v2 IPC (C7).
//!
//! Exposes a clean, JSON-serializable Command / Event architecture matching the frontend's
//! `IClassroomAdapter` 1-to-1:
//! - UI / Tauri `invoke()` calls `controller.execute(TeacherCommand::...)`.
//! - UI subscribes to `controller.subscribe_events()` (`tokio::sync::broadcast::Receiver<TeacherEvent>`)
//!   and pipes every event directly to `app.emit("classgrid-event", ev)`.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use classgrid_classroom::{
    AttendanceEntry, AttendanceRegister, ChatEntry, ClassroomCommsHub, KnownMachineRecord,
    LabInventoryStore, LabPersistentStore, QuickPollSession, QuickPollSummary, StudentGroupManager,
};
use classgrid_license::{
    collect_local_hwid, now_unix_secs, verify_teacher_license, LicensePayload, SeatManager,
};
use classgrid_media::{AbrQualityTier, AdaptiveBitrateController};
use classgrid_net::exhibit_relay::StudentExhibitRelay;
use classgrid_net::file_p2p::{distribute_file_p2p, DistributeReport, TeacherCollectServer};
use classgrid_net::multicast_fec::{encode_frame_fec, FecProfile, TokenBucketPacer};
use classgrid_net::relay_tree::{build_relay_tree, RelayPeer};
use classgrid_net::secure_transport::{
    accept_noise_server, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{
    AppPolicy, BroadcastTransportMode, BroadcastViewerMode, ControlMessage, NetPolicy,
    SeatLeasePacket, StudentCapabilities, SystemAction,
};
use classgrid_proto::file_transfer::{FileTransferControl, DEFAULT_CHUNK_SIZE};
use classgrid_proto::media::FrameKind;
use classgrid_sys::anti_tamper::build_strict_exam_blacklist;
use classgrid_sys::power_wol::send_wake_on_lan;
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{broadcast, mpsc, Mutex};
use tracing::warn;

/// Configuration needed to boot a `TeacherController`.
#[derive(Debug, Clone)]
pub struct TeacherConfig {
    pub bind_addr: SocketAddr,
    pub classroom_id: String,
    pub classroom_passphrase: String,
    pub license_token: String,
    pub vendor_public_key: VerifyingKey,
    pub submissions_dir: PathBuf,
    pub data_store_path: PathBuf,
    pub lan_broadcast_ip: Ipv4Addr,
    pub auto_broadcast_fps: Option<u64>,
}

/// Serializable student state snapshot emitted to Tauri UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentSnapshot {
    pub machine_id: String,
    pub computer_name: String,
    pub student_name: Option<String>,
    pub ip: String,
    pub mac: [u8; 6],
    pub online: bool,
    pub nic_speed_mbps: u32,
    pub locked: bool,
    pub internet_blocked: bool,
    pub app_blocked: bool,
    pub audio_muted: bool,
}

/// Live classroom telemetry snapshot emitted to Tauri UI Status Bar & Telemetry Strip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeacherTelemetrySnapshot {
    pub online_count: usize,
    pub max_seats: u32,
    pub org_name: String,
    pub perpetual_license: bool,
    pub broadcast_active: bool,
    pub exhibit_source_machine_id: Option<String>,
    pub transport_mode: BroadcastTransportMode,
    pub relay_tier1_count: usize,
    pub relay_tree_depth: u8,
    pub abr_target_bitrate_bps: u32,
    pub thumbnails_received: u64,
    pub collected_files: u64,
    pub pending_hands: usize,
}

/// Commands accepted by `TeacherController::execute(...)` (1-to-1 with Tauri `invoke` commands).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TeacherCommand {
    SetBroadcast {
        active: bool,
        viewer_mode: BroadcastViewerMode,
    },
    StartStudentExhibit {
        source_machine_id: String,
        include_audio: bool,
    },
    StopStudentExhibit,
    SetLockScreen {
        machine_ids: Vec<String>,
        locked: bool,
        message: String,
        failsafe_timeout_secs: u32,
    },
    SetNetPolicy {
        machine_ids: Vec<String>,
        policy: NetPolicy,
    },
    SetAppPolicy {
        machine_ids: Vec<String>,
        policy: AppPolicy,
    },
    SetAudioMute {
        machine_ids: Vec<String>,
        muted: bool,
    },
    ApplyPolicyPreset {
        machine_ids: Vec<String>,
        preset_id: String,
    },
    SetExamMode {
        enabled: bool,
    },
    DistributeFileP2p {
        machine_ids: Vec<String>,
        source_path: PathBuf,
        destination_dir: String,
    },
    CollectSubmissions {
        machine_ids: Vec<String>,
        session_name: String,
        source_dir: String,
        allowed_extensions: Vec<String>,
        max_total_bytes: u64,
    },
    WakeOnLan {
        machine_ids: Vec<String>,
    },
    PowerAction {
        machine_ids: Vec<String>,
        reboot: bool,
        delay_secs: u32,
        force: bool,
    },
    LaunchTarget {
        machine_ids: Vec<String>,
        target: String,
        is_url: bool,
    },
    StartAttendance {
        session_id: String,
        title: String,
        mandatory: bool,
    },
    SendChat {
        channel_id: String,
        sender_name: String,
        text: String,
        machine_ids: Vec<String>,
    },
    LaunchQuickPoll {
        poll_id: u32,
        question: String,
        options: Vec<String>,
    },
    ResolveHand {
        machine_id: String,
    },
}

/// Real-time events broadcast from `TeacherController` to Tauri UI / CLI listeners.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TeacherEvent {
    StudentConnected { machine_id: String, seat_index: u32 },
    StudentDisconnected { machine_id: String },
    Telemetry(TeacherTelemetrySnapshot),
    HandRaised { machine_id: String, topic: String },
    AttendanceRecorded { machine_id: String, student_name: String },
    ChatReceived(ChatEntry),
    PollUpdated(QuickPollSummary),
    DistributeCompleted { job_id: u64, total_peers: usize, sha256_hex: String },
    PolicyPresetApplied { preset_id: String, affected_count: usize },
    ExhibitStateChanged { active: bool, source_machine_id: Option<String> },
}

struct ConnectedStudent {
    machine_id: String,
    media_addr: SocketAddr,
    file_p2p_addr: SocketAddr,
    ip: String,
    capabilities: StudentCapabilities,
    locked: bool,
    internet_blocked: bool,
    app_blocked: bool,
    audio_muted: bool,
    tx: mpsc::Sender<ControlMessage>,
}

struct InnerState {
    license: LicensePayload,
    seat_mgr: SeatManager,
    students: HashMap<String, ConnectedStudent>,
    relay_direct_children: Vec<SocketAddr>,
    relay_tree_depth: u8,
    broadcast_active: bool,
    exhibit_source: Option<String>,
    exhibit_kill_switch: Option<Arc<AtomicBool>>,
    thumbnails_received: AtomicU64,
    teacher_media_addr: SocketAddr,
    collect_addr: SocketAddr,
    next_ticket_id: AtomicU64,
    next_job_id: AtomicU64,
    attendance: AttendanceRegister,
    groups: StudentGroupManager,
    comms: ClassroomCommsHub,
    inventory: LabInventoryStore,
    persistent: LabPersistentStore,
    data_store_path: PathBuf,
    abr: AdaptiveBitrateController,
    active_poll: Option<QuickPollSession>,
}

impl InnerState {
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

    fn send_to_targets(&self, machine_ids: &[String], msg: &ControlMessage) -> usize {
        let mut count = 0;
        for (mid, student) in &self.students {
            if machine_ids.is_empty() || machine_ids.iter().any(|id| id == mid) {
                if student.tx.try_send(msg.clone()).is_ok() {
                    count += 1;
                }
            }
        }
        count
    }

    fn snapshot_telemetry(&self, collected_files: u64) -> TeacherTelemetrySnapshot {
        TeacherTelemetrySnapshot {
            online_count: self.students.len(),
            max_seats: self.seat_mgr.max_seats(),
            org_name: self.license.org.clone(),
            perpetual_license: self.license.is_perpetual(),
            broadcast_active: self.broadcast_active,
            exhibit_source_machine_id: self.exhibit_source.clone(),
            transport_mode: BroadcastTransportMode::HierarchicalRelayTree,
            relay_tier1_count: self.relay_direct_children.len(),
            relay_tree_depth: self.relay_tree_depth,
            abr_target_bitrate_bps: self.abr.current_profile().target_bitrate_bps,
            thumbnails_received: self.thumbnails_received.load(Ordering::Relaxed),
            collected_files,
            pending_hands: self.comms.pending_hands().len(),
        }
    }
}

/// Primary handle used by both Tauri v2 Desktop App and CLI Headless Daemon.
#[derive(Clone)]
pub struct TeacherController {
    state: Arc<Mutex<InnerState>>,
    events_tx: broadcast::Sender<TeacherEvent>,
    classroom_psk: Arc<[u8; 32]>,
    media_cipher: Arc<MediaShardCipher>,
    control_addr: SocketAddr,
    collect_metrics: Arc<classgrid_net::file_p2p::CollectServerMetrics>,
    lan_broadcast_ip: Ipv4Addr,
}

impl TeacherController {
    /// Boots the complete Teacher Core (Ed25519 License check, Noise_XXpsk3 Control Server,
    /// Concurrency-Bounded CollectServer, Persistent Store, and optional Auto-Broadcast loop).
    pub async fn start(cfg: TeacherConfig) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let local_hwid = collect_local_hwid();
        let license = verify_teacher_license(
            &cfg.license_token,
            &cfg.vendor_public_key,
            &local_hwid,
            now_unix_secs(),
        )?;

        let classroom_psk = Arc::new(derive_classroom_psk(&cfg.classroom_passphrase));
        let media_cipher = Arc::new(MediaShardCipher::new(&derive_media_session_key(
            &cfg.classroom_passphrase,
            1,
        )));

        let media_sock = Arc::new(UdpSocket::bind("127.0.0.1:0").await?);
        let teacher_media_addr = media_sock.local_addr()?;

        let collect_srv = TeacherCollectServer::bind(
            SocketAddr::new(cfg.bind_addr.ip(), 0),
            cfg.submissions_dir.clone(),
            *classroom_psk,
            4,
        )
        .await?;
        let collect_addr = collect_srv.local_addr();
        let collect_metrics = collect_srv.metrics();
        tokio::spawn(async move {
            let _ = collect_srv.run().await;
        });

        let persistent =
            LabPersistentStore::load_or_default(&cfg.data_store_path, &cfg.classroom_id)
                .unwrap_or_else(|_| LabPersistentStore::new(&cfg.classroom_id));

        let (events_tx, _) = broadcast::channel(256);

        let listener = TcpListener::bind(cfg.bind_addr).await?;
        let control_addr = listener.local_addr()?;

        let state = Arc::new(Mutex::new(InnerState {
            seat_mgr: SeatManager::new(license.max_seats, 120, cfg.license_token.clone()),
            license,
            students: HashMap::new(),
            relay_direct_children: Vec::new(),
            relay_tree_depth: 0,
            broadcast_active: cfg.auto_broadcast_fps.is_some(),
            exhibit_source: None,
            exhibit_kill_switch: None,
            thumbnails_received: AtomicU64::new(0),
            teacher_media_addr,
            collect_addr,
            next_ticket_id: AtomicU64::new(1),
            next_job_id: AtomicU64::new(1),
            attendance: AttendanceRegister::start_session("SESSION-DEFAULT", "ClassGrid Lab"),
            groups: StudentGroupManager::new(),
            comms: ClassroomCommsHub::new(),
            inventory: LabInventoryStore::new(),
            persistent,
            data_store_path: cfg.data_store_path,
            abr: AdaptiveBitrateController::new(AbrQualityTier::UltraSharp),
            active_poll: None,
        }));

        // Accept loop for Noise_XXpsk3 Student connections
        {
            let st_acc = state.clone();
            let psk_acc = classroom_psk.clone();
            let ev_acc = events_tx.clone();
            tokio::spawn(async move {
                loop {
                    let Ok((stream, peer_addr)) = listener.accept().await else {
                        break;
                    };
                    let st_c = st_acc.clone();
                    let psk_c = psk_acc.clone();
                    let ev_c = ev_acc.clone();
                    tokio::spawn(async move {
                        let _ = handle_student_conn(stream, peer_addr, st_c, &psk_c, ev_c).await;
                    });
                }
            });
        }

        // Optional Broadcast loop (used in auto-broadcast CLI stress test or when toggled on)
        if let Some(fps) = cfg.auto_broadcast_fps {
            let st_b = state.clone();
            let sock_b = media_sock.clone();
            let cipher_b = media_cipher.clone();
            tokio::spawn(async move {
                run_broadcast_loop(st_b, sock_b, cipher_b, fps).await;
            });
        }

        // Periodic Telemetry event tick (every 2 seconds)
        {
            let st_t = state.clone();
            let ev_t = events_tx.clone();
            let cm_t = collect_metrics.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(2));
                loop {
                    tick.tick().await;
                    let collected = cm_t.completed_files.load(Ordering::Relaxed);
                    let snap = { st_t.lock().await.snapshot_telemetry(collected) };
                    let _ = ev_t.send(TeacherEvent::Telemetry(snap));
                }
            });
        }

        Ok(Self {
            state,
            events_tx,
            classroom_psk,
            media_cipher,
            control_addr,
            collect_metrics,
            lan_broadcast_ip: cfg.lan_broadcast_ip,
        })
    }

    pub fn control_addr(&self) -> SocketAddr {
        self.control_addr
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<TeacherEvent> {
        self.events_tx.subscribe()
    }

    pub async fn telemetry(&self) -> TeacherTelemetrySnapshot {
        let collected = self.collect_metrics.completed_files.load(Ordering::Relaxed);
        self.state.lock().await.snapshot_telemetry(collected)
    }

    pub async fn roster_snapshots(&self) -> Vec<StudentSnapshot> {
        let st = self.state.lock().await;
        st.students
            .values()
            .map(|s| StudentSnapshot {
                machine_id: s.machine_id.clone(),
                computer_name: s.capabilities.computer_name.clone(),
                student_name: st
                    .attendance
                    .student_name_for(&s.machine_id)
                    .map(String::from),
                ip: s.ip.clone(),
                mac: s.capabilities.mac_address,
                online: true,
                nic_speed_mbps: s.capabilities.nic_speed_mbps,
                locked: s.locked,
                internet_blocked: s.internet_blocked,
                app_blocked: s.app_blocked,
                audio_muted: s.audio_muted,
            })
            .collect()
    }

    /// Executes any `TeacherCommand` dispatched from Tauri IPC or CLI.
    pub async fn execute(&self, cmd: TeacherCommand) -> Result<(), String> {
        match cmd {
            TeacherCommand::SetBroadcast { active, viewer_mode } => {
                let mut st = self.state.lock().await;
                st.broadcast_active = active;
                st.send_to_targets(&[], &ControlMessage::SetBroadcastViewerMode(viewer_mode));
            }
            TeacherCommand::StartStudentExhibit {
                source_machine_id,
                include_audio,
            } => {
                let (source_media, targets, source_tx) = {
                    let st = self.state.lock().await;
                    let src = st
                        .students
                        .get(&source_machine_id)
                        .ok_or_else(|| format!("student {source_machine_id} not connected"))?;
                    (
                        src.media_addr,
                        st.relay_direct_children.clone(),
                        src.tx.clone(),
                    )
                };

                let relay = StudentExhibitRelay::bind(
                    SocketAddr::new(self.control_addr.ip(), 0),
                    source_media,
                    targets,
                    self.media_cipher.clone(),
                )
                .await
                .map_err(|e| e.to_string())?;
                let ingest_addr = relay.ingest_addr();
                let kill = relay.kill_switch_handle();
                tokio::spawn(async move {
                    let _ = relay.run().await;
                });

                {
                    let mut st = self.state.lock().await;
                    if let Some(prev_kill) = st.exhibit_kill_switch.replace(kill) {
                        prev_kill.store(true, Ordering::Release);
                    }
                    st.exhibit_source = Some(source_machine_id.clone());
                }

                let _ = source_tx
                    .send(ControlMessage::ExhibitControl {
                        active: true,
                        stream_id: 2,
                        teacher_ingest_addr: ingest_addr,
                        include_audio,
                    })
                    .await;
                let _ = self.events_tx.send(TeacherEvent::ExhibitStateChanged {
                    active: true,
                    source_machine_id: Some(source_machine_id),
                });
            }
            TeacherCommand::StopStudentExhibit => {
                let mut st = self.state.lock().await;
                if let Some(kill) = st.exhibit_kill_switch.take() {
                    kill.store(true, Ordering::Release);
                }
                st.exhibit_source = None;
                let _ = self.events_tx.send(TeacherEvent::ExhibitStateChanged {
                    active: false,
                    source_machine_id: None,
                });
            }
            TeacherCommand::SetLockScreen {
                machine_ids,
                locked,
                message,
                failsafe_timeout_secs,
            } => {
                let mut st = self.state.lock().await;
                for (mid, s) in &mut st.students {
                    if machine_ids.is_empty() || machine_ids.contains(mid) {
                        s.locked = locked;
                    }
                }
                st.send_to_targets(
                    &machine_ids,
                    &ControlMessage::SetLockScreen {
                        locked,
                        message,
                        failsafe_timeout_secs,
                    },
                );
            }
            TeacherCommand::SetNetPolicy {
                machine_ids,
                policy,
            } => {
                let mut st = self.state.lock().await;
                for (mid, s) in &mut st.students {
                    if machine_ids.is_empty() || machine_ids.contains(mid) {
                        s.internet_blocked = policy.block_all_internet;
                    }
                }
                st.send_to_targets(&machine_ids, &ControlMessage::UpdateNetPolicy(policy));
            }
            TeacherCommand::SetAppPolicy {
                machine_ids,
                policy,
            } => {
                let mut st = self.state.lock().await;
                for (mid, s) in &mut st.students {
                    if machine_ids.is_empty() || machine_ids.contains(mid) {
                        s.app_blocked = policy.whitelist_mode || !policy.rules.is_empty();
                    }
                }
                st.send_to_targets(&machine_ids, &ControlMessage::UpdateAppPolicy(policy));
            }
            TeacherCommand::SetAudioMute { machine_ids, muted } => {
                let mut st = self.state.lock().await;
                for (mid, s) in &mut st.students {
                    if machine_ids.is_empty() || machine_ids.contains(mid) {
                        s.audio_muted = muted;
                    }
                }
                st.send_to_targets(&machine_ids, &ControlMessage::SetAudioMute { muted });
            }
            TeacherCommand::ApplyPolicyPreset {
                machine_ids,
                preset_id,
            } => {
                let preset = {
                    let st = self.state.lock().await;
                    st.persistent
                        .find_preset(&preset_id)
                        .cloned()
                        .ok_or_else(|| format!("unknown preset '{preset_id}'"))?
                };
                let net_pol = NetPolicy {
                    block_all_internet: preset.block_all_internet,
                    domain_whitelist_mode: preset.domain_whitelist_mode,
                    domains: preset.domains,
                };
                let affected = {
                    let mut st = self.state.lock().await;
                    for (mid, s) in &mut st.students {
                        if machine_ids.is_empty() || machine_ids.contains(mid) {
                            s.internet_blocked = net_pol.block_all_internet;
                            s.app_blocked =
                                preset.app_policy.whitelist_mode || !preset.app_policy.rules.is_empty();
                        }
                    }
                    let c = st.send_to_targets(&machine_ids, &ControlMessage::UpdateNetPolicy(net_pol));
                    st.send_to_targets(&machine_ids, &ControlMessage::UpdateAppPolicy(preset.app_policy));
                    st.send_to_targets(
                        &machine_ids,
                        &ControlMessage::SetExamHardwarePolicy {
                            block_usb_storage: preset.block_usb_storage,
                            clear_clipboard: preset.clear_clipboard,
                        },
                    );
                    c
                };
                let _ = self.events_tx.send(TeacherEvent::PolicyPresetApplied {
                    preset_id,
                    affected_count: affected,
                });
            }
            TeacherCommand::SetExamMode { enabled } => {
                let mut st = self.state.lock().await;
                let net = NetPolicy {
                    block_all_internet: enabled,
                    domain_whitelist_mode: false,
                    domains: vec![],
                };
                let app = if enabled {
                    build_strict_exam_blacklist(vec![])
                } else {
                    AppPolicy {
                        whitelist_mode: false,
                        rules: vec![],
                    }
                };
                for s in st.students.values_mut() {
                    s.internet_blocked = enabled;
                    s.app_blocked = enabled;
                }
                st.send_to_targets(&[], &ControlMessage::UpdateNetPolicy(net));
                st.send_to_targets(&[], &ControlMessage::UpdateAppPolicy(app));
                st.send_to_targets(
                    &[],
                    &ControlMessage::SetExamHardwarePolicy {
                        block_usb_storage: enabled,
                        clear_clipboard: enabled,
                    },
                );
            }
            TeacherCommand::DistributeFileP2p {
                machine_ids,
                source_path,
                destination_dir,
            } => {
                let (job_id, peers) = {
                    let st = self.state.lock().await;
                    let jid = st.next_job_id.fetch_add(1, Ordering::Relaxed);
                    let list: Vec<SocketAddr> = st
                        .students
                        .values()
                        .filter(|s| {
                            s.file_p2p_addr.port() != 0
                                && (machine_ids.is_empty() || machine_ids.contains(&s.machine_id))
                        })
                        .map(|s| s.file_p2p_addr)
                        .collect();
                    (jid, list)
                };
                let report: DistributeReport = distribute_file_p2p(
                    &source_path,
                    job_id,
                    &destination_dir,
                    &peers,
                    &self.classroom_psk,
                    4,
                    DEFAULT_CHUNK_SIZE,
                )
                .await
                .map_err(|e| e.to_string())?;
                let _ = self.events_tx.send(TeacherEvent::DistributeCompleted {
                    job_id: report.job_id,
                    total_peers: report.total_peers,
                    sha256_hex: report.sha256_hex,
                });
            }
            TeacherCommand::CollectSubmissions {
                machine_ids,
                session_name,
                source_dir,
                allowed_extensions,
                max_total_bytes,
            } => {
                let st = self.state.lock().await;
                let job_id = st.next_job_id.fetch_add(1, Ordering::Relaxed);
                st.send_to_targets(
                    &machine_ids,
                    &ControlMessage::FileTransfer(FileTransferControl::CollectRequest {
                        job_id,
                        session_name,
                        source_dir,
                        allowed_extensions,
                        max_total_bytes,
                    }),
                );
            }
            TeacherCommand::WakeOnLan { machine_ids } => {
                let macs: Vec<[u8; 6]> = {
                    let st = self.state.lock().await;
                    st.persistent
                        .known_machines
                        .values()
                        .filter(|m| machine_ids.is_empty() || machine_ids.contains(&m.machine_id))
                        .map(|m| m.mac_address)
                        .collect()
                };
                for mac in macs {
                    let _ = send_wake_on_lan(mac, self.lan_broadcast_ip).await;
                }
            }
            TeacherCommand::PowerAction {
                machine_ids,
                reboot,
                delay_secs,
                force,
            } => {
                let st = self.state.lock().await;
                let act = if reboot {
                    SystemAction::Restart { delay_secs, force }
                } else {
                    SystemAction::Shutdown { delay_secs, force }
                };
                st.send_to_targets(&machine_ids, &ControlMessage::ExecuteSystemAction(act));
            }
            TeacherCommand::LaunchTarget {
                machine_ids,
                target,
                is_url,
            } => {
                let st = self.state.lock().await;
                st.send_to_targets(&machine_ids, &ControlMessage::LaunchTarget { target, is_url });
            }
            TeacherCommand::StartAttendance {
                session_id,
                title,
                mandatory,
            } => {
                let mut st = self.state.lock().await;
                st.attendance = AttendanceRegister::start_session(&session_id, &title);
                st.send_to_targets(
                    &[],
                    &ControlMessage::AttendanceRequest {
                        session_id,
                        title,
                        mandatory,
                    },
                );
            }
            TeacherCommand::SendChat {
                channel_id,
                sender_name,
                text,
                machine_ids,
            } => {
                let ts = now_unix_secs() * 1000;
                let mut st = self.state.lock().await;
                let entry = ChatEntry {
                    channel_id: channel_id.clone(),
                    sender_name: sender_name.clone(),
                    text: text.clone(),
                    timestamp_ms: ts,
                };
                st.comms.append_chat(entry.clone());
                st.send_to_targets(
                    &machine_ids,
                    &ControlMessage::ChatMessage {
                        channel_id,
                        sender_name,
                        text,
                        timestamp_ms: ts,
                    },
                );
                let _ = self.events_tx.send(TeacherEvent::ChatReceived(entry));
            }
            TeacherCommand::LaunchQuickPoll {
                poll_id,
                question,
                options,
            } => {
                let mut st = self.state.lock().await;
                st.active_poll = Some(QuickPollSession::new(
                    poll_id,
                    question.clone(),
                    options.clone(),
                ));
                st.send_to_targets(
                    &[],
                    &ControlMessage::QuickPollLaunch {
                        poll_id,
                        question,
                        options,
                    },
                );
            }
            TeacherCommand::ResolveHand { machine_id } => {
                let mut st = self.state.lock().await;
                st.comms.resolve_hand(&machine_id);
                st.send_to_targets(
                    std::slice::from_ref(&machine_id),
                    &ControlMessage::ResolveHandRequest {
                        machine_id: machine_id.clone(),
                    },
                );
            }
        }
        Ok(())
    }

    /// Splits the currently connected roster into Even/Odd Exam groups (`De_A_Le` / `De_B_Chan`).
    pub async fn split_even_odd_exam_groups(&self) -> (Vec<String>, Vec<String>) {
        let mut st = self.state.lock().await;
        let mut ids: Vec<String> = st.students.keys().cloned().collect();
        ids.sort();
        st.groups.split_even_odd_exam_groups(&ids)
    }

    /// Exports current classroom attendance as Excel-safe UTF-8 BOM CSV.
    pub async fn export_attendance_csv(&self) -> String {
        self.state.lock().await.attendance.export_excel_csv()
    }
}

async fn handle_student_conn(
    stream: TcpStream,
    peer_addr: SocketAddr,
    state: Arc<Mutex<InnerState>>,
    classroom_psk: &[u8; 32],
    events_tx: broadcast::Sender<TeacherEvent>,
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

    let (ack, seat_idx_opt) = {
        let mut st = state.lock().await;
        match st.seat_mgr.acquire_or_renew(&machine_id, now_unix_secs()) {
            Ok(seat) => {
                let lease = SeatLeasePacket {
                    seat_index: seat.seat_index,
                    lease_expires_unix: seat.lease_expires_unix,
                    vendor_license_token: st.seat_mgr.vendor_license_token().to_string(),
                };
                // Persist known MAC address atomically for morning WoL
                st.persistent.upsert_known_machine(KnownMachineRecord {
                    machine_id: machine_id.clone(),
                    computer_name: capabilities.computer_name.clone(),
                    mac_address: capabilities.mac_address,
                    last_ip: peer_addr.ip().to_string(),
                    last_seen_unix: now_unix_secs(),
                });
                let _ = st.persistent.save_atomic(&st.data_store_path);

                st.students.insert(
                    machine_id.clone(),
                    ConnectedStudent {
                        machine_id: machine_id.clone(),
                        media_addr,
                        file_p2p_addr,
                        ip: peer_addr.ip().to_string(),
                        capabilities,
                        locked: false,
                        internet_blocked: false,
                        app_blocked: false,
                        audio_muted: false,
                        tx: tx.clone(),
                    },
                );
                st.rebuild_and_push_relay_tree(1);
                (
                    ControlMessage::RegisterAck {
                        accepted: true,
                        reason: None,
                        seat_lease: Some(lease),
                        heartbeat_interval_ms: 5000,
                    },
                    Some(seat.seat_index),
                )
            }
            Err(e) => (
                ControlMessage::RegisterAck {
                    accepted: false,
                    reason: Some(e.to_string()),
                    seat_lease: None,
                    heartbeat_interval_ms: 5000,
                },
                None,
            ),
        }
    };

    writer.send(&ack).await?;
    let Some(seat_index) = seat_idx_opt else {
        return Ok(());
    };
    let _ = events_tx.send(TeacherEvent::StudentConnected {
        machine_id: machine_id.clone(),
        seat_index,
    });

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
                    let grant =
                        ControlMessage::FileTransfer(FileTransferControl::UploadTicketGrant {
                            job_id,
                            ticket_id: start_ticket + file_idx as u64,
                            collect_addr,
                            file_index: file_idx as u16,
                            resume_from_chunk: 0,
                        });
                    let _ = tx.send(grant).await;
                }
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
                    machine_id: machine_id.clone(),
                    computer_name: comp,
                    student_name: student_name.clone(),
                    student_code,
                    class_name,
                    signed_in_unix: now_unix_secs(),
                });
                let _ = events_tx.send(TeacherEvent::AttendanceRecorded {
                    machine_id,
                    student_name,
                });
            }
            Ok(ControlMessage::RaiseHandRequest {
                machine_id,
                topic,
                timestamp_ms,
            }) => {
                let mut st = state.lock().await;
                st.comms.raise_hand(machine_id.clone(), topic.clone(), timestamp_ms);
                let _ = events_tx.send(TeacherEvent::HandRaised { machine_id, topic });
            }
            Ok(ControlMessage::ChatMessage {
                channel_id,
                sender_name,
                text,
                timestamp_ms,
            }) => {
                let entry = ChatEntry {
                    channel_id,
                    sender_name,
                    text,
                    timestamp_ms,
                };
                state.lock().await.comms.append_chat(entry.clone());
                let _ = events_tx.send(TeacherEvent::ChatReceived(entry));
            }
            Ok(ControlMessage::QuickPollAnswer {
                machine_id,
                option_index,
                ..
            }) => {
                let mut st = state.lock().await;
                if let Some(poll) = st.active_poll.as_mut() {
                    if poll.submit_answer(machine_id, option_index) {
                        let _ = events_tx.send(TeacherEvent::PollUpdated(poll.summarize()));
                    }
                }
            }
            Ok(ControlMessage::ReportInventory(inv)) => {
                state.lock().await.inventory.upsert(inv);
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
    let _ = events_tx.send(TeacherEvent::StudentDisconnected { machine_id });
    Ok(())
}

async fn run_broadcast_loop(
    state: Arc<Mutex<InnerState>>,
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
            if !st.broadcast_active || st.relay_direct_children.is_empty() {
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
        let shards =
            match encode_frame_fec(1, frame_id, kind, &payload, ts_us, FecProfile::default()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use classgrid_license::{generate_keypair, issue_license, LicensePayload};
    use classgrid_net::secure_transport::connect_noise_client;

    #[tokio::test]
    async fn teacher_controller_executes_presets_and_emits_events_over_noise() {
        let tmp = std::env::temp_dir().join(format!("classgrid_tc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let (sk, vk) = generate_keypair();
        let hwid = collect_local_hwid();
        let payload = LicensePayload {
            version: 1,
            lic_id: "CG-TEST-80".into(),
            org: "THPT Test Lab".into(),
            edition: "PRO".into(),
            max_seats: 80,
            features: vec!["*".into()],
            hwid_components: hwid.to_array(),
            issued_at: now_unix_secs(),
            expires_at: 0,
        };
        let token = issue_license(&sk, &payload).unwrap();
        let pass = "Room-Test-Key";

        let ctrl = TeacherController::start(TeacherConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            classroom_id: "LAB-01".into(),
            classroom_passphrase: pass.into(),
            license_token: token,
            vendor_public_key: vk,
            submissions_dir: tmp.join("subs"),
            data_store_path: tmp.join("lab_state.json"),
            lan_broadcast_ip: Ipv4Addr::new(127, 0, 0, 1),
            auto_broadcast_fps: None,
        })
        .await
        .unwrap();

        let mut ev_rx = ctrl.subscribe_events();

        // Connect an encrypted Noise student client
        let tcp = TcpStream::connect(ctrl.control_addr()).await.unwrap();
        let psk = derive_classroom_psk(pass);
        let (mut s_reader, mut s_writer) = connect_noise_client(tcp, &psk).await.unwrap();
        s_writer
            .send(&ControlMessage::Register {
                machine_id: "LAB01-PC01".into(),
                capabilities: StudentCapabilities {
                    computer_name: "PC-01".into(),
                    os_version: "Win11".into(),
                    mac_address: [0x02, 0x00, 0x43, 0x47, 0x01, 0x01],
                    nic_speed_mbps: 1000,
                    cpu_cores: 8,
                    ram_total_mb: 16384,
                    has_hw_h264_decode: true,
                    udp_media_port: 49501,
                    file_p2p_port: 49601,
                },
            })
            .await
            .unwrap();

        let ack: ControlMessage = s_reader.recv().await.unwrap();
        assert!(matches!(ack, ControlMessage::RegisterAck { accepted: true, .. }));
        // Drain initial AssignRelayTree
        let _assign: ControlMessage = s_reader.recv().await.unwrap();

        // Verify TeacherEvent::StudentConnected was emitted (skipping any periodic Telemetry tick)
        let connected_ev = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match ev_rx.recv().await.unwrap() {
                    TeacherEvent::Telemetry(_) => continue,
                    other => break other,
                }
            }
        })
        .await
        .unwrap();
        assert!(matches!(
            connected_ev,
            TeacherEvent::StudentConnected { seat_index: 1, .. }
        ));

        // Execute 1-click Vietnamese Exam Preset command
        ctrl.execute(TeacherCommand::ApplyPolicyPreset {
            machine_ids: vec![],
            preset_id: "exam_programming".into(),
        })
        .await
        .unwrap();

        // Student receives UpdateNetPolicy + UpdateAppPolicy + SetExamHardwarePolicy over Noise
        let m1: ControlMessage = s_reader.recv().await.unwrap();
        let m2: ControlMessage = s_reader.recv().await.unwrap();
        let m3: ControlMessage = s_reader.recv().await.unwrap();
        assert!(matches!(m1, ControlMessage::UpdateNetPolicy(p) if p.block_all_internet));
        assert!(matches!(m2, ControlMessage::UpdateAppPolicy(p) if p.whitelist_mode));
        assert!(matches!(
            m3,
            ControlMessage::SetExamHardwarePolicy {
                block_usb_storage: true,
                clear_clipboard: true
            }
        ));

        // Verify WoL MAC address was persisted atomically to disk
        let persisted = LabPersistentStore::load_or_default(&tmp.join("lab_state.json"), "LAB-01").unwrap();
        assert!(persisted.known_machines.contains_key("LAB01-PC01"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
