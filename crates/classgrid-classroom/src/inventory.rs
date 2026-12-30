//! Lab Hardware Inventory & Built-in LAN Diagnostic Analyzer (F15).
//! Flags low-disk student PCs (`< 5 GB free`), flaky Ethernet cables (`> 2% loss`),
//! detects 100Mbps vs 1Gbps switches, and exports Lab Inventory CSV for school IT admins.

use std::collections::BTreeMap;
use classgrid_proto::control::{BroadcastTransportMode, HardwareInventory, MulticastProbeReport};
use crate::attendance::csv_escape;

pub const LOW_DISK_THRESHOLD_GB: f32 = 5.0;
pub const FLAKY_PACKET_LOSS_PCT: f32 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct LabDiagnosticSummary {
    pub total_probed: usize,
    pub gigabit_pcs: usize,
    pub fast_ethernet_pcs: usize,
    pub multicast_delivery_pct: f32,
    pub avg_rtt_ms: f32,
    pub flaky_machines: Vec<(String, f32)>,
    pub recommended_mode: BroadcastTransportMode,
    pub low_disk_machines: Vec<(String, f32)>,
}

#[derive(Debug, Default)]
pub struct LabInventoryStore {
    machines: BTreeMap<String, HardwareInventory>,
}

impl LabInventoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, inv: HardwareInventory) {
        self.machines.insert(inv.machine_id.clone(), inv);
    }

    pub fn count(&self) -> usize {
        self.machines.len()
    }

    /// Finds machines with less than `LOW_DISK_THRESHOLD_GB` (5 GB) free disk space.
    pub fn low_disk_alerts(&self) -> Vec<(String, f32)> {
        self.machines
            .values()
            .filter(|m| m.disk_free_gb < LOW_DISK_THRESHOLD_GB)
            .map(|m| (m.computer_name.clone(), m.disk_free_gb))
            .collect()
    }

    /// Runs 1-click LAN Diagnostics across probe reports + collected hardware inventory.
    pub fn analyze_lan_health(
        &self,
        probe_reports: &BTreeMap<String, MulticastProbeReport>,
    ) -> LabDiagnosticSummary {
        let gigabit_pcs = self
            .machines
            .values()
            .filter(|m| m.nic_speed_mbps >= 1000)
            .count();
        let fast_ethernet_pcs = self.machines.len().saturating_sub(gigabit_pcs);

        let mut total_expected = 0u64;
        let mut total_received = 0u64;
        let mut rtt_sum = 0.0f32;
        let mut flaky = Vec::new();

        for (mid, rep) in probe_reports {
            total_expected += rep.expected_count as u64;
            total_received += rep.received_count as u64;
            rtt_sum += rep.avg_rtt_ms;
            if rep.expected_count > 0 {
                let loss_pct = (1.0 - (rep.received_count as f32 / rep.expected_count as f32)) * 100.0;
                if loss_pct > FLAKY_PACKET_LOSS_PCT {
                    flaky.push((mid.clone(), loss_pct));
                }
            }
        }

        let total_probed = probe_reports.len();
        let multicast_delivery_pct = if total_expected == 0 {
            0.0
        } else {
            (total_received as f32 * 100.0) / (total_expected as f32)
        };
        let avg_rtt_ms = if total_probed == 0 {
            0.0
        } else {
            rtt_sum / (total_probed as f32)
        };
        let recommended_mode = if multicast_delivery_pct >= 95.0 {
            BroadcastTransportMode::MulticastFec
        } else {
            BroadcastTransportMode::HierarchicalRelayTree
        };

        LabDiagnosticSummary {
            total_probed,
            gigabit_pcs,
            fast_ethernet_pcs,
            multicast_delivery_pct,
            avg_rtt_ms,
            flaky_machines: flaky,
            recommended_mode,
            low_disk_machines: self.low_disk_alerts(),
        }
    }

    /// Exports Lab IT Hardware Inventory as Excel-compatible UTF-8 BOM CSV.
    pub fn export_inventory_csv(&self) -> String {
        let mut out = String::from(
            "\u{FEFF}MachineID,ComputerName,CPU,RAM_MB,DiskFree_GB,DiskTotal_GB,NIC_Mbps,OS,AgentVersion\n",
        );
        for m in self.machines.values() {
            out.push_str(&format!(
                "{},{},{},{},{:.1},{:.1},{},{},{}\n",
                csv_escape(&m.machine_id),
                csv_escape(&m.computer_name),
                csv_escape(&m.cpu_model),
                m.ram_total_mb,
                m.disk_free_gb,
                m.disk_total_gb,
                m.nic_speed_mbps,
                csv_escape(&m.os_version),
                csv_escape(&m.agent_version),
            ));
        }
        out
    }
}
