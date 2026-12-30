pub mod attendance;
pub mod engagement;
pub mod groups;
pub mod inventory;
pub mod persistence;

pub use attendance::{AttendanceEntry, AttendanceRegister};
pub use engagement::{
    ChatEntry, ClassroomCommsHub, HelpTicket, QuickPollSession, QuickPollSummary, RoomLayoutMap,
    SeatPosition,
};
pub use groups::StudentGroupManager;
pub use inventory::{LabDiagnosticSummary, LabInventoryStore};
pub use persistence::{
    default_classroom_presets, KnownMachineRecord, LabPersistentStore, PolicyPreset,
    RotatingAuditLog,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use classgrid_proto::control::{
        BroadcastTransportMode, HardwareInventory, MulticastProbeReport,
    };
    use super::*;

    #[test]
    fn attendance_register_tracks_students_and_exports_utf8_bom_csv() {
        let mut reg = AttendanceRegister::start_session("S2026-01", "Tin học 11A1");
        reg.record_sign_in(AttendanceEntry {
            machine_id: "LAB01-PC01".into(),
            computer_name: "PC-01".into(),
            student_name: "Nguyễn Minh Anh".into(),
            student_code: "HS1101".into(),
            class_name: "11A1".into(),
            signed_in_unix: 1_767_052_800,
        });
        assert_eq!(reg.signed_in_count(), 1);
        assert_eq!(reg.student_name_for("LAB01-PC01"), Some("Nguyễn Minh Anh"));

        let csv = reg.export_excel_csv();
        assert!(csv.starts_with('\u{FEFF}'), "must include UTF-8 BOM for Vietnamese Excel");
        assert!(csv.contains("Nguyễn Minh Anh"));
    }

    #[test]
    fn even_odd_exam_split_divides_80_pcs_cleanly() {
        let pcs: Vec<String> = (1..=80).map(|i| format!("PC-{i:02}")).collect();
        let mut mgr = StudentGroupManager::new();
        let (odd, even) = mgr.split_even_odd_exam_groups(&pcs);
        assert_eq!(odd.len(), 40);
        assert_eq!(even.len(), 40);
        assert_eq!(odd[0], "PC-01");
        assert_eq!(even[0], "PC-02");
    }

    #[test]
    fn help_queue_room_map_and_quick_poll_work_for_80_students() {
        // F7 Help Queue & Chat
        let mut hub = ClassroomCommsHub::new();
        hub.raise_hand("PC-07", "Em lỗi biên dịch dòng 42", 1000);
        hub.raise_hand("PC-23", "Không nộp được file", 2000);
        assert_eq!(hub.pending_hands().len(), 2);
        assert!(hub.resolve_hand("PC-07"));
        assert_eq!(hub.pending_hands().len(), 1);

        hub.append_chat(ChatEntry {
            channel_id: "PC-23".into(),
            sender_name: "Cô Lan".into(),
            text: "Em lưu file vào Desktop trước nhé".into(),
            timestamp_ms: 2500,
        });
        assert_eq!(hub.channel_messages("PC-23").len(), 1);

        // F8 Custom Room Map
        let pcs: Vec<String> = (1..=80).map(|i| format!("PC-{i:02}")).collect();
        let map = RoomLayoutMap::generate_lab_aisle_layout("LAB-01", "Phòng Lab 1", &pcs, 10, 5);
        assert_eq!(map.seats.len(), 80);
        let json = map.to_json().unwrap();
        let parsed = RoomLayoutMap::from_json(&json).unwrap();
        assert_eq!(map, parsed);

        // F9 Quick Poll (deduplicated per student)
        let mut poll = QuickPollSession::new(
            1,
            "Độ phức tạp của thuật toán tìm kiếm nhị phân là gì?",
            vec!["O(n)".into(), "O(log n)".into(), "O(n^2)".into()],
        );
        for i in 1..=80 {
            let opt = if i <= 60 { 1 } else { 0 };
            assert!(poll.submit_answer(format!("PC-{i:02}"), opt));
        }
        // PC-01 changes answer -> must update, NOT double-count!
        poll.submit_answer("PC-01", 1);
        let sum = poll.summarize();
        assert_eq!(sum.total_responses, 80);
        assert_eq!(sum.option_counts[1].1, 60);
        assert!((sum.option_counts[1].2 - 75.0).abs() < 0.01);
    }

    #[test]
    fn lab_inventory_flags_low_disk_and_flaky_ethernet_cables() {
        let mut store = LabInventoryStore::new();
        store.upsert(HardwareInventory {
            machine_id: "PC-01".into(),
            computer_name: "PC-01".into(),
            cpu_model: "Intel Core i5-12400".into(),
            ram_total_mb: 16384,
            disk_total_gb: 256.0,
            disk_free_gb: 112.5,
            os_version: "Windows 11".into(),
            nic_speed_mbps: 1000,
            mac_address: [0; 6],
            agent_version: "0.1.0".into(),
        });
        store.upsert(HardwareInventory {
            machine_id: "PC-42".into(),
            computer_name: "PC-42".into(),
            cpu_model: "Intel Core i3-6100".into(),
            ram_total_mb: 4096,
            disk_total_gb: 120.0,
            disk_free_gb: 2.3, // < 5GB low disk alert!
            os_version: "Windows 10".into(),
            nic_speed_mbps: 100,
            mac_address: [0; 6],
            agent_version: "0.1.0".into(),
        });

        let mut probes = BTreeMap::new();
        probes.insert(
            "PC-01".into(),
            MulticastProbeReport {
                probe_id: 1,
                received_count: 20,
                expected_count: 20,
                avg_rtt_ms: 0.4,
                cpu_idle_pct: 95,
            },
        );
        probes.insert(
            "PC-42".into(),
            MulticastProbeReport {
                probe_id: 1,
                received_count: 14, // 30% packet loss -> flaky cable!
                expected_count: 20,
                avg_rtt_ms: 4.2,
                cpu_idle_pct: 80,
            },
        );

        let diag = store.analyze_lan_health(&probes);
        assert_eq!(diag.gigabit_pcs, 1);
        assert_eq!(diag.fast_ethernet_pcs, 1);
        assert_eq!(diag.low_disk_machines, vec![("PC-42".into(), 2.3)]);
        assert_eq!(diag.flaky_machines.len(), 1);
        assert_eq!(diag.flaky_machines[0].0, "PC-42");
        assert_eq!(diag.recommended_mode, BroadcastTransportMode::HierarchicalRelayTree);
        assert!(store.export_inventory_csv().contains("Intel Core i5-12400"));
    }

    #[test]
    fn persistent_lab_store_saves_wol_roster_presets_and_rotates_audit_log() {
        let tmp_dir = std::env::temp_dir().join(format!("classgrid_persist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let store_path = tmp_dir.join("lab_state.json");

        let mut store = LabPersistentStore::new("LAB-01");
        assert!(store.find_preset("exam_programming").is_some());
        store.upsert_known_machine(KnownMachineRecord {
            machine_id: "LAB01-PC01".into(),
            computer_name: "PC-01".into(),
            mac_address: [0x02, 0x00, 0x43, 0x47, 0x01, 0x01],
            last_ip: "192.168.1.101".into(),
            last_seen_unix: 1_767_052_800,
        });
        store.save_atomic(&store_path).unwrap();

        let reloaded = LabPersistentStore::load_or_default(&store_path, "LAB-01").unwrap();
        assert_eq!(reloaded.known_machines.len(), 1);
        assert_eq!(reloaded.presets.len(), 3);

        // Rotating audit log strictly bounds file growth
        let log_path = tmp_dir.join("audit.log");
        let log = RotatingAuditLog::new(log_path.clone(), 2048); // half_cap = 1024 bytes
        for i in 0..40 {
            log.append_line(1_767_052_800 + i, "POLICY", "Blocked renamed chrome.exe via ETW")
                .unwrap();
        }
        let backup_path = tmp_dir.join("audit.log.1");
        assert!(backup_path.exists(), "audit log must rotate to .1 backup");
        assert!(std::fs::metadata(&log_path).unwrap().len() <= 2048);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
