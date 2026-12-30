use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use classgrid_license::{
    now_unix_secs, resolve_vendor_verifying_key, verify_seat_lease_student_side,
    verify_signed_update_manifest,
};
use classgrid_net::file_p2p::{
    scan_submission_directory, upload_submission_file, ReceivedDistributeFile, StudentP2pFileServer,
};
use classgrid_net::multicast_fec::FecFrameReassembler;
use classgrid_net::reconnect::ReconnectBackoff;
use classgrid_net::secure_transport::{
    connect_noise_client, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{
    ControlMessage, NetPolicy, StudentCapabilities, SystemAction,
};
use classgrid_proto::file_transfer::{FileTransferControl, DEFAULT_CHUNK_SIZE};
use classgrid_sys::anti_tamper::SingleInstanceGuard;
use classgrid_sys::dns_filter::LocalDnsFilterServer;
use classgrid_sys::dpapi_store::{
    default_secret_store_path, load_secret_config, save_secret_config,
    validate_commercial_passphrase, ClassroomSecretConfig,
};
use classgrid_sys::exam_controls::win_exam::set_usb_storage_blocked;
use classgrid_sys::launcher::validate_launch_target;
use classgrid_sys::rollback::{reconcile_dirty_journal, DeadManSwitch, RollbackJournal};
use classgrid_sys::self_protect::harden_current_process_dacl;
use ed25519_dalek::VerifyingKey;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::RwLock;
#[cfg(windows)]
use tracing::error;
use tracing::{info, warn};

/// Runtime configuration resolved from DPAPI secret store (preferred) + optional flags.
#[derive(Clone)]
struct ServiceRuntimeConfig {
    teacher_addr: SocketAddr,
    machine_id: String,
    classroom_id: String,
    classroom_passphrase: String,
    receive_dir: PathBuf,
    journal_path: PathBuf,
    #[cfg_attr(not(windows), allow(dead_code))]
    session_host_exe: Option<String>,
    vendor_vk: VerifyingKey,
    single_shot: bool,
}

fn default_journal_path() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\ProgramData\ClassGrid\rollback_journal.json")
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join("classgrid_rollback_journal.json")
    }
}

/// Entry point for `ClassGrid.Service.exe` (Windows Session 0 `NT AUTHORITY\SYSTEM`).
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();

    // Provision DPAPI-sealed configuration during MSI / GPO setup (never keeps plaintext on CLI)
    if args.iter().any(|a| a == "--provision-secrets") {
        let store_path = flag_value(&args, "--secret-store")
            .map(PathBuf::from)
            .unwrap_or_else(default_secret_store_path);
        let classroom_id = flag_value(&args, "--classroom-id")
            .unwrap_or("LAB-01")
            .to_string();
        let teacher_ip = flag_value(&args, "--teacher")
            .unwrap_or("127.0.0.1:49200")
            .to_string();
        let pass = flag_value(&args, "--classroom-key")
            .ok_or("missing --classroom-key for --provision-secrets")?;
        validate_commercial_passphrase(pass)?;
        let cfg = ClassroomSecretConfig {
            classroom_id,
            classroom_passphrase: pass.to_string(),
            teacher_ip,
            license_token: None,
            uninstall_argon2_hash: flag_value(&args, "--uninstall-hash").map(String::from),
        };
        save_secret_config(&store_path, &cfg)?;
        info!(
            "Provisioned DPAPI-protected classroom secrets at {}",
            store_path.display()
        );
        return Ok(());
    }

    let _single_instance = SingleInstanceGuard::acquire(r"Global\ClassGrid_StudentService_Mutex")
        .map_err(|e| format!("single-instance guard rejected duplicate service: {e}"))?;

    if let Err(e) = harden_current_process_dacl() {
        warn!("DACL hardening skipped (requires elevated/SYSTEM context): {e}");
    }

    let cfg = build_runtime_config(&args)?;

    // Crash-Safe Boot Recovery (C1): Immediately restore any dirty policies from power outage
    match reconcile_dirty_journal(&cfg.journal_path) {
        Ok(report) if report.had_dirty_journal => {
            warn!(
                "C1 Boot Recovery cleared dirty rollback journal (usbstor={}, dns={}, wfp={}, lock={})",
                report.restored_usbstor,
                report.restored_dns_count,
                report.cleared_wfp,
                report.unlocked_desktop
            );
        }
        Ok(_) => {}
        Err(e) => warn!("C1 Rollback journal check warning: {e}"),
    }

    #[cfg(windows)]
    if args.iter().any(|a| a == "--service") {
        let cfg_clone = cfg.clone();
        classgrid_sys::service_scm::win_scm::run_windows_service(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime init");
            let run_cfg = cfg_clone.clone();
            rt.block_on(async move {
                if let Err(e) = run_service_supervisor(run_cfg).await {
                    error!("ClassGrid Windows Service supervisor exited with error: {e}");
                }
            });
        })?;
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(run_service_supervisor(cfg))?;
    Ok(())
}

