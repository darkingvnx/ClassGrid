//! Comprehensive Commercial Pre-Release QA & Adversarial Edge-Case Test Suite.
//!
//! Validates every mission-critical commercial guarantee before Windows release:
//! 1. Noise_XXpsk3 wrong-PSK rejection & malformed TCP flood resilience.
//! 2. Dual-Side Ed25519 Floating Seat Cap enforcement & forged lease rejection.
//! 3. Fuzzy 2-of-3 HWID, Clock Rollback vs Deep Freeze Perpetual, & F14 Signed Update tamper checks.
//! 4. ChaCha20-Poly1305 Media AAD anti-spoofing & 28% packet-loss Reed-Solomon FEC IDR recovery.
//! 5. Local DNS Filter malformed UDP fuzz resilience & Exam Whitelist enforcement.
//! 6. C1 Crash-Safe Rollback Journal, Dead-Man's Switch, & DPAPI Secret Store tamper detection.
//! 7. C5 Anti-Tamper renamed admin tools & F12 Remote Launcher shell-injection defense.
//! 8. Live Noise_XXpsk3 P2P Cut-Through File Distribution SHA-256 integrity across real peers.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use classgrid_license::{
    check_clock_rollback, generate_keypair, issue_license, now_unix_secs, sign_update_manifest,
    verify_seat_lease_student_side, verify_signed_update_manifest, verify_teacher_license,
    verify_update_package_bytes, HwidComponents, LicensePayload, UpdateManifest,
};
use classgrid_net::file_p2p::StudentP2pFileServer;
use classgrid_net::multicast_fec::{encode_frame_fec, FecFrameReassembler, FecProfile};
use classgrid_net::secure_transport::{
    connect_noise_client, derive_classroom_psk, derive_media_session_key, MediaShardCipher,
};
use classgrid_proto::control::{ControlMessage, NetPolicy, StudentCapabilities};
use classgrid_proto::media::FrameKind;
use classgrid_sys::anti_tamper::build_strict_exam_blacklist;
use classgrid_sys::dns_filter::{build_dns_query, LocalDnsFilterServer};
use classgrid_sys::dpapi_store::{
    load_secret_config, save_secret_config, validate_commercial_passphrase, ClassroomSecretConfig,
};
use classgrid_sys::launcher::validate_launch_target;
use classgrid_sys::policy_eval::{evaluate_app_policy, ProcessFingerprint};
use classgrid_sys::rollback::{reconcile_dirty_journal, DeadManSwitch, RollbackJournal};
use classgrid_teacher::{TeacherCommand, TeacherConfig, TeacherController, TeacherEvent};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::RwLock;

fn sample_caps(name: &str, p2p_port: u16) -> StudentCapabilities {
    StudentCapabilities {
        computer_name: name.to_string(),
        os_version: "windows-11-x64".to_string(),
        mac_address: [0x02, 0x00, 0x43, 0x47, 0x10, 0x01],
        nic_speed_mbps: 1000,
        cpu_cores: 8,
        ram_total_mb: 8192,
        has_hw_h264_decode: true,
        udp_media_port: 50000,
        file_p2p_port: p2p_port,
    }
}

fn make_test_license(
    sk: &ed25519_dalek::SigningKey,
    seats: u32,
    hwid: [String; 3],
    expires_at: u64,
) -> String {
    let payload = LicensePayload {
        version: 1,
        lic_id: "CG-QA-2026".into(),
        org: "QA Commercial Verification Lab".into(),
        edition: "PRO".into(),
        max_seats: seats,
        features: vec!["*".into()],
        hwid_components: hwid,
        issued_at: now_unix_secs().saturating_sub(60),
        expires_at,
    };
    issue_license(sk, &payload).expect("issue_license")
}

