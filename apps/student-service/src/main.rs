use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use classgrid_license::{decode_key_bytes, now_unix_secs, verify_seat_lease_student_side};
use classgrid_net::file_p2p::{
    scan_submission_directory, upload_submission_file, ReceivedDistributeFile, StudentP2pFileServer,
};
use classgrid_net::multicast_fec::FecFrameReassembler;
use classgrid_net::secure_transport::{
    connect_noise_client, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{ControlMessage, StudentCapabilities};
use classgrid_proto::file_transfer::{FileTransferControl, DEFAULT_CHUNK_SIZE};
use classgrid_sys::self_protect::harden_current_process_dacl;
use ed25519_dalek::VerifyingKey;
use tokio::net::{TcpStream, UdpSocket};
use tracing::{info, warn};

/// Entry point for `ClassGrid.Service.exe` (Windows Session 0 `NT AUTHORITY\SYSTEM`).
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
    let classroom_pass = flag_value(&args, "--classroom-key").unwrap_or("ClassGrid-Default-Room");
    let receive_dir = PathBuf::from(
        flag_value(&args, "--receive-dir").unwrap_or("./ClassGrid_Received"),
    );
    let pubkey_path = flag_value(&args, "--pubkey");

    let classroom_psk = derive_classroom_psk(classroom_pass);
    let media_cipher = MediaShardCipher::new(&derive_media_session_key(classroom_pass, 1));

    let vendor_vk = pubkey_path.map(|p| {
        let raw = std::fs::read_to_string(p).expect("failed to read vendor pubkey");
        let bytes = decode_key_bytes(&raw).expect("invalid vendor pubkey");
        VerifyingKey::from_bytes(&bytes).expect("invalid Ed25519 key")
    });

    // Bind UDP Media socket + Dedicated Encrypted P2P File Relay Listener
    let media_sock = UdpSocket::bind("0.0.0.0:0").await?;
    let media_port = media_sock.local_addr()?.port();

    let (dist_done_tx, mut dist_done_rx) =
        tokio::sync::mpsc::unbounded_channel::<ReceivedDistributeFile>();
    let p2p_file_srv = StudentP2pFileServer::bind(
        "0.0.0.0:0".parse()?,
        receive_dir.clone(),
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

    info!(
        "ClassGrid Student Service started (machine_id={}, media_udp={}, file_p2p={}, encrypted=Noise_XXpsk3)",
        machine_id, media_port, file_p2p_port
    );

    #[cfg(windows)]
    if let Some(host_exe) = flag_value(&args, "--session-host") {
        match classgrid_sys::win_native::win_native::spawn_session_host_in_active_session(host_exe) {
            Ok(pid) => info!("Spawned ClassGrid.SessionHost.exe in active console session (PID={pid})"),
            Err(e) => warn!("SessionHost spawn deferred: {e}"),
        }
    }

    let tcp = TcpStream::connect(teacher_addr).await?;
    let (mut ctrl_reader, mut ctrl_writer) = connect_noise_client(tcp, &classroom_psk).await?;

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

    // Dedicated cancel-safe control reader task
    let (ctrl_tx, mut ctrl_rx) = tokio::sync::mpsc::channel::<ControlMessage>(64);
    tokio::spawn(async move {
        while let Ok(msg) = ctrl_reader.recv::<ControlMessage>().await {
            if ctrl_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    let mut relay_children: Vec<SocketAddr> = Vec::new();
    let mut reassembler = FecFrameReassembler::new(16);
    let mut udp_buf = vec![0u8; 2048];
    let mut hb_tick = tokio::time::interval(Duration::from_secs(5));
    let mut active_collect_session = String::from("Session");
    let mut cached_collect_files: Vec<PathBuf> = Vec::new();

    loop {
        tokio::select! {
            _ = hb_tick.tick() => {
                let hb = ControlMessage::Heartbeat {
                    machine_id: machine_id.clone(),
                    timestamp_ms: now_unix_secs() * 1000,
                    cpu_usage_pct: 1,
                    ram_usage_mb: 14,
                };
                if ctrl_writer.send(&hb).await.is_err() {
                    warn!("Lost encrypted control connection to Teacher");
                    break;
                }
            }
            Some(done) = dist_done_rx.recv() => {
                info!(
                    "P2P Distribute complete: job={}, saved={}, relayed_to={}",
                    done.job_id,
                    done.saved_path.display(),
                    done.relayed_to_children
                );
                let _ = ctrl_writer.send(&ControlMessage::FileTransfer(
                    FileTransferControl::TransferComplete {
                        job_id: done.job_id,
                        machine_id: machine_id.clone(),
                        verified_ok: true,
                        error: None,
                    }
                )).await;
            }
            ctrl = ctrl_rx.recv() => {
                match ctrl {
                    Some(ControlMessage::AssignRelayTree(assign)) => {
                        info!(
                            "Relay Tree assigned: tier={}, children={}",
                            assign.tier,
                            assign.children_addrs.len()
                        );
                        relay_children = assign.children_addrs;
                    }
                    Some(ControlMessage::SetLockScreen { locked, message, failsafe_timeout_secs }) => {
                        info!("LockScreen={locked} (failsafe={failsafe_timeout_secs}s): {message}");
                    }
                    Some(ControlMessage::FileTransfer(FileTransferControl::CollectRequest {
                        job_id,
                        session_name,
                        source_dir,
                        allowed_extensions,
                        max_total_bytes,
                    })) => {
                        active_collect_session = session_name;
                        let collect_dir = PathBuf::from(&source_dir);
                        match scan_submission_directory(
                            &collect_dir,
                            &allowed_extensions,
                            max_total_bytes,
                            DEFAULT_CHUNK_SIZE,
                        ).await {
                            Ok(files) => {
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
                                        machine_id: machine_id.clone(),
                                        computer_name: machine_id.clone(),
                                        student_name: student_user,
                                        files,
                                    }
                                )).await;
                            }
                            Err(e) => warn!("Collect scan failed on {}: {e}", collect_dir.display()),
                        }
                    }
                    Some(ControlMessage::FileTransfer(FileTransferControl::UploadTicketGrant {
                        job_id,
                        ticket_id,
                        collect_addr,
                        file_index,
                        resume_from_chunk,
                    })) => {
                        if let Some(fpath) = cached_collect_files.get(file_index as usize).cloned() {
                            let session = active_collect_session.clone();
                            let mid = machine_id.clone();
                            let student_user = std::env::var("USERNAME")
                                .or_else(|_| std::env::var("USER"))
                                .unwrap_or_else(|_| "Student".to_string());
                            tokio::spawn(async move {
                                match upload_submission_file(
                                    collect_addr,
                                    &classroom_psk,
                                    job_id,
                                    ticket_id,
                                    &session,
                                    &mid,
                                    &mid,
                                    &student_user,
                                    file_index,
                                    &fpath,
                                    resume_from_chunk,
                                ).await {
                                    Ok(()) => info!("Uploaded submission {} (job={})", fpath.display(), job_id),
                                    Err(e) => warn!("Submission upload failed: {e}"),
                                }
                            });
                        }
                    }
                    Some(_) => {}
                    None => {
                        warn!("Encrypted control channel closed");
                        break;
                    }
                }
            }
            udp = media_sock.recv_from(&mut udp_buf) => {
                if let Ok((n, _src)) = udp {
                    for child in &relay_children {
                        let _ = media_sock.send_to(&udp_buf[..n], child).await;
                    }
                    if let Ok(pkt) = media_cipher.open_packet(&udp_buf[..n]) {
                        if let Ok(Some(frame)) = reassembler.push_shard(pkt) {
                            tracing::debug!(
                                "Authenticated & decoded broadcast frame_id={} ({:?}, {} bytes, fec={})",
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