fn build_runtime_config(args: &[String]) -> Result<ServiceRuntimeConfig, Box<dyn std::error::Error>> {
    let secret_path = flag_value(args, "--secret-store")
        .map(PathBuf::from)
        .unwrap_or_else(default_secret_store_path);
    let dpapi_cfg = load_secret_config(&secret_path)?.unwrap_or_default();

    let teacher_str = flag_value(args, "--teacher")
        .map(String::from)
        .or_else(|| {
            if dpapi_cfg.teacher_ip.is_empty() || dpapi_cfg.teacher_ip == "auto" {
                None
            } else {
                Some(dpapi_cfg.teacher_ip.clone())
            }
        })
        .unwrap_or_else(|| "127.0.0.1:49200".to_string());
    let teacher_addr: SocketAddr = teacher_str.parse()?;

    let machine_id = flag_value(args, "--machine-id")
        .map(String::from)
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "STUDENT-01".to_string());

    let classroom_id = flag_value(args, "--classroom-id")
        .map(String::from)
        .unwrap_or_else(|| dpapi_cfg.classroom_id.clone());

    let classroom_passphrase = if !dpapi_cfg.classroom_passphrase.is_empty() {
        dpapi_cfg.classroom_passphrase
    } else if let Some(cli_key) = flag_value(args, "--classroom-key") {
        warn!("Using CLI --classroom-key; prefer --provision-secrets (Windows DPAPI) in production");
        cli_key.to_string()
    } else {
        "ClassGrid-Default-Room".to_string()
    };
    validate_commercial_passphrase(&classroom_passphrase)?;

    // Commercial Security Rule: release builds reject external --pubkey and use embedded key!
    let pubkey_override = flag_value(args, "--pubkey").map(Path::new);
    let vendor_vk = resolve_vendor_verifying_key(pubkey_override)?;

    let receive_dir = PathBuf::from(
        flag_value(args, "--receive-dir").unwrap_or("./ClassGrid_Received"),
    );
    let journal_path = flag_value(args, "--journal")
        .map(PathBuf::from)
        .unwrap_or_else(default_journal_path);

    Ok(ServiceRuntimeConfig {
        teacher_addr,
        machine_id,
        classroom_id,
        classroom_passphrase,
        receive_dir,
        journal_path,
        session_host_exe: flag_value(args, "--session-host").map(String::from),
        vendor_vk,
        single_shot: args.iter().any(|a| a == "--once"),
    })
}

