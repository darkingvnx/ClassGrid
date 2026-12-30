//! Active Foreground Window Tracker & Exam Focus Guard (F11).
//! Reports only when a student actually switches windows (0% idle network/CPU overhead).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundWindowInfo {
    pub pid: u32,
    pub window_title: String,
}

/// Tracks changes in foreground window so `SessionHost` emits `ActiveWindowChanged`
/// strictly on transitions (never spamming the Teacher console on static screens).
#[derive(Debug, Default)]
pub struct ActiveWindowTracker {
    last_seen: Option<ForegroundWindowInfo>,
}

impl ActiveWindowTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates with the latest sampled foreground window. Returns `Some(info)` ONLY if changed.
    pub fn observe(&mut self, current: ForegroundWindowInfo) -> Option<ForegroundWindowInfo> {
        if self.last_seen.as_ref() == Some(&current) {
            return None;
        }
        self.last_seen = Some(current.clone());
        Some(current)
    }

    /// Checks whether the student's active window title matches any allowed exam keyword
    /// (e.g., `["Code::Blocks", "Visual Studio Code", "ClassGrid Exam"]`).
    pub fn is_window_allowed_for_exam(title: &str, allowed_keywords: &[String]) -> bool {
        if allowed_keywords.is_empty() {
            return true;
        }
        let lower = title.to_ascii_lowercase();
        allowed_keywords
            .iter()
            .any(|kw| lower.contains(&kw.to_ascii_lowercase()))
    }
}

#[cfg(windows)]
pub mod win_window {
    use super::ForegroundWindowInfo;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    /// Queries the active foreground window's PID and title inside `ClassGrid.SessionHost.exe`.
    pub fn query_foreground_window() -> Option<ForegroundWindowInfo> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, &mut buf);
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            Some(ForegroundWindowInfo {
                pid,
                window_title: title,
            })
        }
    }
}
