pub mod discovery;
pub mod file_engine;
pub mod multicast_fec;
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
}
