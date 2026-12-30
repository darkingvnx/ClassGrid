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

use classgrid_sys::dpapi_store::StudentDeployProfile;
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

/// Pure helper used by `LoadDeployConfigOnInstall`: looks for `classgrid-deploy.cfg`
/// next to the `.msi` file path (`OriginalDatabase`) and parses it if present.
pub fn find_deploy_profile_next_to_msi(msi_path: &str) -> Option<StudentDeployProfile> {
    let dir = std::path::Path::new(msi_path).parent()?;
    StudentDeployProfile::load_from_dir(dir).ok().flatten()
}

#[cfg(windows)]
mod win_msi {
    use super::{
        authorize_uninstall_attempt, find_deploy_profile_next_to_msi, MSI_ERROR_INSTALL_USEREXIT,
        MSI_ERROR_SUCCESS, UNINSTALL_HASH_REG_SUBKEY, UNINSTALL_HASH_REG_VALUE,
    };
    use classgrid_sys::dpapi_store::{default_secret_store_path, StudentDeployProfile};
    use classgrid_sys::service_scm::win_scm::apply_service_dacl;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_MORE_DATA;
    use windows::Win32::System::ApplicationInstallationAndServicing::{
        MsiGetPropertyW, MsiSetPropertyW, MSIHANDLE,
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

    fn set_msi_property(h_install: MSIHANDLE, name: &str, value: &str) {
        let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let val_w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = MsiSetPropertyW(
                h_install,
                PCWSTR(name_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
            );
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

    /// Immediate Custom Action (runs during fresh install):
    /// Reads `classgrid-deploy.cfg` located next to `ClassGridStudent_1.0.0_x64.msi`
    /// (exported with 1 click from Teacher Console) and populates `TEACHER_IP`, `CLASSROOM_ID`,
    /// `UNINSTALL_HASH`, plus passes the JSON profile to `SealDeploySecretsOnInstall`.
    #[no_mangle]
    pub extern "system" fn LoadDeployConfigOnInstall(h_install: u32) -> u32 {
        let handle = MSIHANDLE(h_install);
        let msi_db = read_msi_property(handle, "OriginalDatabase");
        if let Some(profile) = find_deploy_profile_next_to_msi(&msi_db) {
            let cur_teacher = read_msi_property(handle, "TEACHER_IP");
            if cur_teacher.is_empty() || cur_teacher.eq_ignore_ascii_case("auto") {
                set_msi_property(handle, "TEACHER_IP", &profile.teacher_ip);
            }
            let cur_room = read_msi_property(handle, "CLASSROOM_ID");
            if cur_room.is_empty() || cur_room == "LAB-01" {
                set_msi_property(handle, "CLASSROOM_ID", &profile.classroom_id);
            }
            let cur_hash = read_msi_property(handle, "UNINSTALL_HASH");
            if cur_hash.is_empty() {
                if let Some(ref hash) = profile.uninstall_argon2_hash {
                    set_msi_property(handle, "UNINSTALL_HASH", hash);
                }
            }
            if let Ok(json) = profile.to_json_pretty() {
                set_msi_property(handle, "SealDeploySecretsOnInstall", &json);
            }
        }
        MSI_ERROR_SUCCESS
    }

    /// Deferred Elevated (`Impersonate="no"`) Custom Action (runs BEFORE `StartServices`):
    /// Seals `CustomActionData` (the `StudentDeployProfile` JSON) directly into
    /// `C:\ProgramData\ClassGrid\secrets.dpapi` via Windows DPAPI so `ClassGridService`
    /// boots fully encrypted with zero PowerShell commands.
    #[no_mangle]
    pub extern "system" fn SealDeploySecretsOnInstall(h_install: u32) -> u32 {
        let payload = read_msi_property(MSIHANDLE(h_install), "CustomActionData");
        if !payload.trim().is_empty() {
            if let Ok(profile) = StudentDeployProfile::from_json_str(&payload) {
                let _ = profile.seal_to_dpapi(&default_secret_store_path());
            }
        }
        MSI_ERROR_SUCCESS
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
    use classgrid_sys::dpapi_store::DEPLOY_CONFIG_FILENAME;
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

    #[test]
    fn loads_deploy_config_sitting_next_to_msi() {
        let dir = std::env::temp_dir().join(format!("cg_msi_cfg_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let profile = StudentDeployProfile {
            version: 1,
            classroom_id: "LAB-09".into(),
            teacher_ip: "10.0.0.5:49200".into(),
            classroom_passphrase: "StrongKey#2026!".into(),
            uninstall_argon2_hash: Some("$argon2id$v=19$m=19456,t=2,p=1$s$h".into()),
            created_at_unix: 1_760_000_001,
        };
        std::fs::write(
            dir.join(DEPLOY_CONFIG_FILENAME),
            profile.to_json_pretty().unwrap(),
        )
        .unwrap();
        let fake_msi = dir.join("ClassGridStudent_1.0.0_x64.msi");
        let found = find_deploy_profile_next_to_msi(fake_msi.to_str().unwrap())
            .expect("must detect classgrid-deploy.cfg next to MSI");
        assert_eq!(found.classroom_id, "LAB-09");
        assert_eq!(found.teacher_ip, "10.0.0.5:49200");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
