pub mod anti_tamper;
pub mod app_blocker;
pub mod dns_filter;
pub mod dpapi_store;
pub mod exam_controls;
pub mod ipc_ring;
pub mod launcher;
pub mod policy_eval;
pub mod power_wol;
pub mod rollback;
pub mod self_protect;
pub mod service_scm;
pub mod wfp_rules;
pub mod win_native;
pub mod window_tracker;

use serde::{Deserialize, Serialize};

/// Commands sent from `ClassGrid.Service.exe` (Session 0 SYSTEM) to `ClassGrid.SessionHost.exe`
/// (User Session) over the `SYSTEM`-only Named Pipe (`\\.\pipe\ClassGrid_IPC_<session>`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SessionIpcCommand {
    SetLockScreen {
        locked: bool,
        message: String,
        failsafe_timeout_secs: u32,
    },
    SetBroadcastMode {
        active: bool,
        fullscreen: bool,
    },
    ClearClipboard,
    InjectPointer {
        x_norm: f32,
        y_norm: f32,
        button_mask: u8,
        wheel_delta: i16,
    },
    InjectKey {
        vk_code: u16,
        scan_code: u16,
        key_up: bool,
    },
    LaunchInteractive {
        target: String,
    },
    ShutdownHost,
}

/// Telemetry & desktop events reported from `SessionHost` back to `ClassGrid.Service.exe`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SessionIpcEvent {
    ActiveWindowChanged {
        title: String,
        process_name: String,
    },
    ThumbnailCaptured {
        width: u16,
        height: u16,
        jpeg_or_webp_bytes: Vec<u8>,
    },
    HostHeartbeat {
        session_id: u32,
        dxgi_ready: bool,
    },
}

/// IPC named pipe name convention for Session 0 <-> User Session communication.
pub fn session_ipc_pipe_name(session_id: u32) -> String {
    format!(r"\\.\pipe\ClassGrid_IPC_{session_id}")
}

/// Admin IPC named pipe name used by the MSI Uninstall Password Custom Action DLL
/// to instruct `ClassGridService` to temporarily lift its DACL for 60 seconds.
pub const ADMIN_UNLOCK_PIPE_NAME: &str = r"\\.\pipe\ClassGrid_Admin_Unlock";

