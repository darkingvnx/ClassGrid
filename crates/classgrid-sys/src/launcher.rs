//! Safe Remote URL & Application Launcher (F12: "Launch URL/App on All 80 PCs").
//! Validates URLs/paths to prevent command injection before invoking Win32 `ShellExecuteW`
//! inside the interactive User Session (`ClassGrid.SessionHost.exe`).

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LaunchError {
    #[error("empty launch target")]
    EmptyTarget,
    #[error("URL must start with https:// or http://")]
    InvalidUrlScheme,
    #[error("target contains forbidden control or shell-injection characters")]
    ForbiddenCharacters,
    #[error("OS launch failed: {0}")]
    OsFailed(String),
}

/// Validates a Teacher-provided URL or local application/document target.
pub fn validate_launch_target(target: &str, is_url: bool) -> Result<String, LaunchError> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(LaunchError::EmptyTarget);
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(LaunchError::ForbiddenCharacters);
    }
    if is_url {
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with("https://") && !lower.starts_with("http://") {
            return Err(LaunchError::InvalidUrlScheme);
        }
        if trimmed.contains(' ') || trimmed.contains('"') {
            return Err(LaunchError::ForbiddenCharacters);
        }
    } else {
        // Reject classic shell metacharacters in non-URL app/file targets
        const FORBIDDEN: &[char] = &['&', '|', ';', '`', '>', '<', '\n', '\r'];
        if trimmed.chars().any(|c| FORBIDDEN.contains(&c)) {
            return Err(LaunchError::ForbiddenCharacters);
        }
    }
    Ok(trimmed.to_string())
}

#[cfg(windows)]
pub fn launch_in_user_session(target: &str, is_url: bool) -> Result<(), LaunchError> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let clean = validate_launch_target(target, is_url)?;
    let verb_w: Vec<u16> = "open\0".encode_utf16().collect();
    let target_w: Vec<u16> = clean.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let inst = ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(target_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        // ShellExecuteW returns HINSTANCE > 32 on success
        if (inst.0 as usize) <= 32 {
            return Err(LaunchError::OsFailed(format!(
                "ShellExecuteW failed with code {}",
                inst.0 as usize
            )));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_in_user_session(target: &str, is_url: bool) -> Result<(), LaunchError> {
    let _ = validate_launch_target(target, is_url)?;
    Ok(())
}
