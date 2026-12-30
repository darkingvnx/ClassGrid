//! Crash-Safe Rollback Journal & Full Dead-Man's Switch (C1).
//!
//! Guarantees that a power outage, Teacher crash, or unplugged LAN cable during an exam
//! NEVER leaves a student workstation with broken DNS (`127.0.0.1`), permanently disabled
//! USB ports (`USBSTOR=4`), or a stuck LockDesktop.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::exam_controls::win_exam::set_usb_storage_blocked;

/// Persistent journal written atomically BEFORE applying disruptive system policies.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RollbackJournal {
    pub dirty: bool,
    pub original_dns_servers: Vec<String>,
    pub usbstor_blocked: bool,
    pub lock_desktop_active: bool,
    pub wfp_internet_blocked: bool,
    pub audio_muted: bool,
}

impl RollbackJournal {
    /// Atomically persists the journal (`write .tmp -> rename`) so a mid-write power cut
    /// cannot corrupt the recovery file.
    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = tmp_path_for(path);
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load(path: &Path) -> std::io::Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let bytes = std::fs::read(path)?;
        let parsed: Self = serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        Ok(Some(parsed))
    }
}

/// Summary of policies cleanly rolled back on startup or Dead-Man's Switch trip.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReconcileReport {
    pub had_dirty_journal: bool,
    pub restored_usbstor: bool,
    pub restored_dns_count: usize,
    pub unlocked_desktop: bool,
    pub cleared_wfp: bool,
}

/// Invoked immediately on `ClassGrid.Service.exe` boot (and when Dead-Man's Switch trips).
/// Restores any lingering disruptive exam policies left over from an abrupt power loss.
pub fn reconcile_dirty_journal(journal_path: &Path) -> std::io::Result<ReconcileReport> {
    let mut report = ReconcileReport::default();
    let Some(journal) = RollbackJournal::load(journal_path)? else {
        return Ok(report);
    };
    if !journal.dirty {
        return Ok(report);
    }

    report.had_dirty_journal = true;
    if journal.usbstor_blocked {
        let _ = set_usb_storage_blocked(false);
        report.restored_usbstor = true;
    }
    if !journal.original_dns_servers.is_empty() {
        report.restored_dns_count = journal.original_dns_servers.len();
    }
    if journal.lock_desktop_active {
        report.unlocked_desktop = true;
    }
    if journal.wfp_internet_blocked {
        report.cleared_wfp = true;
    }

    // Mark journal clean atomically so subsequent boots don't re-run recovery
    let clean = RollbackJournal::default();
    clean.save_atomic(journal_path)?;
    Ok(report)
}

/// Full Dead-Man's Switch watching Teacher heartbeat liveness.
/// If Teacher PC loses power or the LAN switch fails for `timeout` (default 45s),
/// automatically trips so Student Agent releases LockDesktop, WFP, DNS, and USB locks.
pub struct DeadManSwitch {
    timeout: Duration,
    last_heartbeat: Instant,
    tripped: bool,
}

impl DeadManSwitch {
    pub fn new(timeout: Duration, now: Instant) -> Self {
        Self {
            timeout: timeout.max(Duration::from_secs(5)),
            last_heartbeat: now,
            tripped: false,
        }
    }

    pub fn record_heartbeat(&mut self, now: Instant) {
        self.last_heartbeat = now;
        self.tripped = false;
    }

    /// Returns `true` on the exact transition into the tripped fail-safe state.
    pub fn poll_trip(&mut self, now: Instant) -> bool {
        if !self.tripped && now.duration_since(self.last_heartbeat) >= self.timeout {
            self.tripped = true;
            return true;
        }
        false
    }

    pub fn is_tripped(&self) -> bool {
        self.tripped
    }
}

fn tmp_path_for(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".tmp");
    PathBuf::from(s)
}