/// Shared memory ring buffer name convention for zero-copy frame exchange.
pub fn session_shmem_name(session_id: u32) -> String {
    format!(r"Global\ClassGrid_MediaRing_{session_id}")
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::time::Duration;

    use classgrid_proto::control::{AppPolicy, AppRuleMatcher, NetPolicy};
    use tokio::net::UdpSocket;
    use tokio::sync::RwLock;

    use crate::app_blocker::{is_untrusted_staging_path, FileHashCache};
    use crate::dns_filter::{
        build_dns_query, build_nxdomain_response, parse_dns_query, LocalDnsFilterServer,
    };
    use crate::ipc_ring::{SpscRingView, SHARED_RING_HEADER_BYTES};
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
    fn app_blocker_catches_renamed_chrome_exe_and_temp_paths() {
        let policy = AppPolicy {
            whitelist_mode: false,
            rules: vec![
                AppRuleMatcher::OriginalFilename("chrome.exe".into()),
                AppRuleMatcher::SignerOrganization("Riot Games, Inc.".into()),
            ],
        };

        let renamed_chrome = ProcessFingerprint {
            pid: 4120,
            exe_path: r"C:\Users\Student\Downloads\notepad.exe".into(),
            original_filename: Some("chrome.exe".into()),
            signer_org: Some("Google LLC".into()),
            sha256_hex: "deadbeef".into(),
            is_removable_or_temp: is_untrusted_staging_path(
                r"C:\Users\Student\Downloads\notepad.exe",
            ),
        };
        assert!(renamed_chrome.is_removable_or_temp);
        assert!(!evaluate_app_policy(&policy, &renamed_chrome));

        let genuine_notepad = ProcessFingerprint {
            pid: 4121,
            exe_path: r"C:\Windows\System32\notepad.exe".into(),
            original_filename: Some("NOTEPAD.EXE".into()),
            signer_org: Some("Microsoft Windows".into()),
            sha256_hex: "cafebabe".into(),
            is_removable_or_temp: is_untrusted_staging_path(
                r"C:\Windows\System32\notepad.exe",
            ),
        };
        assert!(!genuine_notepad.is_removable_or_temp);
        assert!(evaluate_app_policy(&policy, &genuine_notepad));
    }

    #[test]
    fn file_hash_cache_computes_and_caches_sha256() {
        let tmp = std::env::temp_dir().join(format!("classgrid_hash_test_{}.bin", std::process::id()));
        std::fs::write(&tmp, b"classgrid-executable-payload").unwrap();

        let mut cache = FileHashCache::new(64);
        let h1 = cache.hash_file_cached(&tmp).unwrap();
        let h2 = cache.hash_file_cached(&tmp).unwrap();
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
        assert_eq!(cache.len(), 1);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn domain_policy_handles_wildcards_in_both_modes() {
        let rules = vec!["*.youtube.com".into(), "facebook.com".into()];
        assert!(!evaluate_domain_policy("www.youtube.com", false, &rules));
        assert!(!evaluate_domain_policy("m.facebook.com.", false, &rules));
        assert!(evaluate_domain_policy("docs.rust-lang.org", false, &rules));
        assert!(evaluate_domain_policy("youtube.com", true, &rules));
        assert!(!evaluate_domain_policy("tiktok.com", true, &rules));
    }

    #[test]
    fn dns_query_parser_and_nxdomain_builder_are_rfc1035_valid() {
        let q = build_dns_query(0xBEEF, "www.youtube.com", 1);
        let parsed = parse_dns_query(&q).expect("must parse DNS query");
        assert_eq!(parsed.txid, 0xBEEF);
        assert_eq!(parsed.domain, "www.youtube.com");
        assert_eq!(parsed.qtype, 1);

        let nx = build_nxdomain_response(&q, &parsed);
        assert_eq!(u16::from_be_bytes([nx[0], nx[1]]), 0xBEEF);
        assert_eq!(nx[2] & 0x80, 0x80, "QR flag must be 1 (response)");
        assert_eq!(nx[3] & 0x0F, 3, "RCODE must be 3 (NXDOMAIN)");
    }

    #[tokio::test]
    async fn local_dns_filter_blocks_blacklisted_and_forwards_allowed_live() {
        // Fake upstream LAN DNS responder echoing a valid response with RCODE=0 (NOERROR)
        let upstream = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        let upstream_task = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            if let Ok((n, src)) = upstream.recv_from(&mut buf).await {
                let mut resp = buf[..n].to_vec();
                resp[2] |= 0x80; // QR=1
                resp[3] = 0x80; // RCODE=0 (NOERROR)
                let _ = upstream.send_to(&resp, src).await;
            }
        });

        let policy = Arc::new(RwLock::new(NetPolicy {
            block_all_internet: false,
            domain_whitelist_mode: false,
            domains: vec!["*.youtube.com".into()],
        }));

        let server = LocalDnsFilterServer::bind(
            "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
            upstream_addr,
            policy,
        )
        .await
        .unwrap();
        let proxy_addr = server.local_addr().unwrap();
        let proxy_task = tokio::spawn(async move {
            let _ = server.run().await;
        });

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();

        // 1. Blocked domain -> immediate NXDOMAIN (RCODE=3)
        let blocked_q = build_dns_query(0x1111, "m.youtube.com", 1);
        client.send_to(&blocked_q, proxy_addr).await.unwrap();
        let mut resp = [0u8; 512];
        let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut resp))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(u16::from_be_bytes([resp[0], resp[1]]), 0x1111);
        assert_eq!(resp[3] & 0x0F, 3, "blocked domain must return NXDOMAIN");
        assert!(n >= 12);

        // 2. Allowed domain -> forwarded to upstream DNS -> NOERROR (RCODE=0)
        let allowed_q = build_dns_query(0x2222, "docs.rust-lang.org", 1);
        client.send_to(&allowed_q, proxy_addr).await.unwrap();
        let (_, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut resp))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(u16::from_be_bytes([resp[0], resp[1]]), 0x2222);
        assert_eq!(resp[3] & 0x0F, 0, "allowed domain must forward cleanly");

        proxy_task.abort();
        upstream_task.abort();
    }

    #[test]
    fn shared_memory_spsc_ring_handles_wraparound_and_backpressure() {
        let mut backing = vec![0u8; SHARED_RING_HEADER_BYTES + 128];
        let mut ring = unsafe { SpscRingView::init_in_place(&mut backing).unwrap() };

        // Push & pop repeatedly to force multiple wrap-arounds across the 128-byte boundary
        for i in 0..20u8 {
            let payload = vec![i; 40];
            assert!(ring.try_push_frame(&payload));
            let popped = ring.try_pop_frame().expect("must pop pushed frame");
            assert_eq!(popped, payload);
        }

        // Fill buffer until backpressure drops an excess frame safely
        assert!(ring.try_push_frame(&[1u8; 50]));
        assert!(ring.try_push_frame(&[2u8; 50]));
        assert!(!ring.try_push_frame(&[3u8; 50]));
        assert_eq!(ring.dropped_frames(), 1);
    }

    #[test]
    fn active_window_tracker_emits_only_on_changes_and_detects_exam_focus_drift() {
        use crate::window_tracker::{ActiveWindowTracker, ForegroundWindowInfo};
        let mut tracker = ActiveWindowTracker::new();
        let w1 = ForegroundWindowInfo {
            pid: 100,
            window_title: "main.cpp - Visual Studio Code".into(),
        };
        assert_eq!(tracker.observe(w1.clone()), Some(w1.clone()));
        assert_eq!(tracker.observe(w1), None, "identical window must not emit");

        let allowed = vec!["Visual Studio Code".into(), "Code::Blocks".into()];
        assert!(ActiveWindowTracker::is_window_allowed_for_exam(
            "main.cpp - Visual Studio Code",
            &allowed
        ));
        assert!(!ActiveWindowTracker::is_window_allowed_for_exam(
            "ChatGPT - Google Chrome",
            &allowed
        ));
    }

    #[test]
    fn remote_launcher_validates_urls_and_blocks_shell_injection() {
        use crate::launcher::{validate_launch_target, LaunchError};
        assert!(validate_launch_target("https://lms.school.edu.vn/exam/12", true).is_ok());
        assert_eq!(
            validate_launch_target("javascript:alert(1)", true),
            Err(LaunchError::InvalidUrlScheme)
        );
        assert!(validate_launch_target(r"C:\Program Files\CodeBlocks\codeblocks.exe", false).is_ok());
        assert_eq!(
            validate_launch_target("notepad.exe && calc.exe", false),
            Err(LaunchError::ForbiddenCharacters)
        );
    }

    #[test]
    fn rollback_journal_reconciles_dirty_state_and_dead_man_switch_trips() {
        use crate::rollback::{reconcile_dirty_journal, DeadManSwitch, RollbackJournal};
        use std::time::{Duration, Instant};

        let tmp = std::env::temp_dir().join(format!("classgrid_rb_{}.json", std::process::id()));
        let dirty = RollbackJournal {
            dirty: true,
            original_dns_servers: vec!["192.168.1.1".into()],
            usbstor_blocked: true,
            lock_desktop_active: true,
            wfp_internet_blocked: true,
            audio_muted: false,
        };
        dirty.save_atomic(&tmp).unwrap();

        let rep = reconcile_dirty_journal(&tmp).unwrap();
        assert!(rep.had_dirty_journal);
        assert!(rep.restored_usbstor);
        assert_eq!(rep.restored_dns_count, 1);
        assert!(rep.unlocked_desktop);
        assert!(rep.cleared_wfp);

        // Second boot sees clean journal (idempotent)
        let rep2 = reconcile_dirty_journal(&tmp).unwrap();
        assert!(!rep2.had_dirty_journal);
        let _ = std::fs::remove_file(&tmp);

        // Dead-Man's Switch trips after 45s without Teacher heartbeat
        let t0 = Instant::now();
        let mut dms = DeadManSwitch::new(Duration::from_secs(45), t0);
        assert!(!dms.poll_trip(t0 + Duration::from_secs(30)));
        dms.record_heartbeat(t0 + Duration::from_secs(30));
        assert!(!dms.poll_trip(t0 + Duration::from_secs(60)));
        assert!(dms.poll_trip(t0 + Duration::from_secs(76)));
        assert!(dms.is_tripped());
    }

    #[test]
    fn strict_exam_anti_tamper_blocks_renamed_powershell() {
        use crate::anti_tamper::build_strict_exam_blacklist;
        let policy = build_strict_exam_blacklist(vec![]);
        let renamed_ps = ProcessFingerprint {
            pid: 999,
            exe_path: r"C:\Users\Student\Desktop\calc.exe".into(),
            original_filename: Some("powershell.exe".into()),
            signer_org: Some("Microsoft Windows".into()),
            sha256_hex: "0000".into(),
            is_removable_or_temp: false,
        };
        assert!(!evaluate_app_policy(&policy, &renamed_ps));
    }
}
