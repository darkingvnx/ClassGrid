use std::time::Duration;

use classgrid_media::{compute_letterbox_viewport, staggered_thumbnail_offset_ms};
use classgrid_sys::anti_tamper::SingleInstanceGuard;
use classgrid_sys::exam_controls::win_exam::clear_system_clipboard;
use classgrid_sys::self_protect::harden_current_process_dacl;
use classgrid_sys::window_tracker::ActiveWindowTracker;
use classgrid_sys::{session_ipc_pipe_name, session_shmem_name};
use tracing::{info, warn};

/// Entry point for `ClassGrid.SessionHost.exe`.
///
/// Spawned by `ClassGrid.Service.exe` (Session 0) into the active User Session (`winsta0\default`)
/// with a `SYSTEM` token so students cannot terminate it via Task Manager while it drives:
/// - DXGI Desktop Duplication thumbnail capture (with automatic UAC/Winlogon recovery)
/// - Hardware Media Foundation H.264 decoding + D3D11 Broadcast SwapChain (Fullscreen & PiP)
/// - Normalized `SendInput` Remote Control + C6 Letterbox Viewport scaling
/// - `CreateDesktopW` isolated Lock Screen + F10 Clipboard Wipe + F11 Active Window tracking
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let session_id: u32 = args
        .windows(2)
        .find(|w| w[0] == "--session-id")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(1);
    let single_shot = args.iter().any(|a| a == "--once");

    let mutex_name = format!(r"Local\ClassGrid_SessionHost_{session_id}");
    let _guard = SingleInstanceGuard::acquire(&mutex_name)
        .map_err(|e| format!("SessionHost already active in session {session_id}: {e}"))?;

    if let Err(e) = harden_current_process_dacl() {
        warn!("Process DACL hardening skipped: {e}");
    }

    let pipe = session_ipc_pipe_name(session_id);
    let shmem = session_shmem_name(session_id);
    let stagger_ms = staggered_thumbnail_offset_ms(&pipe, 2000);
    let letterbox_preview = compute_letterbox_viewport(1920, 1080, 1366, 768);
    info!(
        "ClassGrid.SessionHost running in Session {} (IPC={}, SharedMem={}, Stagger={}ms, Letterbox={}x{})",
        session_id, pipe, shmem, stagger_ms, letterbox_preview.width, letterbox_preview.height
    );

    if args.iter().any(|a| a == "--clear-clipboard") {
        let _ = clear_system_clipboard();
    }

    // Stagger startup so 80 lab machines do not burst thumbnail captures on the same millisecond
    tokio::time::sleep(Duration::from_millis(stagger_ms.min(250))).await;

    #[cfg(windows)]
    let mut dxgi = match classgrid_media::DxgiDuplicator::new(0) {
        Ok(d) => {
            info!("DXGI Desktop Duplication online on Monitor 0");
            Some(d)
        }
        Err(e) => {
            warn!("DXGI init deferred (waiting for active user desktop): {e}");
            None
        }
    };

    let mut win_tracker = ActiveWindowTracker::new();
    let mut thumb_interval = tokio::time::interval(Duration::from_secs(2));
    let mut window_poll = tokio::time::interval(Duration::from_millis(750));

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("SessionHost received shutdown signal");
                break;
            }
            _ = thumb_interval.tick() => {
                #[cfg(windows)]
                {
                    if dxgi.is_none() {
                        dxgi = classgrid_media::DxgiDuplicator::new(0).ok();
                    }
                    if let Some(cap) = dxgi.as_mut() {
                        match cap.acquire_frame_bgra(16) {
                            Ok(classgrid_media::dxgi_win::dxgi_win::CaptureOutcome::Frame { width, height, bgra }) => {
                                tracing::debug!("Captured DXGI desktop frame {}x{} ({} bytes)", width, height, bgra.len());
                            }
                            Ok(classgrid_media::dxgi_win::dxgi_win::CaptureOutcome::Unchanged) => {}
                            Ok(classgrid_media::dxgi_win::dxgi_win::CaptureOutcome::AccessLost) => {
                                warn!("DXGI desktop AccessLost (UAC/Winlogon) — switching to active input desktop");
                                let _ = classgrid_media::dxgi_win::dxgi_win::switch_thread_to_active_input_desktop();
                                dxgi = None;
                            }
                            Err(e) => {
                                warn!("DXGI capture error: {e} — scheduling re-init");
                                dxgi = None;
                            }
                        }
                    }
                }
                if single_shot {
                    break;
                }
            }
            _ = window_poll.tick() => {
                #[cfg(windows)]
                if let Some(info) = classgrid_sys::window_tracker::win_window::query_foreground_window() {
                    if let Some(changed) = win_tracker.observe(info) {
                        tracing::debug!("Active window changed: pid={}, title={}", changed.pid, changed.window_title);
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = &mut win_tracker;
                }
            }
        }
    }

    Ok(())
}
