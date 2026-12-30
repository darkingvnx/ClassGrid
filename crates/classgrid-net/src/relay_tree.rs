use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;

use classgrid_proto::control::{
    BroadcastTransportMode, MulticastProbeReport, RelayAssignment, StudentCapabilities,
};

/// Peer metadata used to score and elect Tier-1 / Tier-2 Relay Nodes.
#[derive(Debug, Clone)]
pub struct RelayPeer {
    pub machine_id: String,
    pub media_addr: SocketAddr,
    pub capabilities: StudentCapabilities,
    pub avg_rtt_ms: f32,
    pub cpu_idle_pct: u8,
}

impl RelayPeer {
    /// Higher score = better candidate for Tier-1 Super-Node relay.
    /// Favors 1Gbps NIC, low RTT, high idle CPU, and more cores.
    pub fn relay_score(&self) -> i64 {
        let nic_score = if self.capabilities.nic_speed_mbps >= 1000 {
            10_000
        } else {
            1_000
        };
        let cpu_score = (self.cpu_idle_pct as i64) * 50;
        let core_score = (self.capabilities.cpu_cores as i64) * 100;
        let rtt_penalty = (self.avg_rtt_ms * 100.0) as i64;
        nic_score + cpu_score + core_score - rtt_penalty
    }
}

/// Decision output from the Active LAN Multicast Probe.
#[derive(Debug, Clone)]
pub struct BroadcastTransportDecision {
    pub mode: BroadcastTransportMode,
    pub multicast_delivery_ratio: f32,
    /// Students that failed multicast even when the lab as a whole passed (e.g. Wi-Fi client).
    pub unicast_fallback_peers: Vec<String>,
}

/// Evaluates `MulticastProbeReport`s from connected Students to decide whether to use
/// Mode A (UDP Multicast + FEC) or automatically fallback to Mode B (Hierarchical Relay Tree).
pub fn evaluate_lan_probe(
    reports: &HashMap<String, MulticastProbeReport>,
    total_students: usize,
) -> BroadcastTransportDecision {
    if total_students == 0 || reports.is_empty() {
        return BroadcastTransportDecision {
            mode: BroadcastTransportMode::HierarchicalRelayTree,
            multicast_delivery_ratio: 0.0,
            unicast_fallback_peers: Vec::new(),
        };
    }

    let mut healthy_multicast = 0usize;
    let mut fallback_peers = Vec::new();

    for (machine_id, r) in reports {
        let ratio = if r.expected_count == 0 {
            0.0
        } else {
            r.received_count as f32 / r.expected_count as f32
        };
        if ratio >= 0.90 {
            healthy_multicast += 1;
        } else {
            fallback_peers.push(machine_id.clone());
        }
    }

    let overall_ratio = healthy_multicast as f32 / total_students as f32;
    let mode = if overall_ratio >= 0.95 {
        BroadcastTransportMode::MulticastFec
    } else {
        BroadcastTransportMode::HierarchicalRelayTree
    };

    BroadcastTransportDecision {
        mode,
        multicast_delivery_ratio: overall_ratio,
        unicast_fallback_peers: fallback_peers,
    }
}

/// Complete planned Relay Tree topology for Mode B (e.g. 80 students in 3 hops, fan-out K=5).
#[derive(Debug, Clone)]
pub struct RelayTreePlan {
    pub stream_id: u32,
    pub fanout: usize,
    pub teacher_direct_children: Vec<SocketAddr>,
    pub assignments: HashMap<String, RelayAssignment>,
    pub max_depth: u8,
}

/// Builds a balanced K-ary Hierarchical Relay Tree (`K = 4..6`, default 5):
/// - Teacher pushes at most `K` streams (e.g. 5 × 4.6 Mbps = 23 Mbps -> safe on 100Mbps switch!).
/// - Tier-1 Super-Nodes (best 5 PCs) forward raw UDP FEC shards to Tier-2 (up to 25 PCs).
/// - Tier-2 Relay-Nodes forward to Tier-3 Leaf-Nodes (up to 125 PCs -> easily covers 80-150 PCs).
pub fn build_relay_tree(
    stream_id: u32,
    teacher_media_addr: SocketAddr,
    peers: &[RelayPeer],
    fanout: usize,
) -> RelayTreePlan {
    let fanout = fanout.clamp(2, 8);
    let mut sorted = peers.to_vec();
    sorted.sort_by_key(|p| std::cmp::Reverse(p.relay_score()));

    let mut assignments: HashMap<String, RelayAssignment> = HashMap::new();
    let mut teacher_direct_children = Vec::new();
    let mut max_depth = 0u8;

    // BFS queue of `(parent_machine_id_or_none_for_teacher, parent_addr, parent_tier, remaining_slots)`
    let mut queue: VecDeque<(Option<String>, SocketAddr, u8, usize)> = VecDeque::new();
    queue.push_back((None, teacher_media_addr, 0, fanout));

    for peer in sorted {
        // Find next parent with an available fanout slot
        let (parent_id, parent_addr, parent_tier) = loop {
            let front = queue.front_mut().expect("tree queue cannot be empty");
            if front.3 > 0 {
                front.3 -= 1;
                let info = (front.0.clone(), front.1, front.2);
                if front.3 == 0 {
                    queue.pop_front();
                }
                break info;
            } else {
                queue.pop_front();
            }
        };

        let my_tier = parent_tier + 1;
        max_depth = max_depth.max(my_tier);

        if let Some(pid) = parent_id {
            if let Some(parent_assign) = assignments.get_mut(&pid) {
                parent_assign.children_addrs.push(peer.media_addr);
            }
        } else {
            teacher_direct_children.push(peer.media_addr);
        }

        assignments.insert(
            peer.machine_id.clone(),
            RelayAssignment {
                stream_id,
                tier: my_tier,
                parent_addr: Some(parent_addr),
                children_addrs: Vec::new(),
            },
        );

        queue.push_back((Some(peer.machine_id), peer.media_addr, my_tier, fanout));
    }

    RelayTreePlan {
        stream_id,
        fanout,
        teacher_direct_children,
        assignments,
        max_depth,
    }
}

/// Self-Healing Rebalancer: removes failed Relay Nodes and immediately computes
/// a fresh balanced tree without those nodes (executed in < 1ms for 80-200 nodes).
pub fn rebalance_after_node_loss(
    stream_id: u32,
    teacher_media_addr: SocketAddr,
    all_peers: &[RelayPeer],
    failed_machine_ids: &[String],
    fanout: usize,
) -> RelayTreePlan {
    let healthy: Vec<RelayPeer> = all_peers
        .iter()
        .filter(|p| !failed_machine_ids.contains(&p.machine_id))
        .cloned()
        .collect();
    build_relay_tree(stream_id, teacher_media_addr, &healthy, fanout)
}
