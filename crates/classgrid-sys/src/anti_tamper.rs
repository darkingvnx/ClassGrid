//! Strict Exam Anti-Tamper Ruleset & Windows Single-Instance Mutex Guard (C5).
//!
//! Blocks students from opening Windows administration utilities (`cmd`, `powershell`,
//! `regedit`, `taskmgr`, `msconfig`, `control`, `netsh`) during strict exam sessions
//! using embedded PE `OriginalFilename` matching (defeating `.exe` renaming!).

use classgrid_proto::control::{AppPolicy, AppRuleMatcher};

/// Built-in list of Windows system utilities commonly used by students to tamper with
/// static IP settings, network adapters, or running services during exams.
pub const ADMIN_TAMPER_TOOLS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "regedit.exe",
    "taskmgr.exe",
    "mmc.exe",
    "msconfig.exe",
    "control.exe",
    "netsh.exe",
    "wmic.exe",
];

/// Returns multi-factor `OriginalFilename` rules blocking admin tampering tools + USB/Temp staging.
pub fn strict_exam_anti_tamper_rules() -> Vec<AppRuleMatcher> {
    let mut rules: Vec<AppRuleMatcher> = ADMIN_TAMPER_TOOLS
        .iter()
        .map(|&name| AppRuleMatcher::OriginalFilename(name.to_string()))
        .collect();
    rules.push(AppRuleMatcher::BlockRemovableAndTemp);
    rules
}

/// Convenience helper merging a teacher's custom blacklist with strict anti-tamper rules.
pub fn build_strict_exam_blacklist(extra_rules: Vec<AppRuleMatcher>) -> AppPolicy {
    let mut rules = strict_exam_anti_tamper_rules();
    rules.extend(extra_rules);
    AppPolicy {
        whitelist_mode: false,
        rules,
    }
}

/// Process-wide Single-Instance Mutex preventing duplicate Agent instances from contending
/// on ports or doubling memory usage.
#[cfg(windows)]
pub struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    pub fn acquire(mutex_name: &str) -> Result<Self, String> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;

        let name_w: Vec<u16> = mutex_name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let handle = CreateMutexW(None, false, PCWSTR(name_w.as_ptr()))
                .map_err(|e| format!("CreateMutexW failed: {e}"))?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return Err(format!("instance already running ({mutex_name})"));
            }
            Ok(Self { handle })
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
pub struct SingleInstanceGuard {
    _name: String,
}

#[cfg(not(windows))]
impl SingleInstanceGuard {
    pub fn acquire(mutex_name: &str) -> Result<Self, String> {
        Ok(Self {
            _name: mutex_name.to_string(),
        })
    }
}
