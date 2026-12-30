//! Help Request Queue, 2-Way Chat (F7), Custom Room Seating Map (F8), and Quick Poll Engine (F9).

use std::collections::{BTreeMap, HashMap, VecDeque};
use serde::{Deserialize, Serialize};

// ---- F7: Help Queue & 2-Way Chat ----

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HelpTicket {
    pub machine_id: String,
    pub topic: String,
    pub raised_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatEntry {
    pub channel_id: String,
    pub sender_name: String,
    pub text: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Default)]
pub struct ClassroomCommsHub {
    help_queue: VecDeque<HelpTicket>,
    chat_logs: HashMap<String, Vec<ChatEntry>>,
}

impl ClassroomCommsHub {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or updates a student's raised hand in FIFO order.
    pub fn raise_hand(&mut self, machine_id: impl Into<String>, topic: impl Into<String>, ts_ms: u64) {
        let mid = machine_id.into();
        if let Some(existing) = self.help_queue.iter_mut().find(|t| t.machine_id == mid) {
            existing.topic = topic.into();
            existing.raised_at_ms = ts_ms;
            return;
        }
        self.help_queue.push_back(HelpTicket {
            machine_id: mid,
            topic: topic.into(),
            raised_at_ms: ts_ms,
        });
    }

    pub fn resolve_hand(&mut self, machine_id: &str) -> bool {
        let before = self.help_queue.len();
        self.help_queue.retain(|t| t.machine_id != machine_id);
        self.help_queue.len() < before
    }

    pub fn pending_hands(&self) -> Vec<HelpTicket> {
        self.help_queue.iter().cloned().collect()
    }

    pub fn append_chat(&mut self, entry: ChatEntry) {
        let log = self.chat_logs.entry(entry.channel_id.clone()).or_default();
        if log.len() >= 500 {
            log.remove(0);
        }
        log.push(entry);
    }

    pub fn channel_messages(&self, channel_id: &str) -> &[ChatEntry] {
        self.chat_logs
            .get(channel_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

// ---- F8: Custom Room Seating Plan Map ----

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeatPosition {
    pub machine_id: String,
    /// Normalized room map coordinates `[0.0 .. 1.0]`.
    pub x: f32,
    pub y: f32,
    pub row_label: String,
    pub desk_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoomLayoutMap {
    pub room_id: String,
    pub room_name: String,
    pub seats: Vec<SeatPosition>,
}

impl RoomLayoutMap {
    /// Generates a realistic physical lab seating layout (e.g. 80 PCs in 8 rows x 10 cols
    /// with a center walking aisle after column 5).
    pub fn generate_lab_aisle_layout(
        room_id: impl Into<String>,
        room_name: impl Into<String>,
        machine_ids: &[String],
        cols_per_row: usize,
        aisle_after_col: usize,
    ) -> Self {
        let cols = cols_per_row.max(1);
        let rows = machine_ids.len().div_ceil(cols).max(1);
        let mut seats = Vec::with_capacity(machine_ids.len());

        for (idx, mid) in machine_ids.iter().enumerate() {
            let r = idx / cols;
            let c = idx % cols;
            let aisle_gap = if aisle_after_col > 0 && c >= aisle_after_col {
                0.08
            } else {
                0.0
            };
            let x = 0.05 + (c as f32 / (cols as f32)) * 0.82 + aisle_gap;
            let y = 0.08 + (r as f32 / (rows as f32)) * 0.84;
            seats.push(SeatPosition {
                machine_id: mid.clone(),
                x: x.clamp(0.0, 0.98),
                y: y.clamp(0.0, 0.98),
                row_label: format!("Day {}", r + 1),
                desk_label: format!("Ban {}", c + 1),
            });
        }

        Self {
            room_id: room_id.into(),
            room_name: room_name.into(),
            seats,
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

// ---- F9: 1-Click Quick Poll / Mini Quiz ----

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickPollSummary {
    pub poll_id: u32,
    pub question: String,
    pub total_responses: usize,
    pub option_counts: Vec<(String, usize, f32)>,
}

#[derive(Debug, Clone)]
pub struct QuickPollSession {
    poll_id: u32,
    question: String,
    options: Vec<String>,
    /// Deduplicated per `machine_id` so a student cannot vote twice.
    answers: BTreeMap<String, usize>,
}

impl QuickPollSession {
    pub fn new(poll_id: u32, question: impl Into<String>, options: Vec<String>) -> Self {
        Self {
            poll_id,
            question: question.into(),
            options,
            answers: BTreeMap::new(),
        }
    }

    pub fn submit_answer(&mut self, machine_id: impl Into<String>, option_index: u8) -> bool {
        let idx = option_index as usize;
        if idx >= self.options.len() {
            return false;
        }
        self.answers.insert(machine_id.into(), idx);
        true
    }

    pub fn summarize(&self) -> QuickPollSummary {
        let total = self.answers.len();
        let mut counts = vec![0usize; self.options.len()];
        for &opt_idx in self.answers.values() {
            if opt_idx < counts.len() {
                counts[opt_idx] += 1;
            }
        }
        let option_counts = self
            .options
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let c = counts[i];
                let pct = if total == 0 {
                    0.0
                } else {
                    (c as f32 * 100.0) / (total as f32)
                };
                (label.clone(), c, pct)
            })
            .collect();

        QuickPollSummary {
            poll_id: self.poll_id,
            question: self.question.clone(),
            total_responses: total,
            option_counts,
        }
    }
}
