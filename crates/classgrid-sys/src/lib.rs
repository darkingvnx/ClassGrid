pub mod policy_eval;
pub mod power_wol;
pub mod self_protect;
pub mod win_native;

/// IPC named pipe name convention for Session 0 <-> User Session communication.
pub fn session_ipc_pipe_name(session_id: u32) -> String {
    format!(r"\\.\pipe\ClassGrid_IPC_{session_id}")
}

/// Shared memory ring buffer name convention for zero-copy frame exchange.
pub fn session_shmem_name(session_id: u32) -> String {
    format!(r"Global\ClassGrid_MediaRing_{session_id}")
}

#[cfg(test)]
mod tests {
    use classgrid_proto::control::{AppPolicy, AppRuleMatcher};

    use crate::policy_eval::{evaluate_app_policy, evaluate_domain_policy, ProcessFingerprint};
    use crate::power_wol::build_wol_magic_packet;
    use crate::self_protect::{hash_uninstall_password, verify_uninstall_password};

    #[test]
    fn argon2id_uninstall_password_verification() {
        let hash = hash_uninstall_password("LabAdmin#2026!").unwrap();
        assert!(verify_uninstall_password("LabAdmin#2026!", &hash).is_ok());
        assert!(verify_uninstall_password("wrong_pwd", &hash).is_err());
    }

    #[test]
    fn wol_magic_packet_layout_is_rfc_compliant() {
        let mac = [0xDE, 0xAD, 0xBE, 0xEF, 0x12, 0x34];
        let pkt = build_wol_magic_packet(mac);
        assert_eq!(pkt.len(), 102);
        assert_eq!(&pkt[0..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&pkt[6 + i * 6..12 + i * 6], &mac);
        }
    }

    #[test]
    fn app_blocker_catches_renamed_chrome_exe() {
        let policy = AppPolicy {
            whitelist_mode: false,
            rules: vec![
                AppRuleMatcher::OriginalFilename("chrome.exe".into()),
                AppRuleMatcher::SignerOrganization("Riot Games, Inc.".into()),
            ],
        };

        // Student copies chrome.exe and renames it to notepad.exe!
        let renamed_chrome = ProcessFingerprint {
            pid: 4120,
            exe_path: r"C:\Users\Student\Desktop\notepad.exe".into(),
            original_filename: Some("chrome.exe".into()),
            signer_org: Some("Google LLC".into()),
            sha256_hex: "deadbeef".into(),
            is_removable_or_temp: false,
        };
        assert!(!evaluate_app_policy(&policy, &renamed_chrome));

        // Genuine notepad.exe passes
        let genuine_notepad = ProcessFingerprint {
            pid: 4121,
            exe_path: r"C:\Windows\System32\notepad.exe".into(),
            original_filename: Some("NOTEPAD.EXE".into()),
            signer_org: Some("Microsoft Windows".into()),
            sha256_hex: "cafebabe".into(),
            is_removable_or_temp: false,
        };
        assert!(evaluate_app_policy(&policy, &genuine_notepad));
    }

    #[test]
    fn domain_policy_handles_wildcards_in_both_modes() {
        let rules = vec!["*.youtube.com".into(), "facebook.com".into()];
        // Blacklist mode
        assert!(!evaluate_domain_policy("www.youtube.com", false, &rules));
        assert!(!evaluate_domain_policy("m.facebook.com.", false, &rules));
        assert!(evaluate_domain_policy("docs.rust-lang.org", false, &rules));
        // Whitelist mode
        assert!(evaluate_domain_policy("youtube.com", true, &rules));
        assert!(!evaluate_domain_policy("tiktok.com", true, &rules));
    }
}
