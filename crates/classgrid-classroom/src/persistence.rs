//! Persistent Lab Store (Known WoL MAC Roster, Room Layout, Subject Policy Presets)
//! & Size-Bounded Rotating Audit Log (<= 10 MB cap) — Deep Freeze Safe (C4).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use classgrid_proto::control::{AppPolicy, AppRuleMatcher};
use serde::{Deserialize, Serialize};

use crate::engagement::RoomLayoutMap;

/// Persistent record of a known lab workstation so Teacher can send Wake-on-LAN
/// even when all 80 machines start powered off in the morning.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnownMachineRecord {
    pub machine_id: String,
    pub computer_name: String,
    pub mac_address: [u8; 6],
    pub last_ip: String,
    pub last_seen_unix: u64,
}

/// 1-click subject/exam policy preset saved on the Teacher PC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub block_all_internet: bool,
    pub domain_whitelist_mode: bool,
    pub domains: Vec<String>,
    pub app_policy: AppPolicy,
    pub block_usb_storage: bool,
    pub clear_clipboard: bool,
}

/// Built-in practical presets tailored for Vietnamese school computer labs.
pub fn default_classroom_presets() -> Vec<PolicyPreset> {
    vec![
        PolicyPreset {
            id: "normal_teaching".into(),
            name: "Dạy học bình thường".into(),
            description: "Mở Internet và ứng dụng bình thường, chỉ chặn các trang giải trí phổ biến.".into(),
            block_all_internet: false,
            domain_whitelist_mode: false,
            domains: vec!["*.tiktok.com".into(), "*.facebook.com".into()],
            app_policy: AppPolicy {
                whitelist_mode: false,
                rules: vec![],
            },
            block_usb_storage: false,
            clear_clipboard: false,
        },
        PolicyPreset {
            id: "exam_programming".into(),
            name: "Thi Lập trình (C++/Python)".into(),
            description: "Cắt toàn bộ Internet (giữ LAN), chỉ cho phép IDE lập trình, chặn USB lưu trữ & xóa Clipboard.".into(),
            block_all_internet: true,
            domain_whitelist_mode: false,
            domains: vec![],
            app_policy: AppPolicy {
                whitelist_mode: true,
                rules: vec![
                    AppRuleMatcher::OriginalFilename("Code.exe".into()),
                    AppRuleMatcher::OriginalFilename("codeblocks.exe".into()),
                    AppRuleMatcher::OriginalFilename("devcpp.exe".into()),
                    AppRuleMatcher::OriginalFilename("python.exe".into()),
                    AppRuleMatcher::BlockRemovableAndTemp,
                ],
            },
            block_usb_storage: true,
            clear_clipboard: true,
        },
        PolicyPreset {
            id: "exam_office_lms".into(),
            name: "Thi Trắc nghiệm LMS / Tin học VP".into(),
            description: "Chỉ cho phép truy cập trang thi LMS của trường, chặn USB & công cụ hệ thống.".into(),
            block_all_internet: false,
            domain_whitelist_mode: true,
            domains: vec!["*.edu.vn".into(), "lms.local".into()],
            app_policy: AppPolicy {
                whitelist_mode: false,
                rules: vec![
                    AppRuleMatcher::OriginalFilename("cmd.exe".into()),
                    AppRuleMatcher::OriginalFilename("powershell.exe".into()),
                    AppRuleMatcher::OriginalFilename("taskmgr.exe".into()),
                    AppRuleMatcher::BlockRemovableAndTemp,
                ],
            },
            block_usb_storage: true,
            clear_clipboard: true,
        },
    ]
}

/// Root persistent state stored atomically in `<data_dir>/lab_state.json`
/// (configurable to `D:\ClassGridData` or `ThawSpace` to survive Deep Freeze!).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LabPersistentStore {
    pub classroom_id: String,
    pub room_layout: Option<RoomLayoutMap>,
    pub known_machines: BTreeMap<String, KnownMachineRecord>,
    pub presets: Vec<PolicyPreset>,
}

impl LabPersistentStore {
    pub fn new(classroom_id: impl Into<String>) -> Self {
        Self {
            classroom_id: classroom_id.into(),
            room_layout: None,
            known_machines: BTreeMap::new(),
            presets: default_classroom_presets(),
        }
    }

    pub fn upsert_known_machine(&mut self, rec: KnownMachineRecord) {
        self.known_machines.insert(rec.machine_id.clone(), rec);
    }

    pub fn find_preset(&self, id: &str) -> Option<&PolicyPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// Saves state atomically (`write .tmp -> rename`) so sudden power cuts never corrupt config.
    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);

        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp_path, json)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    pub fn load_or_default(path: &Path, classroom_id: &str) -> std::io::Result<Self> {
        if !path.exists() {
            return Ok(Self::new(classroom_id));
        }
        let bytes = fs::read(path)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Size-bounded rotating audit log (`active` + `.1` backup strictly capped under `max_total_bytes`,
/// default 10 MB) so lab PCs with small SSDs or Deep Freeze RAM overlays never run out of disk space.
pub struct RotatingAuditLog {
    path: PathBuf,
    half_cap_bytes: u64,
}

impl RotatingAuditLog {
    /// Creates a rotating log bounded to `max_total_bytes` across active + 1 rotated backup.
    pub fn new(path: PathBuf, max_total_bytes: u64) -> Self {
        Self {
            path,
            half_cap_bytes: (max_total_bytes / 2).max(1024),
        }
    }

    pub fn append_line(&self, unix_ts: u64, category: &str, message: &str) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        let current_len = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        if current_len >= self.half_cap_bytes {
            let mut backup_os = self.path.as_os_str().to_os_string();
            backup_os.push(".1");
            let backup_path = PathBuf::from(backup_os);
            let _ = fs::remove_file(&backup_path);
            let _ = fs::rename(&self.path, &backup_path);
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "[{unix_ts}] [{category}] {message}")?;
        Ok(())
    }
}