#[tokio::test]
async fn qa_1_wrong_psk_and_tcp_garbage_flood_cannot_crash_teacher() {
    let (sk, vk) = generate_keypair();
    let token = make_test_license(&sk, 10, ["*".into(), "*".into(), "*".into()], 0);
    let tmp = std::env::temp_dir().join(format!("cg_qa1_{}", std::process::id()));
    let pass = "StrongLabKey#2026!";

    let ctrl = TeacherController::start(TeacherConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        classroom_id: "LAB-QA-1".into(),
        classroom_passphrase: pass.into(),
        license_token: token,
        vendor_public_key: vk,
        submissions_dir: tmp.join("sub"),
        data_store_path: tmp.join("state.json"),
        lan_broadcast_ip: Ipv4Addr::LOCALHOST,
        auto_broadcast_fps: None,
    })
    .await
    .expect("start TeacherController");
    let addr = ctrl.control_addr();

    // 1. Fire malformed / truncated / oversized TCP garbage probes
    for payload in [
        &b"\xFF\xFF\xFF\xFFgarbage"[..],
        &b"\x00\x01"[..],
        &b"GET / HTTP/1.1\r\nHost: evil\r\n\r\n"[..],
    ] {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let _ = s.write_all(payload).await;
        let _ = s.shutdown().await;
    }

    // 2. Attempt Noise_XXpsk3 handshake with WRONG classroom passphrase -> MUST FAIL
    let wrong_psk = derive_classroom_psk("WrongPassword#9999");
    let bad_tcp = TcpStream::connect(addr).await.unwrap();
    if let Ok((mut r, mut w)) = connect_noise_client(bad_tcp, &wrong_psk).await {
        let reg = ControlMessage::Register {
            machine_id: "ATTACKER-01".into(),
            capabilities: sample_caps("ATTACKER-01", 0),
        };
        let _ = w.send(&reg).await;
        // Server must fail Noise auth and close without sending RegisterAck
        assert!(r.recv::<ControlMessage>().await.is_err());
    }

    // 3. Legitimate student with RIGHT passphrase MUST STILL SUCCEED cleanly!
    let right_psk = derive_classroom_psk(pass);
    let ok_tcp = TcpStream::connect(addr).await.unwrap();
    let (mut r, mut w) = connect_noise_client(ok_tcp, &right_psk)
        .await
        .expect("legitimate noise handshake");
    w.send(&ControlMessage::Register {
        machine_id: "PC-01".into(),
        capabilities: sample_caps("PC-01", 0),
    })
    .await
    .unwrap();
    let ack: ControlMessage = r.recv().await.expect("must receive RegisterAck");
    match ack {
        ControlMessage::RegisterAck {
            accepted: true,
            seat_lease: Some(lease),
            ..
        } => {
            let verified = verify_seat_lease_student_side(
                &lease.vendor_license_token,
                &vk,
                lease.seat_index,
                now_unix_secs(),
            )
            .expect("student-side Ed25519 verification");
            assert_eq!(verified.max_seats, 10);
        }
        other => panic!("expected accepted RegisterAck, got {:?}", other),
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn qa_2_floating_seat_cap_and_dual_side_forged_lease_rejection() {
    let (sk, vk) = generate_keypair();
    let (attacker_sk, _) = generate_keypair();
    let token = make_test_license(&sk, 3, ["*".into(), "*".into(), "*".into()], 0);
    let tmp = std::env::temp_dir().join(format!("cg_qa2_{}", std::process::id()));
    let pass = "CapTestKey#2026!";

    let ctrl = TeacherController::start(TeacherConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        classroom_id: "LAB-QA-2".into(),
        classroom_passphrase: pass.into(),
        license_token: token.clone(),
        vendor_public_key: vk,
        submissions_dir: tmp.join("sub"),
        data_store_path: tmp.join("state.json"),
        lan_broadcast_ip: Ipv4Addr::LOCALHOST,
        auto_broadcast_fps: None,
    })
    .await
    .unwrap();
    let addr = ctrl.control_addr();
    let psk = derive_classroom_psk(pass);

    let mut held = Vec::new();
    for i in 1..=3 {
        let tcp = TcpStream::connect(addr).await.unwrap();
        let (mut r, mut w) = connect_noise_client(tcp, &psk).await.unwrap();
        w.send(&ControlMessage::Register {
            machine_id: format!("PC-{i:02}"),
            capabilities: sample_caps(&format!("PC-{i:02}"), 0),
        })
        .await
        .unwrap();
        let ack: ControlMessage = r.recv().await.unwrap();
        assert!(matches!(ack, ControlMessage::RegisterAck { accepted: true, .. }));
        held.push((r, w));
    }

    // 4th student MUST be rejected by Teacher SeatManager
    {
        let tcp = TcpStream::connect(addr).await.unwrap();
        let (mut r, mut w) = connect_noise_client(tcp, &psk).await.unwrap();
        w.send(&ControlMessage::Register {
            machine_id: "PC-04".into(),
            capabilities: sample_caps("PC-04", 0),
        })
        .await
        .unwrap();
        let ack: ControlMessage = r.recv().await.unwrap();
        assert!(matches!(
            ack,
            ControlMessage::RegisterAck {
                accepted: false,
                ..
            }
        ));
    }

    // Student-side Dual Enforcement: even if a cracked Teacher sends seat_index=4 on a 3-seat license -> REJECT
    assert!(verify_seat_lease_student_side(&token, &vk, 4, now_unix_secs()).is_err());

    // Attacker-forged license signed by attacker's private key -> REJECT
    let forged = make_test_license(&attacker_sk, 999, ["*".into(), "*".into(), "*".into()], 0);
    assert!(verify_seat_lease_student_side(&forged, &vk, 1, now_unix_secs()).is_err());

    drop(held);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn qa_3_fuzzy_hwid_clock_rollback_and_signed_update_tamper() {
    let (sk, vk) = generate_keypair();
    let (attacker_sk, _) = generate_keypair();

    let orig_hwid = HwidComponents::from_raw("ASUS-B660M-01", "INTEL-I5-12400", "SAMSUNG-NVME-980");
    let ssd_upgraded = HwidComponents::from_raw("ASUS-B660M-01", "INTEL-I5-12400", "WD-BLACK-SN850");
    let cloned_other_pc = HwidComponents::from_raw("MSI-H610M-99", "INTEL-I3-10100", "SAMSUNG-NVME-980");

    let now = now_unix_secs();
    let perp_token = make_test_license(&sk, 80, orig_hwid.to_array(), 0);
    let sub_token = make_test_license(&sk, 80, orig_hwid.to_array(), now + 86_400);
    let expired_token = make_test_license(&sk, 80, orig_hwid.to_array(), now.saturating_sub(10));

    // Fuzzy 2-of-3 HWID checks
    assert!(verify_teacher_license(&perp_token, &vk, &orig_hwid, now).is_ok());
    assert!(verify_teacher_license(&perp_token, &vk, &ssd_upgraded, now).is_ok());
    assert!(verify_teacher_license(&perp_token, &vk, &cloned_other_pc, now).is_err());

    // Tampered token (1 char flip in signature)
    let mut bytes = perp_token.clone().into_bytes();
    let last = bytes.len() - 1;
    bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
    let tampered_token = String::from_utf8(bytes).unwrap();
    assert!(verify_teacher_license(&tampered_token, &vk, &orig_hwid, now).is_err());

    // Expired subscription rejected
    assert!(verify_teacher_license(&expired_token, &vk, &orig_hwid, now).is_err());
    let perp_payload = verify_teacher_license(&perp_token, &vk, &orig_hwid, now).unwrap();
    let sub_payload = verify_teacher_license(&sub_token, &vk, &orig_hwid, now).unwrap();

    // Clock rollback: Perpetual safe under Deep Freeze; Subscription detects 10-day backward clock tampering
    assert!(check_clock_rollback(&perp_payload, now + 864_000, now).is_ok());
    assert!(check_clock_rollback(&sub_payload, now + 864_000, now).is_err());

    // F14 Signed Offline Auto-Updater tamper check
    let msi_bytes = b"fake-msi-installer-binary-payload-v1.0.1".to_vec();
    let msi_sha = format!("{:x}", Sha256::digest(&msi_bytes));
    let manifest = UpdateManifest {
        target_version: "1.0.1".into(),
        min_current_version: "1.0.0".into(),
        package_filename: "ClassGridStudent_1.0.1_x64.msi".into(),
        package_size_bytes: msi_bytes.len() as u64,
        package_sha256_hex: msi_sha,
        release_notes: "Security patch".into(),
    };
    let (json, sig) = sign_update_manifest(&sk, &manifest).unwrap();
    let verified_m = verify_signed_update_manifest(&json, &sig, &vk).unwrap();
    assert!(verify_update_package_bytes(&verified_m, &msi_bytes).is_ok());

    // Tampered 1 byte in MSI -> REJECT
    let mut bad_msi = msi_bytes.clone();
    bad_msi[0] ^= 0x01;
    assert!(verify_update_package_bytes(&verified_m, &bad_msi).is_err());

    // Forged manifest signed by attacker -> REJECT
    let (bad_json, bad_sig) = sign_update_manifest(&attacker_sk, &manifest).unwrap();
    assert!(verify_signed_update_manifest(&bad_json, &bad_sig, &vk).is_err());
}

#[test]
fn qa_4_media_aead_anti_spoofing_and_28_percent_loss_fec_recovery() {
    let key = derive_media_session_key("LabSecret#2026!", 7);
    let cipher = MediaShardCipher::new(&key);
    let mut reassembler = FecFrameReassembler::new(8);

    let idr_payload: Vec<u8> = (0..12_345).map(|i| ((i * 73 + 11) % 251) as u8).collect();
    let shards = encode_frame_fec(
        7,
        42,
        FrameKind::IdrKeyframe,
        &idr_payload,
        1_000,
        FecProfile::default(),
    )
    .expect("FEC encode");
    let parity_count = shards[0].parity_shards as usize;
    assert!(parity_count >= 3, "IDR must carry >= 3 parity shards");

    // Seal all shards with ChaCha20-Poly1305 AEAD
    let sealed: Vec<Vec<u8>> = shards
        .iter()
        .map(|s| cipher.seal_packet(s).expect("seal"))
        .collect();

    // Attack 1: Spoof 1 byte in the 24-byte authenticated header (AAD) -> MUST FAIL
    let mut spoofed_aad = sealed[0].clone();
    spoofed_aad[3] ^= 0x01;
    assert!(cipher.open_packet(&spoofed_aad).is_err());

    // Attack 2: Corrupt 1 byte in encrypted payload -> MUST FAIL
    let mut corrupted_ct = sealed[0].clone();
    let last = corrupted_ct.len() - 1;
    corrupted_ct[last] ^= 0x80;
    assert!(cipher.open_packet(&corrupted_ct).is_err());

    // Resilience: Drop `parity_count` packets (worst-case burst loss!) and verify 100% recovery
    let mut recovered = None;
    for raw in sealed.iter().skip(parity_count) {
        let pkt = cipher.open_packet(raw).expect("valid AEAD shard");
        if let Some(frame) = reassembler.push_shard(pkt).expect("reassemble") {
            recovered = Some(frame);
            break;
        }
    }
    let frame = recovered.expect("FEC must recover complete IDR frame despite burst packet loss");
    assert!(frame.used_fec_recovery);
    assert_eq!(frame.payload, idr_payload);
}

#[tokio::test]
async fn qa_5_local_dns_malformed_udp_fuzz_and_exam_whitelist() {
    // Mock upstream DNS responding NOERROR (RCODE=0)
    let upstream = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 512];
        while let Ok((n, src)) = upstream.recv_from(&mut buf).await {
            if n >= 12 {
                let mut resp = buf[..n].to_vec();
                resp[2] |= 0x80; // QR = 1
                resp[3] &= 0xF0; // RCODE = 0 (NOERROR)
                let _ = upstream.send_to(&resp, src).await;
            }
        }
    });

    let policy = Arc::new(RwLock::new(NetPolicy {
        block_all_internet: false,
        domain_whitelist_mode: true,
        domains: vec!["*.edu.vn".into(), "lms.local".into()],
    }));
    let srv = LocalDnsFilterServer::bind("127.0.0.1:0".parse().unwrap(), upstream_addr, policy)
        .await
        .unwrap();
    let dns_addr = srv.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = srv.run().await;
    });

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();

    // 1. Fuzz with truncated & malformed UDP packets (must NOT crash DNS server)
    for junk in [&b"\x01\x02\x03"[..], &[0xFF; 64][..], &b"\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x3Fbad"[..]] {
        let _ = client.send_to(junk, dns_addr).await;
    }

    // 2. Query non-whitelisted domain -> MUST return NXDOMAIN (RCODE = 3)
    let blocked_q = build_dns_query(0x1111, "www.facebook.com", 1);
    client.send_to(&blocked_q, dns_addr).await.unwrap();
    let mut rbuf = [0u8; 512];
    let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut rbuf))
        .await
        .expect("blocked DNS reply timeout")
        .unwrap();
    assert_eq!(rbuf[3] & 0x0F, 3, "non-whitelisted domain must get NXDOMAIN");
    assert_eq!(u16::from_be_bytes([rbuf[0], rbuf[1]]), 0x1111);
    let _ = n;

    // 3. Query whitelisted domain -> MUST forward cleanly (RCODE = 0)
    let allowed_q = build_dns_query(0x2222, "thi.school.edu.vn", 1);
    client.send_to(&allowed_q, dns_addr).await.unwrap();
    let (n2, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut rbuf))
        .await
        .expect("allowed DNS reply timeout")
        .unwrap();
    assert!(n2 >= 12);
    assert_eq!(rbuf[3] & 0x0F, 0, "whitelisted domain must pass with NOERROR");
}