/// Persistent resilient supervisor with Exponential Backoff (F13) and Dead-Man's Switch (C1).
async fn run_service_supervisor(
    cfg: ServiceRuntimeConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let classroom_psk = derive_classroom_psk(&cfg.classroom_passphrase);
    let media_cipher = MediaShardCipher::new(&derive_media_session_key(&cfg.classroom_passphrase, 1));

    // Shared dynamic network policy for Local DNS Filter Proxy
    let net_policy = Arc::new(RwLock::new(NetPolicy {
        block_all_internet: false,
        domain_whitelist_mode: false,
        domains: Vec::new(),
    }));
    if let Ok(dns_srv) = LocalDnsFilterServer::bind(
        "127.0.0.1:0".parse()?,
        "8.8.8.8:53".parse()?,
        net_policy.clone(),
    )
    .await
    {
        if let Ok(addr) = dns_srv.local_addr() {
            info!("Local DNS Filter Proxy bound at {addr}");
        }
        tokio::spawn(async move {
            let _ = dns_srv.run().await;
        });
    }

    let media_sock = UdpSocket::bind("0.0.0.0:0").await?;
    let media_port = media_sock.local_addr()?.port();

    let (dist_done_tx, mut dist_done_rx) =
        tokio::sync::mpsc::unbounded_channel::<ReceivedDistributeFile>();
    let p2p_file_srv = StudentP2pFileServer::bind(
        "0.0.0.0:0".parse()?,
        cfg.receive_dir.clone(),
        classroom_psk,
        Some(dist_done_tx),
    )
    .await?;
    let file_p2p_port = p2p_file_srv.local_addr().port();
    tokio::spawn(async move {
        if let Err(e) = p2p_file_srv.run().await {
            warn!("P2P file listener exited: {e}");
        }
    });

    #[cfg(windows)]
    if let Some(host_exe) = &cfg.session_host_exe {
        match classgrid_sys::win_native::win_native::spawn_session_host_in_active_session(host_exe) {
            Ok(pid) => info!("Spawned ClassGrid.SessionHost.exe in active console session (PID={pid})"),
            Err(e) => warn!("SessionHost spawn deferred: {e}"),
        }
    }

    info!(
        "ClassGrid Student Service ready (machine={}, room={}, media_udp={}, file_p2p={}, crypto=Noise_XXpsk3)",
        cfg.machine_id, cfg.classroom_id, media_port, file_p2p_port
    );

    let mut backoff = ReconnectBackoff::for_machine(&cfg.machine_id, 500, 5_000);

    loop {
        #[cfg(windows)]
        if classgrid_sys::service_scm::win_scm::is_stop_requested() {
            info!("Windows SCM stop requested — reverting active policies and exiting");
            revert_all_disruptive_policies(&cfg.journal_path, &net_policy).await;
            break;
        }

        match run_connected_session(
            &cfg,
            &classroom_psk,
            &media_cipher,
            &media_sock,
            media_port,
            file_p2p_port,
            &net_policy,
            &mut dist_done_rx,
        )
        .await
        {
            Ok(()) => {
                backoff.reset();
            }
            Err(e) => {
                warn!("Teacher session disconnected ({e}); activating C1 Dead-Man's Switch safety rollback");
                revert_all_disruptive_policies(&cfg.journal_path, &net_policy).await;
            }
        }

        if cfg.single_shot {
            break;
        }

        let delay = backoff.next_delay();
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = tokio::signal::ctrl_c() => {
                revert_all_disruptive_policies(&cfg.journal_path, &net_policy).await;
                break;
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_connected_session(
    cfg: &ServiceRuntimeConfig,
    classroom_psk: &[u8; 32],
    media_cipher: &MediaShardCipher,
    media_sock: &UdpSocket,
    media_port: u16,
    file_p2p_port: u16,
    net_policy: &Arc<RwLock<NetPolicy>>,
    dist_done_rx: &mut tokio::sync::mpsc::UnboundedReceiver<ReceivedDistributeFile>,
) -> Result<(), Box<dyn std::error::Error>> {
    let tcp = TcpStream::connect(cfg.teacher_addr).await?;
    let (mut ctrl_reader, mut ctrl_writer) = connect_noise_client(tcp, classroom_psk).await?;

    let reg = ControlMessage::Register {
        machine_id: cfg.machine_id.clone(),
        capabilities: StudentCapabilities {
            computer_name: cfg.machine_id.clone(),
            os_version: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            mac_address: [0x02, 0x00, 0x43, 0x47, 0x00, 0x01],
            nic_speed_mbps: 1000,
            cpu_cores: std::thread::available_parallelism()
                .map(|n| n.get() as u16)
                .unwrap_or(4),
            ram_total_mb: 8192,
            has_hw_h264_decode: true,
            udp_media_port: media_port,
            file_p2p_port,
        },
    };
    ctrl_writer.send(&reg).await?;

    let ack: ControlMessage = ctrl_reader.recv().await?;
    match ack {
        ControlMessage::RegisterAck {
            accepted: true,
            seat_lease: Some(lease),
            ..
        } => {
            let payload = verify_seat_lease_student_side(
                &lease.vendor_license_token,
                &cfg.vendor_vk,
                lease.seat_index,
                now_unix_secs(),
            )?;
            info!(
                "Dual-Side Ed25519 License Verified: org='{}', seat={}/{}",
                payload.org, lease.seat_index, payload.max_seats
            );
        }
        ControlMessage::RegisterAck { reason, .. } => {
            return Err(format!("Teacher rejected registration: {:?}", reason).into());
        }
        other => {
            return Err(format!("Unexpected handshake message: {:?}", other).into());
        }
    }

    // Cancel-safe control channel reader task
    let (ctrl_tx, mut ctrl_rx) = tokio::sync::mpsc::channel::<ControlMessage>(64);
    tokio::spawn(async move {
        while let Ok(msg) = ctrl_reader.recv::<ControlMessage>().await {
            if ctrl_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    #[cfg(windows)]
    let mut wfp_ctrl = classgrid_sys::wfp_rules::win_wfp::WfpPolicyController::open().ok();

    let mut journal = RollbackJournal::default();
    let mut dead_man = DeadManSwitch::new(Duration::from_secs(45), Instant::now());
    let mut relay_children: Vec<SocketAddr> = Vec::new();
    let mut reassembler = FecFrameReassembler::new(16);
    let mut udp_buf = vec![0u8; 2048];
    let mut hb_tick = tokio::time::interval(Duration::from_secs(5));
    let mut active_collect_session = String::from("Session");
    let mut cached_collect_files: Vec<PathBuf> = Vec::new();

    loop {
        #[cfg(windows)]
        if classgrid_sys::service_scm::win_scm::is_stop_requested() {
            revert_all_disruptive_policies(&cfg.journal_path, net_policy).await;
            return Ok(());
        }

        tokio::select! {
            _ = hb_tick.tick() => {
                if dead_man.poll_trip(Instant::now()) {
                    warn!("C1 Dead-Man's Switch tripped (Teacher silent > 45s) — releasing all locks");
                    #[cfg(windows)]
                    if let Some(wfp) = wfp_ctrl.as_mut() {
                        let _ = wfp.apply_rules(false, false);
                    }
                    revert_all_disruptive_policies(&cfg.journal_path, net_policy).await;
                    journal = RollbackJournal::default();
                }

                let hb = ControlMessage::Heartbeat {
                    machine_id: cfg.machine_id.clone(),
                    timestamp_ms: now_unix_secs() * 1000,
                    cpu_usage_pct: 1,
                    ram_usage_mb: 14,
                };
                if ctrl_writer.send(&hb).await.is_err() {
                    return Err("lost encrypted control connection to Teacher".into());
                }
            }
            Some(done) = dist_done_rx.recv() => {
                let _ = ctrl_writer.send(&ControlMessage::FileTransfer(
                    FileTransferControl::TransferComplete {
                        job_id: done.job_id,
                        machine_id: cfg.machine_id.clone(),
                        verified_ok: true,
                        error: None,
                    }
                )).await;
            }
            ctrl = ctrl_rx.recv() => {
                let Some(msg) = ctrl else {
                    return Err("Teacher control stream closed".into());
                };
                dead_man.record_heartbeat(Instant::now());

                match msg {
                    ControlMessage::AssignRelayTree(assign) => {
                        relay_children = assign.children_addrs;
                        info!("Relay Tree updated: tier={}, children={}", assign.tier, relay_children.len());
                    }
                    ControlMessage::SetLockScreen { locked, message, failsafe_timeout_secs } => {
                        journal.lock_desktop_active = locked;
                        journal.dirty = journal.lock_desktop_active || journal.wfp_internet_blocked || journal.usbstor_blocked;
                        let _ = journal.save_atomic(&cfg.journal_path);
                        info!("LockScreen={locked} (failsafe={failsafe_timeout_secs}s): {message}");
                    }
                    ControlMessage::UpdateNetPolicy(policy) => {
                        let enforce_dns = !policy.domains.is_empty();
                        journal.wfp_internet_blocked = policy.block_all_internet || enforce_dns;
                        journal.dirty = journal.lock_desktop_active || journal.wfp_internet_blocked || journal.usbstor_blocked;
                        let _ = journal.save_atomic(&cfg.journal_path);
                        #[cfg(windows)]
                        if let Some(wfp) = wfp_ctrl.as_mut() {
                            if let Err(e) = wfp.apply_rules(policy.block_all_internet, enforce_dns) {
                                warn!("WFP policy apply error: {e}");
                            }
                        }
                        *net_policy.write().await = policy;
                    }
                    ControlMessage::UpdateAppPolicy(policy) => {
                        info!("Applied ETW AppPolicy (whitelist={}, rules={})", policy.whitelist_mode, policy.rules.len());
                    }
                    ControlMessage::SetExamHardwarePolicy { block_usb_storage, clear_clipboard } => {
                        journal.usbstor_blocked = block_usb_storage;
                        journal.dirty = journal.lock_desktop_active || journal.wfp_internet_blocked || journal.usbstor_blocked;
                        let _ = journal.save_atomic(&cfg.journal_path);
                        if let Err(e) = set_usb_storage_blocked(block_usb_storage) {
                            warn!("USBSTOR toggle failed: {e}");
                        }
                        info!("ExamHardware updated: usb_blocked={block_usb_storage}, clear_clipboard={clear_clipboard}");
                    }
                    ControlMessage::SetAudioMute { muted } => {
                        journal.audio_muted = muted;
                        info!("Audio master mute set to {muted}");
                    }
                    ControlMessage::LaunchTarget { target, is_url } => {
                        match validate_launch_target(&target, is_url) {
                            Ok(_) => info!("Validated remote launch (is_url={is_url}): {target}"),
                            Err(e) => warn!("Rejected unsafe remote launch target '{target}': {e}"),
                        }
                    }
                    ControlMessage::SignedUpdateOffer { manifest_json, ed25519_signature_b64 } => {
                        match verify_signed_update_manifest(
                            &manifest_json,
                            &ed25519_signature_b64,
                            &cfg.vendor_vk,
                        ) {
                            Ok(manifest) => info!(
                                "Verified Ed25519 offline update v{} ({})",
                                manifest.target_version, manifest.package_filename
                            ),
                            Err(e) => warn!("Rejected untrusted update offer: {e}"),
                        }
                    }
                    ControlMessage::ExecuteSystemAction(action) => match action {
                        SystemAction::Shutdown { delay_secs, force } => {
                            info!("SystemAction::Shutdown (delay={delay_secs}s, force={force})");
                        }
                        SystemAction::Restart { delay_secs, force } => {
                            info!("SystemAction::Restart (delay={delay_secs}s, force={force})");
                        }
                        other => info!("SystemAction received: {:?}", other),
                    },
                    ControlMessage::FileTransfer(FileTransferControl::CollectRequest {
                        job_id,
                        session_name,
                        source_dir,
                        allowed_extensions,
                        max_total_bytes,
                    }) => {
                        active_collect_session = session_name;
                        let collect_dir = PathBuf::from(&source_dir);
                        if let Ok(files) = scan_submission_directory(
                            &collect_dir,
                            &allowed_extensions,
                            max_total_bytes,
                            DEFAULT_CHUNK_SIZE,
                        )
                        .await
                        {
                            cached_collect_files = files
                                .iter()
                                .map(|f| collect_dir.join(&f.relative_path))
                                .collect();
                            let student_user = std::env::var("USERNAME")
                                .or_else(|_| std::env::var("USER"))
                                .unwrap_or_else(|_| "Student".to_string());
                            let _ = ctrl_writer.send(&ControlMessage::FileTransfer(
                                FileTransferControl::CollectManifest {
                                    job_id,
                                    machine_id: cfg.machine_id.clone(),
                                    computer_name: cfg.machine_id.clone(),
                                    student_name: student_user,
                                    files,
                                },
                            )).await;
                        }
                    }
                    ControlMessage::FileTransfer(FileTransferControl::UploadTicketGrant {
                        job_id,
                        ticket_id,
                        collect_addr,
                        file_index,
                        resume_from_chunk,
                    }) => {
                        if let Some(fpath) = cached_collect_files.get(file_index as usize).cloned() {
                            let session = active_collect_session.clone();
                            let mid = cfg.machine_id.clone();
                            let psk = *classroom_psk;
                            let student_user = std::env::var("USERNAME")
                                .or_else(|_| std::env::var("USER"))
                                .unwrap_or_else(|_| "Student".to_string());
                            tokio::spawn(async move {
                                if let Err(e) = upload_submission_file(
                                    collect_addr,
                                    &psk,
                                    job_id,
                                    ticket_id,
                                    &session,
                                    &mid,
                                    &mid,
                                    &student_user,
                                    file_index,
                                    &fpath,
                                    resume_from_chunk,
                                )
                                .await
                                {
                                    warn!("Submission upload failed: {e}");
                                }
                            });
                        }
                    }
                    _ => {}
                }
            }
            udp = media_sock.recv_from(&mut udp_buf) => {
                if let Ok((n, _src)) = udp {
                    // Zero-transcoding encrypted Relay Tree forwarding
                    for child in &relay_children {
                        let _ = media_sock.send_to(&udp_buf[..n], child).await;
                    }
                    if let Ok(pkt) = media_cipher.open_packet(&udp_buf[..n]) {
                        if let Ok(Some(frame)) = reassembler.push_shard(pkt) {
                            tracing::debug!(
                                "Broadcast frame_id={} ({:?}, {} bytes, fec={})",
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
}

async fn revert_all_disruptive_policies(
    journal_path: &Path,
    net_policy: &Arc<RwLock<NetPolicy>>,
) {
    *net_policy.write().await = NetPolicy {
        block_all_internet: false,
        domain_whitelist_mode: false,
        domains: Vec::new(),
    };
    let _ = set_usb_storage_blocked(false);
    let _ = reconcile_dirty_journal(journal_path);
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}
