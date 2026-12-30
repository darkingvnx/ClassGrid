use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use classgrid_license::decode_key_bytes;
use classgrid_teacher::{TeacherCommand, TeacherConfig, TeacherController, TeacherEvent};
use ed25519_dalek::VerifyingKey;
use tracing::{info, warn};

/// Thin CLI runner wrapping `classgrid_teacher::TeacherController` (C7).
/// Used for headless classroom testing & 80-client stress benchmarking;
/// the upcoming Tauri v2 Commercial UI invokes the exact same `TeacherController` directly.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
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
    let classroom_id = flag_value(&args, "--classroom-id").unwrap_or("LAB-01");
    let submissions_dir = PathBuf::from(
        flag_value(&args, "--submissions-dir").unwrap_or("./ClassGrid_Submissions"),
    );
    let data_store_path = PathBuf::from(
        flag_value(&args, "--data-store").unwrap_or("./ClassGrid_Data/lab_state.json"),
    );
    let distribute_file_opt = flag_value(&args, "--distribute-file").map(PathBuf::from);
    let auto_broadcast = args.iter().any(|a| a == "--auto-broadcast");
    let broadcast_fps: u64 = flag_value(&args, "--fps")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    let pub_raw = std::fs::read_to_string(pubkey_path)?;
    let pub_bytes = decode_key_bytes(&pub_raw)?;
    let vendor_public_key = VerifyingKey::from_bytes(&pub_bytes)?;
    let license_token = std::fs::read_to_string(license_path)?.trim().to_string();

    let controller = TeacherController::start(TeacherConfig {
        bind_addr,
        classroom_id: classroom_id.to_string(),
        classroom_passphrase: classroom_pass.to_string(),
        license_token,
        vendor_public_key,
        submissions_dir,
        data_store_path,
        lan_broadcast_ip: Ipv4Addr::BROADCAST,
        auto_broadcast_fps: if auto_broadcast {
            Some(broadcast_fps)
        } else {
            None
        },
    })
    .await?;

    let tel = controller.telemetry().await;
    info!(
        "ClassGrid Teacher Controller online at {} (org='{}', seats=0/{}, perpetual={}, crypto=Noise_XXpsk3+AEAD)",
        controller.control_addr(),
        tel.org_name,
        tel.max_seats,
        tel.perpetual_license
    );

    if let Some(src_file) = distribute_file_opt {
        let ctrl_c = controller.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if let Err(e) = ctrl_c
                .execute(TeacherCommand::DistributeFileP2p {
                    machine_ids: vec![],
                    source_path: src_file,
                    destination_dir: "Teacher_Materials".into(),
                })
                .await
            {
                warn!("P2P Distribute failed: {e}");
            }
        });
    }

    let mut ev_rx = controller.subscribe_events();
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Shutting down ClassGrid Teacher Controller");
                break;
            }
            ev = ev_rx.recv() => {
                match ev {
                    Ok(TeacherEvent::Telemetry(t)) => {
                        info!(
                            "[Teacher Telemetry] Seats={}/{}, RelayTier1={}, TreeDepth={}, Thumbnails={}, Collected={}, Hands={}",
                            t.online_count,
                            t.max_seats,
                            t.relay_tier1_count,
                            t.relay_tree_depth,
                            t.thumbnails_received,
                            t.collected_files,
                            t.pending_hands
                        );
                    }
                    Ok(TeacherEvent::DistributeCompleted { job_id, total_peers, sha256_hex }) => {
                        info!("P2P Distribute job={job_id} complete: {total_peers} peers verified (sha256={})", &sha256_hex[..16]);
                    }
                    Ok(_) => {}
                    Err(_) => break,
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
