#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;

use classgrid_classroom::persistence::default_vietnam_presets;
use classgrid_license::embedded_vendor_verifying_key;
use classgrid_proto::control::{AppPolicy, NetPolicy, SystemAction};
use classgrid_sys::dpapi_store::{default_secret_store_path, load_secret_config};
use classgrid_teacher::{TeacherCommand, TeacherConfig, TeacherController, TeacherEvent};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::RwLock;

struct AppState {
    controller: RwLock<Option<TeacherController>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebPolicyDto {
    block_all_internet: bool,
    mode: String,
    domains: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TelemetryDto {
    online_count: usize,
    total_count: usize,
    active_mode: String,
    relay_fanout_k: usize,
    nic_tx_mbps: f64,
    nic_rx_mbps: f64,
    avg_rtt_ms: u32,
    fec_recovered_packets: u32,
    active_relays: usize,
    abr_tier_label: String,
    exhibit_source_id: Option<String>,
    is_recording: bool,
    audio_broadcast_active: bool,
}

async fn get_ctrl(state: &State<'_, Arc<AppState>>) -> Result<TeacherController, String> {
    state
        .controller
        .read()
        .await
        .clone()
        .ok_or_else(|| "TeacherController chưa được khởi động (vui lòng kích hoạt License)".into())
}

#[tauri::command]
async fn get_telemetry(state: State<'_, Arc<AppState>>) -> Result<TelemetryDto, String> {
    let ctrl = get_ctrl(&state).await?;
    let snap = ctrl.telemetry().await;
    Ok(TelemetryDto {
        online_count: snap.online_count,
        total_count: snap.max_seats as usize,
        active_mode: if snap.relay_tier1_count > 0 {
            "relay_tree".into()
        } else {
            "idle".into()
        },
        relay_fanout_k: 5,
        nic_tx_mbps: 0.4,
        nic_rx_mbps: 1.2,
        avg_rtt_ms: 2,
        fec_recovered_packets: 0,
        active_relays: snap.relay_tier1_count,
        abr_tier_label: "5.0M / 30fps".into(),
        exhibit_source_id: None,
        is_recording: false,
        audio_broadcast_active: false,
    })
}

#[tauri::command]
async fn get_policy_presets() -> Result<serde_json::Value, String> {
    serde_json::to_value(default_vietnam_presets()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_lock_state(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    locked: bool,
    fail_safe_sec: Option<u32>,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::SetLockScreen {
        machine_ids,
        locked,
        message: "Màn hình đã khóa bởi Giáo viên".into(),
        failsafe_timeout_secs: fail_safe_sec.unwrap_or(300),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_web_policy(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    policy: WebPolicyDto,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::UpdateNetPolicy {
        machine_ids,
        policy: NetPolicy {
            block_all_internet: policy.block_all_internet,
            domain_whitelist_mode: policy.mode == "whitelist",
            domains: policy.domains,
        },
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_policy_preset(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    preset_id: String,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::ApplyPolicyPreset {
        machine_ids,
        preset_id,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_exam_hardware(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    block_usb_storage: bool,
    clear_clipboard: bool,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::SetExamHardware {
        machine_ids,
        block_usb_storage,
        clear_clipboard,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_audio_mute(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    muted: bool,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::SetAudioMute { machine_ids, muted })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn power_action(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    action: String,
    force: bool,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    let sys_action = match action.as_str() {
        "restart" => SystemAction::Restart {
            delay_secs: 5,
            force,
        },
        "logoff" => SystemAction::Logoff,
        _ => SystemAction::Shutdown {
            delay_secs: 5,
            force,
        },
    };
    ctrl.execute(TeacherCommand::ExecuteSystemAction {
        machine_ids,
        action: sys_action,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn distribute_file(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    local_path: String,
    target_dir: String,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::DistributeFileP2p {
        machine_ids,
        source_path: PathBuf::from(local_path),
        destination_dir: target_dir,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_message(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    message: String,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::ExecuteSystemAction {
        machine_ids,
        action: SystemAction::ShowMessage {
            title: "Thông báo từ Giáo viên".into(),
            body: message,
        },
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_app_policy(
    state: State<'_, Arc<AppState>>,
    machine_ids: Vec<String>,
    whitelist_mode: bool,
) -> Result<(), String> {
    let ctrl = get_ctrl(&state).await?;
    ctrl.execute(TeacherCommand::UpdateAppPolicy {
        machine_ids,
        policy: AppPolicy {
            whitelist_mode,
            rules: Vec::new(),
        },
    })
    .await
    .map_err(|e| e.to_string())
}

fn spawn_event_bridge(app: AppHandle, ctrl: TeacherController) {
    tauri::async_runtime::spawn(async move {
        let mut rx = ctrl.subscribe_events();
        while let Ok(ev) = rx.recv().await {
            if let TeacherEvent::Telemetry(snap) = ev {
                let dto = TelemetryDto {
                    online_count: snap.online_count,
                    total_count: snap.max_seats as usize,
                    active_mode: if snap.relay_tier1_count > 0 {
                        "relay_tree".into()
                    } else {
                        "idle".into()
                    },
                    relay_fanout_k: 5,
                    nic_tx_mbps: 0.4,
                    nic_rx_mbps: 1.2,
                    avg_rtt_ms: 2,
                    fec_recovered_packets: 0,
                    active_relays: snap.relay_tier1_count,
                    abr_tier_label: "5.0M / 30fps".into(),
                    exhibit_source_id: None,
                    is_recording: false,
                    audio_broadcast_active: false,
                };
                let _ = app.emit("classgrid://telemetry", dto);
            }
        }
    });
}

fn main() {
    tracing_subscriber::fmt::init();
    let state = Arc::new(AppState {
        controller: RwLock::new(None),
    });

    tauri::Builder::default()
        .manage(state.clone())
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let state_clone = state.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(Some(cfg)) = load_secret_config(&default_secret_store_path()) {
                    if let Some(license_token) = cfg.license_token {
                        let start_res = TeacherController::start(TeacherConfig {
                            bind_addr: "0.0.0.0:49200".parse().expect("valid bind addr"),
                            classroom_id: cfg.classroom_id,
                            classroom_passphrase: cfg.classroom_passphrase,
                            license_token,
                            vendor_public_key: embedded_vendor_verifying_key(),
                            submissions_dir: PathBuf::from(r"C:\ClassGrid_Submissions"),
                            data_store_path: PathBuf::from(r"C:\ProgramData\ClassGrid\lab_state.json"),
                            lan_broadcast_ip: Ipv4Addr::BROADCAST,
                            auto_broadcast_fps: None,
                        })
                        .await;
                        if let Ok(ctrl) = start_res {
                            *state_clone.controller.write().await = Some(ctrl.clone());
                            spawn_event_bridge(app_handle, ctrl);
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_telemetry,
            get_policy_presets,
            set_lock_state,
            apply_web_policy,
            apply_app_policy,
            apply_policy_preset,
            set_exam_hardware,
            set_audio_mute,
            power_action,
            distribute_file,
            send_message,
        ])
        .run(tauri::generate_context!())
        .expect("error running ClassGrid Teacher Console");
}