#[test]
fn qa_6_crash_safe_rollback_dead_man_switch_and_dpapi_tamper() {
    let tmp = std::env::temp_dir().join(format!("cg_qa6_{}", std::process::id()));
    let journal_path = tmp.join("rollback.json");
    let secret_path = tmp.join("secrets.dpapi");

    // 1. Dirty Rollback Journal reconciled cleanly on boot
    let dirty = RollbackJournal {
        dirty: true,
        original_dns_servers: vec!["192.168.1.1".into()],
        usbstor_blocked: true,
        lock_desktop_active: true,
        wfp_internet_blocked: true,
        audio_muted: true,
    };
    dirty.save_atomic(&journal_path).unwrap();
    let report = reconcile_dirty_journal(&journal_path).unwrap();
    assert!(report.had_dirty_journal);
    assert!(report.restored_usbstor);
    assert!(report.unlocked_desktop);
    assert!(report.cleared_wfp);
    assert_eq!(report.restored_dns_count, 1);

    // Second boot sees clean journal (idempotent)
    let report2 = reconcile_dirty_journal(&journal_path).unwrap();
    assert!(!report2.had_dirty_journal);

    // 2. Dead-Man's Switch precision
    let t0 = Instant::now();
    let mut dms = DeadManSwitch::new(Duration::from_secs(30), t0);
    assert!(!dms.poll_trip(t0 + Duration::from_secs(29)));
    assert!(dms.poll_trip(t0 + Duration::from_secs(30)));
    assert!(!dms.poll_trip(t0 + Duration::from_secs(35))); // fires once on transition
    dms.record_heartbeat(t0 + Duration::from_secs(36));
    assert!(!dms.is_tripped());

    // 3. DPAPI secret store weak-password guard & tamper detection
    assert!(validate_commercial_passphrase("short").is_err());
    assert!(validate_commercial_passphrase("LabPass#2026!").is_ok());

    let cfg = ClassroomSecretConfig {
        classroom_id: "LAB-01".into(),
        classroom_passphrase: "LabPass#2026!".into(),
        teacher_ip: "192.168.1.10:49200".into(),
        license_token: Some("CG1.abc.def".into()),
        uninstall_argon2_hash: Some("$argon2id$hash".into()),
    };
    save_secret_config(&secret_path, &cfg).unwrap();
    assert_eq!(load_secret_config(&secret_path).unwrap().unwrap(), cfg);

    let mut raw = std::fs::read(&secret_path).unwrap();
    raw[10] ^= 0x55;
    std::fs::write(&secret_path, raw).unwrap();
    assert!(load_secret_config(&secret_path).is_err());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn qa_7_anti_tamper_renamed_exes_and_launcher_injection_defense() {
    let policy = build_strict_exam_blacklist(vec![]);

    for renamed in ["cmd.exe", "powershell.exe", "regedit.exe", "taskmgr.exe", "netsh.exe"] {
        let fp = ProcessFingerprint {
            pid: 9999,
            exe_path: r"C:\Users\Student\Desktop\bai_tap.exe".into(),
            original_filename: Some(renamed.into()),
            signer_org: Some("Microsoft Windows".into()),
            sha256_hex: "0000".into(),
            is_removable_or_temp: false,
        };
        assert!(
            !evaluate_app_policy(&policy, &fp),
            "renamed {renamed} MUST be blocked in strict exam mode"
        );
    }

    // F12 Remote Launcher injection attempts -> ALL REJECTED
    for evil in [
        "https://lms.edu.vn && calc.exe",
        "https://lms.edu.vn | powershell",
        "javascript:alert(1)",
        "file:///C:/Windows/System32/cmd.exe",
        "http://evil.com;shutdown /s",
    ] {
        assert!(
            validate_launch_target(evil, true).is_err(),
            "injection '{evil}' MUST be rejected"
        );
    }
    assert!(validate_launch_target("https://lms.school.edu.vn/exam/1", true).is_ok());
}

#[tokio::test]
async fn qa_8_end_to_end_p2p_distribute_sha256_integrity_across_real_peers() {
    let (sk, vk) = generate_keypair();
    let token = make_test_license(&sk, 20, ["*".into(), "*".into(), "*".into()], 0);
    let tmp = std::env::temp_dir().join(format!("cg_qa8_{}", std::process::id()));
    let pass = "P2pIntegrity#2026!";
    let psk = derive_classroom_psk(pass);

    // Prepare 256 KB binary exam payload
    std::fs::create_dir_all(&tmp).unwrap();
    let src_file = tmp.join("DeThi_ChinhThuc.bin");
    let payload_bytes: Vec<u8> = (0..262_144).map(|i| ((i * 131 + 17) % 256) as u8).collect();
    std::fs::write(&src_file, &payload_bytes).unwrap();
    let expected_sha = format!("{:x}", Sha256::digest(&payload_bytes));

    let ctrl = TeacherController::start(TeacherConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        classroom_id: "LAB-QA-8".into(),
        classroom_passphrase: pass.into(),
        license_token: token,
        vendor_public_key: vk,
        submissions_dir: tmp.join("sub"),
        data_store_path: tmp.join("state.json"),
        lan_broadcast_ip: Ipv4Addr::LOCALHOST,
        auto_broadcast_fps: None,
    })
    .await
    .unwrap();
    let addr = ctrl.control_addr();
    let mut ev_rx = ctrl.subscribe_events();

    // Spin up 6 real Student P2P File Servers and register them
    let mut peer_dirs = Vec::new();
    let mut held_conns = Vec::new();
    for i in 1..=6 {
        let dir = tmp.join(format!("student_{i:02}"));
        let p2p = StudentP2pFileServer::bind("127.0.0.1:0".parse().unwrap(), dir.clone(), psk, None)
            .await
            .unwrap();
        let p2p_port = p2p.local_addr().port();
        tokio::spawn(async move {
            let _ = p2p.run().await;
        });

        let tcp = TcpStream::connect(addr).await.unwrap();
        let (mut r, mut w) = connect_noise_client(tcp, &psk).await.unwrap();
        w.send(&ControlMessage::Register {
            machine_id: format!("PC-{i:02}"),
            capabilities: sample_caps(&format!("PC-{i:02}"), p2p_port),
        })
        .await
        .unwrap();
        let ack: ControlMessage = r.recv().await.unwrap();
        assert!(matches!(ack, ControlMessage::RegisterAck { accepted: true, .. }));
        held_conns.push((r, w));
        peer_dirs.push(dir);
    }

    // Trigger 1-to-6 encrypted P2P Cut-Through Distribute
    ctrl.execute(TeacherCommand::DistributeFileP2p {
        machine_ids: vec![],
        source_path: src_file.clone(),
        destination_dir: "DeThi".into(),
    })
    .await
    .expect("execute DistributeFileP2p");

    // Wait for DistributeCompleted event (skipping periodic Telemetry ticks)
    let completed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ev_rx.recv().await {
                Ok(TeacherEvent::DistributeCompleted {
                    total_peers,
                    sha256_hex,
                    ..
                }) => return (total_peers, sha256_hex),
                Ok(_) => continue,
                Err(e) => panic!("event stream closed: {e}"),
            }
        }
    })
    .await
    .expect("DistributeCompleted timeout");

    assert_eq!(completed.0, 6);
    assert_eq!(completed.1, expected_sha);

    // Independently hash every single student's received file on disk!
    for dir in &peer_dirs {
        let received = std::fs::read(dir.join("DeThi").join("DeThi_ChinhThuc.bin"))
            .expect("student file must exist on disk");
        let actual_sha = format!("{:x}", Sha256::digest(&received));
        assert_eq!(actual_sha, expected_sha, "SHA-256 mismatch in {}", dir.display());
    }

    drop(held_conns);
    let _ = std::fs::remove_dir_all(&tmp);
}
