use classgrid_sys::self_protect::harden_current_process_dacl;
use classgrid_sys::{session_ipc_pipe_name, session_shmem_name};
use tracing::{info, warn};

/// Entry point for `ClassGrid.SessionHost.exe`.
/// Spawned by `ClassGrid.Service.exe` (Session 0) into the active User Session (`winsta0\default`)
/// with a `SYSTEM` token so students cannot kill it while it accesses GPU DXGI capture,
/// D3D11 Broadcast SwapChain rendering, `SendInput`, and `CreateDesktopW` Lock Screen.
fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    if let Err(e) = harden_current_process_dacl() {
        warn!("Process DACL hardening skipped: {e}");
    }

    let args: Vec<String> = std::env::args().collect();
    let session_id: u32 = args
        .windows(2)
        .find(|w| w[0] == "--session-id")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(1);

    let pipe = session_ipc_pipe_name(session_id);
    let shmem = session_shmem_name(session_id);
    let stagger_ms = classgrid_media::staggered_thumbnail_offset_ms(&pipe, 2000);
    info!(
        "ClassGrid.SessionHost started for Windows Session {} (IPC={}, SharedMem={}, ThumbStagger={}ms)",
        session_id, pipe, shmem, stagger_ms
    );

    #[cfg(windows)]
    match classgrid_media::DxgiDuplicator::new(0) {
        Ok(_) => info!("DXGI Desktop Duplication initialized on Monitor 0"),
        Err(e) => warn!("DXGI initialization deferred (waiting for interactive desktop): {e}"),
    }
}
