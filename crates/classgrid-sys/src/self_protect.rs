use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand::rngs::OsRng;
use thiserror::Error;

/// SDDL string granting access ONLY to `NT AUTHORITY\SYSTEM` (`SY`) for IPC Named Pipes
/// and protected Service/Process security descriptors.
pub const SYSTEM_ONLY_SDDL: &str = "D:(A;;GA;;;SY)";

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("password hashing failed: {0}")]
    Hash(String),
    #[error("invalid uninstall password")]
    InvalidPassword,
    #[error("OS security operation failed: {0}")]
    OsError(String),
}

/// Hashes an uninstall password using Argon2id with a random 128-bit salt.
/// Stored in protected `HKLM\SOFTWARE\ClassGrid\Security\UninstallHash`.
pub fn hash_uninstall_password(password: &str) -> Result<String, SecurityError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| SecurityError::Hash(e.to_string()))?;
    Ok(hash.to_string())
}

/// Verifies a candidate password entered in the MSI Custom Action / Uninstall dialog
/// against the stored Argon2id PHC string.
pub fn verify_uninstall_password(password: &str, stored_phc_hash: &str) -> Result<(), SecurityError> {
    let parsed =
        PasswordHash::new(stored_phc_hash).map_err(|e| SecurityError::Hash(e.to_string()))?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| SecurityError::InvalidPassword)
}

/// Applies DACL hardening on the current process on Windows so standard users
/// cannot terminate it via Task Manager (`PROCESS_TERMINATE` stripped).
#[cfg(windows)]
pub fn harden_current_process_dacl() -> Result<(), SecurityError> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetSecurityDescriptorDacl, SetKernelObjectSecurity, DACL_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let sddl_wide: Vec<u16> = SYSTEM_ONLY_SDDL
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut sd = PSECURITY_DESCRIPTOR::default();

    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_wide.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(|e| SecurityError::OsError(format!("SDDL convert failed: {e}")))?;

        let mut dacl_present = windows::Win32::Foundation::BOOL(0);
        let mut dacl_defaulted = windows::Win32::Foundation::BOOL(0);
        let mut p_dacl = std::ptr::null_mut();
        let res = GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut p_dacl, &mut dacl_defaulted)
            .and_then(|_| {
                SetKernelObjectSecurity(GetCurrentProcess(), DACL_SECURITY_INFORMATION, sd)
            });

        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(sd.0));
        res.map_err(|e| SecurityError::OsError(format!("SetKernelObjectSecurity failed: {e}")))?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn harden_current_process_dacl() -> Result<(), SecurityError> {
    Ok(())
}
