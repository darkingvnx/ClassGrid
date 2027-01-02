pub mod discovery;
pub mod exhibit_relay;
pub mod file_engine;
pub mod file_p2p;
pub mod multicast_fec;
pub mod nic_selector;
pub mod reconnect;
pub mod relay_tree;
pub mod secure_transport;

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    use classgrid_proto::control::{
        BroadcastTransportMode, ControlMessage, MulticastProbeReport, StudentCapabilities,
    };
    use classgrid_proto::media::{BroadcastShardPacket, FrameKind};

    use crate::file_engine::{
        finalize_submission_file, sha256_bytes, sha256_hex, write_verified_chunk,
        ConcurrencySlotManager,
    };
    use crate::multicast_fec::{
        encode_frame_fec, FecFrameReassembler, FecProfile, TokenBucketPacer,
    };
    use crate::relay_tree::{
        build_relay_tree, evaluate_lan_probe, rebalance_after_node_loss, RelayPeer,
    };
    use crate::secure_transport::{
        accept_noise_server, connect_noise_client, derive_classroom_psk, derive_media_session_key,
        MediaShardCipher,
    };

    #[test]
    fn fec_recovers_idr_keyframe_with_25_percent_packet_loss() {
        // Simulate a 120 KB IDR Keyframe (~93 data shards + 38 parity shards)
        let original_idr: Vec<u8> = (0..120_000).map(|i| (i % 251) as u8).collect();
        let shards = encode_frame_fec(
            1,
            42,
            FrameKind::IdrKeyframe,
            &original_idr,
            100_000,
            FecProfile::default(),
        )
        .unwrap();

        let data_count = shards[0].data_shards as usize;
        let parity_count = shards[0].parity_shards as usize;
        assert!(parity_count >= (data_count * 35) / 100);

        let mut reassembler = FecFrameReassembler::new(16);
        let mut recovered = None;

        // Drop every 4th packet (25% packet loss!)
        for (i, shard) in shards.into_iter().enumerate() {
            if i % 4 == 0 {
                continue;
            }
            if let Some(frame) = reassembler.push_shard(shard).unwrap() {
                recovered = Some(frame);
                break;
            }
        }

        let frame = recovered.expect("IDR frame must be 100% recovered by Reed-Solomon FEC");
        assert!(frame.used_fec_recovery);
        assert_eq!(frame.payload, original_idr);
        assert_eq!(reassembler.total_frames_recovered_by_fec, 1);
    }

    #[test]
    fn relay_tree_covers_80_students_in_3_hops_with_fanout_5_and_rebalances() {
        let teacher = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)), 49152);
        let mut peers = Vec::new();
        for i in 1..=80u16 {
            peers.push(RelayPeer {
                machine_id: format!("PC-{i:02}"),
                media_addr: SocketAddr::new(
                    IpAddr::V4(Ipv4Addr::new(192, 168, 1, 100 + (i as u8))),
                    49200 + i,
                ),
                capabilities: StudentCapabilities {
                    computer_name: format!("PC-{i:02}"),
                    os_version: "Win11".into(),
                    mac_address: [0x00, 0x11, 0x22, 0x33, 0x44, i as u8],
                    nic_speed_mbps: if i <= 20 { 1000 } else { 100 },
                    cpu_cores: if i <= 20 { 8 } else { 4 },
                    ram_total_mb: 8192,
                    has_hw_h264_decode: true,
                    udp_media_port: 49200 + i,
                    file_p2p_port: 49300 + i,
                },
                avg_rtt_ms: 0.4 + (i as f32 * 0.01),
                cpu_idle_pct: 95,
            });
        }

        let plan = build_relay_tree(1, teacher, &peers, 5);
        assert_eq!(plan.teacher_direct_children.len(), 5);
        assert_eq!(plan.assignments.len(), 80);
        // 5 + 25 + 125 = 155 -> 80 machines fit strictly inside 3 hops!
        assert!(plan.max_depth <= 3, "depth was {}", plan.max_depth);

        // Verify Tier-1 nodes were elected from the 1Gbps machines (PC-01..PC-20)
        for (id, assign) in &plan.assignments {
            if assign.tier == 1 {
                let num: u16 = id.trim_start_matches("PC-").parse().unwrap();
                assert!(num <= 20, "expected 1Gbps node in Tier 1, got {id}");
            }
            assert!(assign.children_addrs.len() <= 5);
        }

        // Kill 2 Tier-1 relay nodes and verify self-healing rebalance
        let healed = rebalance_after_node_loss(
            1,
            teacher,
            &peers,
            &["PC-01".to_string(), "PC-02".to_string()],
            5,
        );
        assert_eq!(healed.assignments.len(), 78);
        assert_eq!(healed.teacher_direct_children.len(), 5);
        assert!(healed.max_depth <= 3);
    }

    #[test]
    fn lan_probe_selects_multicast_or_falls_back_to_relay_tree() {
        let mut good_reports = HashMap::new();
        for i in 1..=80 {
            good_reports.insert(
                format!("PC-{i:02}"),
                MulticastProbeReport {
                    probe_id: 1,
                    received_count: if i == 80 { 0 } else { 20 }, // 1 Wi-Fi client misses multicast
                    expected_count: 20,
                    avg_rtt_ms: 0.5,
                    cpu_idle_pct: 90,
                },
            );
        }
        let decision = evaluate_lan_probe(&good_reports, 80);
        assert_eq!(decision.mode, BroadcastTransportMode::MulticastFec);
        assert_eq!(decision.unicast_fallback_peers, vec!["PC-80".to_string()]);

        // Switch blocks multicast -> automatic fallback to Relay Tree
        let mut blocked_reports = HashMap::new();
        for i in 1..=80 {
            blocked_reports.insert(
                format!("PC-{i:02}"),
                MulticastProbeReport {
                    probe_id: 2,
                    received_count: 0,
                    expected_count: 20,
                    avg_rtt_ms: 0.5,
                    cpu_idle_pct: 90,
                },
            );
        }
        let fallback = evaluate_lan_probe(&blocked_reports, 80);
        assert_eq!(fallback.mode, BroadcastTransportMode::HierarchicalRelayTree);
    }

    #[test]
    fn token_bucket_pacer_throttles_bursts() {
        let mut pacer = TokenBucketPacer::new_mbps(8.0, 2.0); // 1 MB/s, 2 KB burst
        assert_eq!(pacer.reserve(1300), std::time::Duration::ZERO);
        let wait = pacer.reserve(1300);
        assert!(wait > std::time::Duration::ZERO);
    }

    #[tokio::test]
    async fn chunked_file_engine_verifies_sha256_and_organizes_submissions() {
        let slots = ConcurrencySlotManager::new(4);
        let _p1 = slots.acquire_slot().await;
        assert_eq!(slots.available_slots(), 3);

        let tmp_root = std::env::temp_dir().join(format!(
            "classgrid_test_file_{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;

        let part = tmp_root.join("upload.cgpart");
        let chunk0 = vec![b'A'; 1024];
        let chunk1 = vec![b'B'; 512];
        let mut full = Vec::new();
        full.extend_from_slice(&chunk0);
        full.extend_from_slice(&chunk1);
        let full_hash = sha256_hex(&sha256_bytes(&full));

        write_verified_chunk(&part, 0, 1024, &sha256_bytes(&chunk0), &chunk0)
            .await
            .unwrap();
        write_verified_chunk(&part, 1, 1024, &sha256_bytes(&chunk1), &chunk1)
            .await
            .unwrap();

        let final_path = finalize_submission_file(
            &part,
            &tmp_root.join("Submissions"),
            "2026-12-30_Midterm",
            "LAB01-PC12",
            "Nguyen Van A",
            "baitap.cpp",
            &full_hash,
        )
        .await
        .unwrap();

        assert!(final_path.exists());
        assert_eq!(tokio::fs::read(&final_path).await.unwrap(), full);
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
    }

    #[tokio::test]
    async fn noise_xxpsk3_encrypts_large_multichunk_messages_and_rejects_wrong_psk() {
        let psk = derive_classroom_psk("Lab01-SecretKey-2026");
        let wrong_psk = derive_classroom_psk("Wrong-Classroom-Key");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        // 1. Valid PSK handshake + 140 KB multi-chunk encrypted ControlMessage
        let server_task = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let (mut reader, mut writer) = accept_noise_server(sock, &psk).await.unwrap();
            let msg: ControlMessage = reader.recv().await.unwrap();
            writer.send(&msg).await.unwrap();

            // 2. Second connection with wrong PSK must fail handshake
            let (sock2, _) = listener.accept().await.unwrap();
            assert!(accept_noise_server(sock2, &psk).await.is_err());
        });

        let client_sock = tokio::net::TcpStream::connect(addr).await.unwrap();
        let (mut c_reader, mut c_writer) = connect_noise_client(client_sock, &psk).await.unwrap();

        let big_thumb = ControlMessage::ThumbnailFrame {
            machine_id: "PC-01".into(),
            frame_seq: 9,
            width: 320,
            height: 180,
            xxhash64: 0x1234,
            payload: vec![0x77; 140_000], // forces 3 encrypted Noise chunks
        };
        c_writer.send(&big_thumb).await.unwrap();
        let echoed: ControlMessage = c_reader.recv().await.unwrap();
        assert_eq!(echoed, big_thumb);

        // Wrong PSK connection fails handshake cleanly
        let bad_sock = tokio::net::TcpStream::connect(addr).await.unwrap();
        let _ = connect_noise_client(bad_sock, &wrong_psk).await;

        server_task.await.unwrap();
    }

    #[test]
    fn media_shard_aead_protects_payload_and_authenticates_header_aad() {
        let key = derive_media_session_key("Lab01-SecretKey-2026", 1);
        let cipher = MediaShardCipher::new(&key);
        let pkt = BroadcastShardPacket {
            stream_id: 1,
            frame_id: 55,
            frame_kind: FrameKind::IdrKeyframe,
            shard_index: 2,
            data_shards: 10,
            parity_shards: 4,
            original_frame_len: 12_000,
            capture_ts_us: 999,
            payload: vec![0xAB; 1300],
        };

        let mut sealed = cipher.seal_packet(&pkt).unwrap();
        assert!(sealed.len() <= 1350, "encrypted UDP shard must fit Ethernet MTU");

        let opened = cipher.open_packet(&sealed).unwrap();
        assert_eq!(opened, pkt);

        // Tampering with header byte (AAD) must fail Poly1305 authentication
        sealed[4] ^= 0x01;
        assert!(cipher.open_packet(&sealed).is_err());

        // Restore header, tamper with ciphertext byte -> must also fail
        sealed[4] ^= 0x01;
        let last = sealed.len() - 1;
        sealed[last] ^= 0x80;
        assert!(cipher.open_packet(&sealed).is_err());
    }

    #[tokio::test]
    async fn p2p_distribute_1_to_80_over_noise_relay_tree_verifies_all_80_copies() {
        use crate::file_p2p::{distribute_file_p2p, StudentP2pFileServer};
        use tokio::sync::mpsc;

        let psk = derive_classroom_psk("Lab01-P2P-File-Test");
        let tmp_root = std::env::temp_dir().join(format!(
            "classgrid_p2p_dist80_{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
        tokio::fs::create_dir_all(&tmp_root).await.unwrap();

        // Create a realistic multi-chunk file (200 KB with 64 KB chunks = 4 chunks)
        let src_path = tmp_root.join("DeThi_TinHoc.zip");
        let payload: Vec<u8> = (0..200_000usize).map(|i| ((i * 31) % 251) as u8).collect();
        tokio::fs::write(&src_path, &payload).await.unwrap();

        let (done_tx, mut done_rx) = mpsc::unbounded_channel();
        let mut peer_addrs = Vec::with_capacity(80);
        let mut server_handles = Vec::with_capacity(80);

        for i in 1..=80usize {
            let student_root = tmp_root.join(format!("student_{i:02}"));
            let srv = StudentP2pFileServer::bind(
                "127.0.0.1:0".parse().unwrap(),
                student_root,
                psk,
                Some(done_tx.clone()),
            )
            .await
            .unwrap();
            peer_addrs.push(srv.local_addr());
            server_handles.push(tokio::spawn(async move {
                let _ = srv.run().await;
            }));
        }

        // Distribute from Teacher using K=4 P2P Cut-Through Relay Tree (4 -> 16 -> 60)
        let report = distribute_file_p2p(
            &src_path,
            7001,
            "BaiTap_Tuan05",
            &peer_addrs,
            &psk,
            4,
            64 * 1024,
        )
        .await
        .unwrap();

        assert_eq!(report.total_peers, 80);
        assert_eq!(report.teacher_direct_peers, 4, "Teacher must only upload to 4 Tier-1 relays!");
        assert_eq!(report.tree_depth, 3, "80 peers with K=4 must complete in 3 hops");
        assert_eq!(report.total_chunks, 4);

        // Verify ALL 80 student servers received & verified the exact file
        let mut received_count = 0usize;
        while received_count < 80 {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(5), done_rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(ev.job_id, 7001);
            assert!(ev.saved_path.exists());
            received_count += 1;
        }
        assert_eq!(received_count, 80);

        // Spot-check deepest Tier-3 leaf (#80) matches byte-for-byte
        let leaf80 = tmp_root
            .join("student_80")
            .join("BaiTap_Tuan05")
            .join("DeThi_TinHoc.zip");
        assert_eq!(tokio::fs::read(&leaf80).await.unwrap(), payload);

        for h in server_handles {
            h.abort();
        }
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
    }

    #[tokio::test]
    async fn collect_80_submissions_respects_concurrency_cap_and_organizes_folders() {
        use crate::file_p2p::{upload_submission_file, TeacherCollectServer};
        use std::sync::atomic::Ordering;

        let psk = derive_classroom_psk("Lab01-Collect-Test");
        let tmp_root = std::env::temp_dir().join(format!(
            "classgrid_collect80_{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
        let submissions_dir = tmp_root.join("TeacherSubmissions");
        let student_src_dir = tmp_root.join("StudentWork");
        tokio::fs::create_dir_all(&student_src_dir).await.unwrap();

        // Teacher allows at most 4 concurrent student uploads to protect SSD/HDD I/O
        let collector = TeacherCollectServer::bind(
            "127.0.0.1:0".parse().unwrap(),
            submissions_dir.clone(),
            psk,
            4,
        )
        .await
        .unwrap();
        let collect_addr = collector.local_addr();
        let metrics = collector.metrics();
        let srv_handle = tokio::spawn(async move {
            let _ = collector.run().await;
        });

        // 80 students submit their assignment files simultaneously over Noise_XXpsk3
        let mut uploads = Vec::with_capacity(80);
        for i in 1..=80usize {
            let fpath = student_src_dir.join(format!("student_{i:02}_baitap.cpp"));
            let content = format!("// Submission from PC-{i:02}\nint main() {{ return {i}; }}\n");
            tokio::fs::write(&fpath, content.as_bytes()).await.unwrap();

            uploads.push(tokio::spawn(async move {
                upload_submission_file(
                    collect_addr,
                    &psk,
                    9001,
                    i as u64,
                    "2026-12-30_KiemTra",
                    &format!("ID-{i:02}"),
                    &format!("PC-{i:02}"),
                    &format!("HocSinh_{i:02}"),
                    0,
                    &fpath,
                    0,
                )
                .await
                .unwrap();
            }));
        }

        for u in uploads {
            u.await.unwrap();
        }

        assert_eq!(metrics.completed_files.load(Ordering::Relaxed), 80);
        assert_eq!(metrics.failed_files.load(Ordering::Relaxed), 0);
        let peak = metrics.peak_concurrent_uploads.load(Ordering::SeqCst);
        assert!(
            (1..=4).contains(&peak),
            "ConcurrencySemaphore must bound peak simultaneous disk writes to <= 4 (got {peak})"
        );

        // Verify auto-organized directory layout for PC-80
        let pc80_file = submissions_dir
            .join("2026-12-30_KiemTra")
            .join("PC-80_HocSinh_80")
            .join("student_80_baitap.cpp");
        assert!(pc80_file.exists());
        let text = tokio::fs::read_to_string(&pc80_file).await.unwrap();
        assert!(text.contains("return 80;"));

        srv_handle.abort();
        let _ = tokio::fs::remove_dir_all(&tmp_root).await;
    }

    #[tokio::test]
    async fn student_exhibit_relay_forwards_aead_and_honors_kill_switch() {
        use crate::exhibit_relay::StudentExhibitRelay;
        use std::sync::atomic::Ordering;
        use std::sync::Arc;
        use tokio::net::UdpSocket;

        let key = derive_media_session_key("Lab01-Exhibit", 99);
        let cipher = Arc::new(MediaShardCipher::new(&key));

        // Student X (source) + 3 Peer Students receiving the exhibit
        let student_x = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sx_addr = student_x.local_addr().unwrap();
        let p1 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let p2 = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let p3 = UdpSocket::bind("127.0.0.1:0").await.unwrap();

        // Include sx_addr in target list to prove ExhibitRelay automatically excludes echo loop!
        let all_targets = vec![
            sx_addr,
            p1.local_addr().unwrap(),
            p2.local_addr().unwrap(),
            p3.local_addr().unwrap(),
        ];

        let relay = StudentExhibitRelay::bind(
            "127.0.0.1:0".parse().unwrap(),
            sx_addr,
            all_targets,
            cipher.clone(),
        )
        .await
        .unwrap();
        let ingest_addr = relay.ingest_addr();
        let kill = relay.kill_switch_handle();
        let stats = relay.stats();
        let task = tokio::spawn(async move {
            let _ = relay.run().await;
        });

        // 1. Rogue unauthenticated packet is rejected
        student_x.send_to(b"forged-packet-data-12345678901234567890", ingest_addr).await.unwrap();

        // 2. Valid AEAD-sealed shard from Student X is relayed to P1, P2, P3 (NOT echoed to Student X)
        let pkt = BroadcastShardPacket {
            stream_id: 99,
            frame_id: 1,
            frame_kind: FrameKind::IdrKeyframe,
            shard_index: 0,
            data_shards: 1,
            parity_shards: 1,
            original_frame_len: 16,
            capture_ts_us: 1000,
            payload: vec![0x42; 16],
        };
        let sealed = cipher.seal_packet(&pkt).unwrap();
        student_x.send_to(&sealed, ingest_addr).await.unwrap();

        for peer in [&p1, &p2, &p3] {
            let mut buf = [0u8; 256];
            let (n, _) = tokio::time::timeout(std::time::Duration::from_secs(2), peer.recv_from(&mut buf))
                .await
                .unwrap()
                .unwrap();
            let opened = cipher.open_packet(&buf[..n]).unwrap();
            assert_eq!(opened, pkt);
        }

        assert_eq!(stats.packets_rejected_aead.load(Ordering::Relaxed), 1);
        assert_eq!(stats.packets_ingested.load(Ordering::Relaxed), 1);
        assert_eq!(stats.packets_fanned_out.load(Ordering::Relaxed), 3);

        // 3. Teacher trips instant Kill-Switch -> relay halts cleanly
        kill.store(true, Ordering::Release);
        tokio::time::timeout(std::time::Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn multi_room_filter_isolates_labs_and_backoff_staggers_reconnects() {
        use crate::reconnect::{ClassroomChannelFilter, ReconnectBackoff};
        use classgrid_proto::control::DiscoveryBeacon;

        let filter = ClassroomChannelFilter::new("LAB-01");
        let beacon_lab1 = DiscoveryBeacon {
            protocol_version: 1,
            classroom_id: "lab-01".into(),
            teacher_name: "Co Lan".into(),
            control_port: 49200,
            media_multicast_group: [239, 255, 42, 10],
            media_multicast_port: 49152,
        };
        let beacon_lab2 = DiscoveryBeacon {
            classroom_id: "LAB-02".into(),
            ..beacon_lab1.clone()
        };
        assert!(filter.matches_beacon(&beacon_lab1));
        assert!(!filter.matches_beacon(&beacon_lab2));

        let mut b1 = ReconnectBackoff::for_machine("PC-01", 250, 4000);
        let d1 = b1.next_delay();
        let d2 = b1.next_delay();
        assert!(d2 > d1, "exponential backoff must increase delay");
        b1.reset();
        assert_eq!(b1.next_delay(), d1);
    }

    #[test]
    fn multi_nic_selector_skips_vmware_and_picks_physical_ethernet() {
        use crate::nic_selector::{
            directed_broadcast_ipv4, select_best_lan_adapter, NetworkAdapterInfo,
        };
        let adapters = vec![
            NetworkAdapterInfo {
                name: "VMware Network Adapter VMnet8".into(),
                description: "VMware Virtual Ethernet".into(),
                ipv4: Ipv4Addr::new(192, 168, 232, 1),
                subnet_mask: Ipv4Addr::new(255, 255, 255, 0),
                is_up: true,
                is_ethernet: true,
            },
            NetworkAdapterInfo {
                name: "Wi-Fi".into(),
                description: "Intel Wi-Fi 6E AX211".into(),
                ipv4: Ipv4Addr::new(192, 168, 10, 44),
                subnet_mask: Ipv4Addr::new(255, 255, 255, 0),
                is_up: true,
                is_ethernet: false,
            },
            NetworkAdapterInfo {
                name: "Ethernet".into(),
                description: "Realtek PCIe GbE Family Controller".into(),
                ipv4: Ipv4Addr::new(192, 168, 1, 10),
                subnet_mask: Ipv4Addr::new(255, 255, 255, 0),
                is_up: true,
                is_ethernet: true,
            },
        ];

        let best = select_best_lan_adapter(&adapters).expect("must find physical LAN adapter");
        assert_eq!(best.name, "Ethernet");
        assert_eq!(
            directed_broadcast_ipv4(best.ipv4, best.subnet_mask),
            Ipv4Addr::new(192, 168, 1, 255)
        );
    }
}
