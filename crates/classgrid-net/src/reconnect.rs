//! Multi-Room Classroom Isolation & Zero-Touch Auto-Reconnect (F13).
//!
//! When a school has 3-4 computer labs on the same flat LAN subnet:
//! - `ClassroomChannelFilter` ensures Lab 01 Student PCs ONLY accept beacons matching
//!   their configured `ClassroomID` (case-insensitive) and never cross-connect to Lab 02.
//! - `ReconnectBackoff` provides bounded exponential backoff with deterministic per-machine
//!   jitter so 80 students smoothly re-attach after a Teacher laptop hot-swap without a
//!   thundering-herd TCP SYN storm.

use std::time::Duration;
use classgrid_proto::control::DiscoveryBeacon;

/// Filters LAN discovery beacons by assigned `ClassroomID`.
#[derive(Debug, Clone)]
pub struct ClassroomChannelFilter {
    expected_classroom_id: String,
}

impl ClassroomChannelFilter {
    pub fn new(classroom_id: impl Into<String>) -> Self {
        Self {
            expected_classroom_id: classroom_id.into().trim().to_string(),
        }
    }

    /// Returns `true` only if `beacon` belongs to this student's assigned lab room
    /// (or if `expected_classroom_id` is `"*"` wildcard).
    pub fn matches_beacon(&self, beacon: &DiscoveryBeacon) -> bool {
        if self.expected_classroom_id == "*" {
            return true;
        }
        beacon
            .classroom_id
            .trim()
            .eq_ignore_ascii_case(&self.expected_classroom_id)
    }
}

/// Bounded exponential backoff with deterministic per-machine jitter (250ms -> 5000ms).
#[derive(Debug, Clone)]
pub struct ReconnectBackoff {
    base_ms: u64,
    max_ms: u64,
    attempt: u32,
    jitter_ms: u64,
}

impl ReconnectBackoff {
    pub fn for_machine(machine_id: &str, base_ms: u64, max_ms: u64) -> Self {
        // Simple deterministic hash jitter in `0..250ms` so 80 machines stagger reconnects
        let hash: u64 = machine_id
            .bytes()
            .fold(1469598103934665603u64, |acc, b| acc.wrapping_mul(1099511628211) ^ (b as u64));
        Self {
            base_ms: base_ms.max(50),
            max_ms: max_ms.max(base_ms),
            attempt: 0,
            jitter_ms: hash % 250,
        }
    }

    pub fn next_delay(&mut self) -> Duration {
        let shift = self.attempt.min(6);
        let exp = self.base_ms.saturating_mul(1u64 << shift).min(self.max_ms);
        self.attempt = self.attempt.saturating_add(1);
        Duration::from_millis(exp.saturating_add(self.jitter_ms))
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}
