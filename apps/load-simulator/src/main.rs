use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use classgrid_license::{decode_key_bytes, now_unix_secs, verify_seat_lease_student_side};
use classgrid_media::staggered_thumbnail_offset_ms;
use classgrid_net::multicast_fec::FecFrameReassembler;
use classgrid_net::secure_transport::{
    connect_noise_client, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{ControlMessage, StudentCapabilities};
use ed25519_dalek::VerifyingKey;
use rand::Rng;
use tokio::net::{TcpStream, UdpSocket};

#[derive(Default)]
struct SimMetrics {
    connected_ok: AtomicU64,
    license_verified_ok: AtomicU64,
    rejected_seats: AtomicU64,
    thumbnails_sent: AtomicU64,
    shards_received: AtomicU64,
    shards_simulated_dropped: AtomicU64,
    shards_relayed: AtomicU64,
    shards_aead_verified: AtomicU64,
    frames_decoded_ok: AtomicU64,
    frames_fec_recovered: AtomicU64,
    frames_black_dropped: AtomicU64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let teacher_addr: SocketAddr = flag_value(&args, "--teacher")
        .unwrap_or("127.0.0.1:49200")
        .parse()?;
    let count: usize = flag_value(&args, "--count")
        .and_then(|s| s.parse().ok())
        .unwrap_or(80);
    let drop_rate: f64 = flag_value(&args, "--drop-rate")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.05);
    let duration_secs: u64 = flag_value(&args, "--duration-secs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let classroom_pass = flag_value(&args, "--classroom-key").unwrap_or("ClassGrid-Default-Room");
    let pubkey_path = flag_value(&args, "--pubkey").expect("missing --pubkey <vendor.pub>");

    let pub_raw = std::fs::read_to_string(pubkey_path)?;
    let pub_bytes = decode_key_bytes(&pub_raw)?;
    let vendor_vk = Arc::new(VerifyingKey::from_bytes(&pub_bytes)?);
    let classroom_psk = Arc::new(derive_classroom_psk(classroom_pass));
    let media_cipher = Arc::new(MediaShardCipher::new(&derive_media_session_key(
        classroom_pass,
        1,
    )));

    println!(
        "Launching ClassGrid Encrypted Load Simulator: clients={count}, teacher={teacher_addr}, crypto=Noise_XXpsk3+ChaCha20Poly1305, simulated_udp_drop={:.1}%, duration={duration_secs}s",
        drop_rate * 100.0
    );

    let metrics = Arc::new(SimMetrics::default());
    let mut handles = Vec::with_capacity(count);
    let stop_at = tokio::time::Instant::now() + Duration::from_secs(duration_secs);

    for idx in 1..=count {
        let metrics_c = metrics.clone();
        let vk_c = vendor_vk.clone();
        let psk_c = classroom_psk.clone();
        let cipher_c = media_cipher.clone();
        let handle = tokio::spawn(async move {
            let _ = run_virtual_student(
                idx,
                teacher_addr,
                vk_c,
                psk_c,
                cipher_c,
                drop_rate,
                stop_at,
                metrics_c,
            )
            .await;
        });
        handles.push(handle);
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    for h in handles {
        let _ = h.await;
    }

    let rss_mb = read_linux_rss_mb().unwrap_or(0.0);
    let ok = metrics.frames_decoded_ok.load(Ordering::Relaxed);
    let fec = metrics.frames_fec_recovered.load(Ordering::Relaxed);
    let black = metrics.frames_black_dropped.load(Ordering::Relaxed);

    println!("\n========== CLASSGRID {count}-CLIENT ENCRYPTED STRESS TEST REPORT ==========");
    println!("  Seats Connected (Noise_XXpsk3): {}", metrics.connected_ok.load(Ordering::Relaxed));
    println!("  Dual-Side Ed25519 Verified    : {}", metrics.license_verified_ok.load(Ordering::Relaxed));
    println!("  Rejected (Over Seat Limit)    : {}", metrics.rejected_seats.load(Ordering::Relaxed));
    println!("  Encrypted Thumbnails Sent     : {}", metrics.thumbnails_sent.load(Ordering::Relaxed));
    println!("  UDP Shards Received           : {}", metrics.shards_received.load(Ordering::Relaxed));
    println!("  UDP Shards AEAD Authenticated : {}", metrics.shards_aead_verified.load(Ordering::Relaxed));
    println!("  UDP Shards Relayed (Zero-Dec) : {}", metrics.shards_relayed.load(Ordering::Relaxed));
    println!("  Simulated Dropped Shards      : {}", metrics.shards_simulated_dropped.load(Ordering::Relaxed));
    println!("  Broadcast Frames Decoded OK   : {ok}");
    println!("  Frames Recovered via FEC      : {fec}");
    println!("  Unrecoverable Black Frames    : {black}");
    if rss_mb > 0.0 {
        println!(
            "  Simulator Total RSS RAM       : {:.2} MB ({:.2} MB avg per virtual client)",
            rss_mb,
            rss_mb / (count as f64)
        );
    }
    println!("=========================================================================");

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_virtual_student(
    idx: usize,
    teacher_addr: SocketAddr,
    vendor_vk: Arc<VerifyingKey>,
    classroom_psk: Arc<[u8; 32]>,
    media_cipher: Arc<MediaShardCipher>,
    drop_rate: f64,
    stop_at: tokio::time::Instant,
    metrics: Arc<SimMetrics>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let machine_id = format!("LAB01-PC{:03}", idx);
    let media_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let media_port = media_sock.local_addr()?.port();

    let tcp = TcpStream::connect(teacher_addr).await?;
    let (mut tcp_reader, mut tcp_writer) = connect_noise_client(tcp, &classroom_psk).await?;

    let reg = ControlMessage::Register {
        machine_id: machine_id.clone(),
        capabilities: StudentCapabilities {
            computer_name: machine_id.clone(),
            os_version: "Windows 11 Lab".into(),
            mac_address: [0x02, 0x00, 0x43, 0x47, (idx >> 8) as u8, (idx & 0xFF) as u8],
            nic_speed_mbps: if idx <= 15 { 1000 } else { 100 },
            cpu_cores: if idx <= 15 { 8 } else { 4 },
            ram_total_mb: 8192,
            has_hw_h264_decode: true,
            udp_media_port: media_port,
            file_p2p_port: 0,
        },
    };
    tcp_writer.send(&reg).await?;

    let ack: ControlMessage = tcp_reader.recv().await?;
    match ack {
        ControlMessage::RegisterAck {
            accepted: true,
            seat_lease: Some(lease),
            ..
        } => {
            metrics.connected_ok.fetch_add(1, Ordering::Relaxed);
            if verify_seat_lease_student_side(
                &lease.vendor_license_token,
                &vendor_vk,
                lease.seat_index,
                now_unix_secs(),
            )
            .is_ok()
            {
                metrics.license_verified_ok.fetch_add(1, Ordering::Relaxed);
            }
        }
        _ => {
            metrics.rejected_seats.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
    }

    // Dedicated cancel-safe control reader task (prevents UDP select branch from cancelling mid-frame)
    let (ctrl_tx, mut ctrl_rx) = tokio::sync::mpsc::channel::<ControlMessage>(64);
    let reader_task = tokio::spawn(async move {
        while let Ok(msg) = tcp_reader.recv::<ControlMessage>().await {
            if ctrl_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    let mut relay_children: Vec<SocketAddr> = Vec::new();
    let mut reassembler = FecFrameReassembler::new(16);
    let mut udp_buf = vec![0u8; 2048];
    let sample_thumb = vec![0x57u8; 5_500];

    let phase_ms = staggered_thumbnail_offset_ms(&machine_id, 2000);
    let mut thumb_tick = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_millis(phase_ms),
        Duration::from_millis(2000),
    );
    let mut thumb_seq = 0u32;

    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(stop_at) => {
                let stale = reassembler.expire_stale(Duration::from_millis(400));
                if stale > 0 {
                    metrics.frames_black_dropped.fetch_add(stale as u64, Ordering::Relaxed);
                }
                break;
            }
            _ = thumb_tick.tick() => {
                thumb_seq += 1;
                let msg = ControlMessage::ThumbnailFrame {
                    machine_id: machine_id.clone(),
                    frame_seq: thumb_seq,
                    width: 320,
                    height: 180,
                    xxhash64: thumb_seq as u64,
                    payload: sample_thumb.clone(),
                };
                if tcp_writer.send(&msg).await.is_ok() {
                    metrics.thumbnails_sent.fetch_add(1, Ordering::Relaxed);
                }
            }
            ctrl = ctrl_rx.recv() => {
                match ctrl {
                    Some(ControlMessage::AssignRelayTree(assign)) => {
                        relay_children = assign.children_addrs;
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            udp = media_sock.recv_from(&mut udp_buf) => {
                if let Ok((n, _)) = udp {
                    metrics.shards_received.fetch_add(1, Ordering::Relaxed);

                    // Relay encrypted UDP bytes directly to downstream tree children (zero decryption cost!)
                    for child in &relay_children {
                        if media_sock.send_to(&udp_buf[..n], child).await.is_ok() {
                            metrics.shards_relayed.fetch_add(1, Ordering::Relaxed);
                        }
                    }

                    let should_drop = drop_rate > 0.0 && rand::thread_rng().gen_bool(drop_rate.clamp(0.0, 1.0));
                    if should_drop {
                        metrics.shards_simulated_dropped.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }

                    if let Ok(pkt) = media_cipher.open_packet(&udp_buf[..n]) {
                        metrics.shards_aead_verified.fetch_add(1, Ordering::Relaxed);
                        let prev_dropped = reassembler.total_frames_dropped;
                        if let Ok(Some(frame)) = reassembler.push_shard(pkt) {
                            metrics.frames_decoded_ok.fetch_add(1, Ordering::Relaxed);
                            if frame.used_fec_recovery {
                                metrics.frames_fec_recovered.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        if reassembler.total_frames_dropped > prev_dropped {
                            metrics.frames_black_dropped.fetch_add(
                                reassembler.total_frames_dropped - prev_dropped,
                                Ordering::Relaxed,
                            );
                        }
                    }
                }
            }
        }
    }

    reader_task.abort();
    Ok(())
}

fn read_linux_rss_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: f64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}
