//! Native Windows Installer (MSI) Custom Action DLL written in Rust.
//!
//! Exported entry point: `VerifyUninstallPassword(h_install: u32) -> u32`
//!
//! Behavior on `REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE`:
//! 1. Reads the `UNINSTALL_PWD` MSI property via `MsiGetPropertyW` (works in both UI and `/qn` GPO mode).
//! 2. Reads the Argon2id hash stored at `HKLM\SOFTWARE\ClassGrid\Security\UninstallHash`.
//! 3. Verifies the password using `classgrid_sys::self_protect::verify_uninstall_password`.
//! 4. If valid: calls `apply_service_dacl(true)` / signals `ClassGridService` to unlock for 60s
//!    and returns `ERROR_SUCCESS (0)` so Windows Installer cleanly stops & removes the agent.
//! 5. If invalid or empty: returns `ERROR_INSTALL_USEREXIT (1602)` so MSI aborts immediately.

use classgrid_sys::self_protect::verify_uninstall_password;

pub const MSI_ERROR_SUCCESS: u32 = 0;
pub const MSI_ERROR_INSTALL_USEREXIT: u32 = 1602;
pub const UNINSTALL_HASH_REG_SUBKEY: &str = r"SOFTWARE\ClassGrid\Security";
pub const UNINSTALL_HASH_REG_VALUE: &str = "UninstallHash";

/// Pure core authorization logic (cross-platform testable).
pub fn authorize_uninstall_attempt(candidate_password: &str, stored_argon2_hash: Option<&str>) -> u32 {
    match stored_argon2_hash {
        // If no uninstall password was configured by the lab admin, allow uninstall.
        None | Some("") => MSI_ERROR_SUCCESS,
        Some(hash) => {
            if candidate_password.is_empty() {
                return MSI_ERROR_INSTALL_USEREXIT;
            }
            if verify_uninstall_password(candidate_password, hash).is_ok() {
                MSI_ERROR_SUCCESS
            } else {
                MSI_ERROR_INSTALL_USEREXIT
            }
        }
    }
}

#[cfg(windows)]
mod win_msi {
    use super::{
        authorize_uninstall_attempt, MSI_ERROR_INSTALL_USEREXIT, MSI_ERROR_SUCCESS,
        UNINSTALL_HASH_REG_SUBKEY, UNINSTALL_HASH_REG_VALUE,
    };
    use classgrid_sys::service_scm::win_scm::apply_service_dacl;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_MORE_DATA;
    use windows::Win32::System::ApplicationInstallationAndServicing::{
        MsiGetPropertyW, MSIHANDLE,
    };
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    fn read_msi_property(h_install: MSIHANDLE, name: &str) -> String {
        let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut len = 0u32;
        unsafe {
            let first = MsiGetPropertyW(
                h_install,
                PCWSTR(name_w.as_ptr()),
                PWSTR::null(),
                Some(&mut len),
            );
            if first != ERROR_MORE_DATA.0 || len == 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let mut out_len = (buf.len() as u32) - 1;
            let second = MsiGetPropertyW(
                h_install,
                PCWSTR(name_w.as_ptr()),
                PWSTR(buf.as_mut_ptr()),
                Some(&mut out_len),
            );
            if second != 0 {
                return String::new();
            }
            String::from_utf16_lossy(&buf[..out_len as usize])
        }
    }

    fn read_stored_uninstall_hash() -> Option<String> {
        let subkey_w: Vec<u16> = UNINSTALL_HASH_REG_SUBKEY
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let val_w: Vec<u16> = UNINSTALL_HASH_REG_VALUE
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let mut bytes_needed = 0u32;
        unsafe {
            let st = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut bytes_needed),
            );
            if st.is_err() || bytes_needed < 2 {
                return None;
            }
            let mut buf = vec![0u16; (bytes_needed as usize).div_ceil(2)];
            let st2 = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes_needed),
            );
            if st2.is_err() {
                return None;
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        }
    }

    /// Windows Installer exported Custom Action entry point.
    #[no_mangle]
    pub extern "system" fn VerifyUninstallPassword(h_install: u32) -> u32 {
        let candidate = read_msi_property(MSIHANDLE(h_install), "UNINSTALL_PWD");
        let stored_hash = read_stored_uninstall_hash();
        let decision = authorize_uninstall_attempt(&candidate, stored_hash.as_deref());
        if decision == MSI_ERROR_SUCCESS {
            // Unlock ClassGridService DACL so Windows Installer can stop and remove it cleanly
            let _ = apply_service_dacl(true);
            MSI_ERROR_SUCCESS
        } else {
            MSI_ERROR_INSTALL_USEREXIT
        }
    }

    /// Windows Installer exported Custom Action called during authorized uninstall
    /// (`REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE`) to guarantee clean OS restoration:
    /// re-enables USBSTOR and reconciles any dirty C1 Rollback Journal before file removal.
    #[no_mangle]
    pub extern "system" fn CleanupDisruptivePoliciesOnUninstall(_h_install: u32) -> u32 {
        let _ = classgrid_sys::exam_controls::win_exam::set_usb_storage_blocked(false);
        let journal = std::path::Path::new(r"C:\ProgramData\ClassGrid\rollback_journal.json");
        let _ = classgrid_sys::rollback::reconcile_dirty_journal(journal);
        MSI_ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use classgrid_sys::self_protect::hash_uninstall_password;

    #[test]
    fn uninstall_guard_blocks_wrong_or_empty_password_and_allows_correct_one() {
        let stored = hash_uninstall_password("ClassGrid#Admin2026").unwrap();

        assert_eq!(
            authorize_uninstall_attempt("", Some(&stored)),
            MSI_ERROR_INSTALL_USEREXIT
        );
        assert_eq!(
            authorize_uninstall_attempt("student123", Some(&stored)),
            MSI_ERROR_INSTALL_USEREXIT
        );
        assert_eq!(
            authorize_uninstall_attempt("ClassGrid#Admin2026", Some(&stored)),
            MSI_ERROR_SUCCESS
        );
        // Unprotected dev install allows uninstall
        assert_eq!(authorize_uninstall_attempt("", None), MSI_ERROR_SUCCESS);
    }
}
