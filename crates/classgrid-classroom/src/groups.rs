//! Student Group Manager & 1-Click Even/Odd Exam Splitter (F6).
//! Enables broadcasting to a single group or distributing Exam A to odd PCs and Exam B to even PCs.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct StudentGroupManager {
    groups: BTreeMap<String, BTreeSet<String>>,
}

impl StudentGroupManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_group(&mut self, group_name: impl Into<String>, machine_ids: Vec<String>) {
        self.groups
            .insert(group_name.into(), machine_ids.into_iter().collect());
    }

    pub fn members(&self, group_name: &str) -> Vec<String> {
        self.groups
            .get(group_name)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// 1-Click Anti-Cheating Exam Split: partitions an ordered list of classroom machines
    /// (e.g. `PC-01..PC-80`) into `("De_A_Le", odd_machines)` and `("De_B_Chan", even_machines)`.
    pub fn split_even_odd_exam_groups(&mut self, ordered_machine_ids: &[String]) -> (Vec<String>, Vec<String>) {
        let mut odd = Vec::new();
        let mut even = Vec::new();
        for (idx, id) in ordered_machine_ids.iter().enumerate() {
            if idx % 2 == 0 {
                odd.push(id.clone()); // 1st, 3rd, 5th (PC-01, PC-03, ...)
            } else {
                even.push(id.clone()); // 2nd, 4th, 6th (PC-02, PC-04, ...)
            }
        }
        self.set_group("De_A_Le", odd.clone());
        self.set_group("De_B_Chan", even.clone());
        (odd, even)
    }

    pub fn group_names(&self) -> Vec<String> {
        self.groups.keys().cloned().collect()
    }
}
