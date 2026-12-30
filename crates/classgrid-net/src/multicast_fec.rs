use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use classgrid_proto::media::{BroadcastShardPacket, FrameKind, MAX_SHARD_PAYLOAD};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FecError {
    #[error("empty frame payload")]
    EmptyPayload,
    #[error("reed-solomon encoding/decoding failed: {0}")]
    ReedSolomon(String),
    #[error("insufficient shards received ({received} < {required})")]
    InsufficientShards { received: usize, required: usize },
}

/// FEC redundancy configuration: higher parity for IDR Keyframes to eliminate
/// black-screen incidents when UDP packets drop on cheap classroom switches.
#[derive(Debug, Clone, Copy)]
pub struct FecProfile {
    pub p_frame_parity_pct: u16,
    pub idr_parity_pct: u16,
    pub max_shard_payload: usize,
}

impl Default for FecProfile {
    fn default() -> Self {
        Self {
            p_frame_parity_pct: 20, // ~RS(10, 2) -> tolerates 20% packet loss
            idr_parity_pct: 40,     // ~RS(10, 4) -> tolerates ~28% packet loss on IDR
            max_shard_payload: MAX_SHARD_PAYLOAD, // 1300 bytes (even, < MTU 1500)
        }
    }
}

/// Splits an encoded video/sharp-text frame into equal-length data shards
/// and generates SIMD-accelerated Reed-Solomon parity shards.
pub fn encode_frame_fec(
    stream_id: u32,
    frame_id: u32,
    frame_kind: FrameKind,
    frame_bytes: &[u8],
    capture_ts_us: u32,
    profile: FecProfile,
) -> Result<Vec<BroadcastShardPacket>, FecError> {
    if frame_bytes.is_empty() {
        return Err(FecError::EmptyPayload);
    }

    let max_payload = (profile.max_shard_payload / 2) * 2; // enforce even length
    let data_shards = frame_bytes.len().div_ceil(max_payload).max(1);
    let raw_shard_len = frame_bytes.len().div_ceil(data_shards).max(2);
    // `reed-solomon-simd` requires even shard byte lengths.
    let shard_len = (raw_shard_len + 1) & !1;

    let parity_pct = match frame_kind {
        FrameKind::IdrKeyframe | FrameKind::SharpTextTile => profile.idr_parity_pct,
        FrameKind::DeltaPFrame | FrameKind::MulticastProbe | FrameKind::AudioOpus => {
            profile.p_frame_parity_pct
        }
    };
    let parity_shards = ((data_shards * parity_pct as usize).div_ceil(100)).max(1);

    let mut original: Vec<Vec<u8>> = Vec::with_capacity(data_shards);
    for i in 0..data_shards {
        let start = i * shard_len;
        let end = (start + shard_len).min(frame_bytes.len());
        let mut shard = vec![0u8; shard_len];
        if start < frame_bytes.len() {
            shard[..(end - start)].copy_from_slice(&frame_bytes[start..end]);
        }
        original.push(shard);
    }

    let recovery = reed_solomon_simd::encode(data_shards, parity_shards, &original)
        .map_err(|e| FecError::ReedSolomon(format!("{e:?}")))?;

    let mut packets = Vec::with_capacity(data_shards + parity_shards);
    for (idx, shard) in original.into_iter().enumerate() {
        packets.push(BroadcastShardPacket {
            stream_id,
            frame_id,
            frame_kind,
            shard_index: idx as u16,
            data_shards: data_shards as u16,
            parity_shards: parity_shards as u16,
            original_frame_len: frame_bytes.len() as u32,
            capture_ts_us,
            payload: shard,
        });
    }
    for (r_idx, shard) in recovery.into_iter().enumerate() {
        packets.push(BroadcastShardPacket {
            stream_id,
            frame_id,
            frame_kind,
            shard_index: (data_shards + r_idx) as u16,
            data_shards: data_shards as u16,
            parity_shards: parity_shards as u16,
            original_frame_len: frame_bytes.len() as u32,
            capture_ts_us,
            payload: shard,
        });
    }

    Ok(packets)
}

/// Completed frame reconstructed from received UDP FEC shards.
#[derive(Debug, Clone)]
pub struct ReassembledFrame {
    pub stream_id: u32,
    pub frame_id: u32,
    pub frame_kind: FrameKind,
    pub capture_ts_us: u32,
    pub used_fec_recovery: bool,
    pub payload: Vec<u8>,
}

struct FrameAssemblyState {
    stream_id: u32,
    frame_kind: FrameKind,
    data_shards: usize,
    parity_shards: usize,
    original_frame_len: usize,
    capture_ts_us: u32,
    received_original: HashMap<usize, Vec<u8>>,
    received_recovery: HashMap<usize, Vec<u8>>,
    completed: bool,
    first_seen: Instant,
}

/// Sliding-window FEC reassembler for a Student broadcast receiver.
/// Automatically recovers lost shards via Reed-Solomon without sending NACKs
/// unless packet loss exceeds FEC capacity.
pub struct FecFrameReassembler {
    inflight: BTreeMap<u32, FrameAssemblyState>,
    max_inflight_frames: usize,
    pub total_frames_ok: u64,
    pub total_frames_recovered_by_fec: u64,
    pub total_frames_dropped: u64,
}

impl FecFrameReassembler {
    pub fn new(max_inflight_frames: usize) -> Self {
        Self {
            inflight: BTreeMap::new(),
            max_inflight_frames: max_inflight_frames.max(4),
            total_frames_ok: 0,
            total_frames_recovered_by_fec: 0,
            total_frames_dropped: 0,
        }
    }

    /// Ingests an incoming UDP shard. Returns `Some(ReassembledFrame)` as soon as
    /// enough shards (`>= data_shards`) have arrived to reconstruct the full frame.
    pub fn push_shard(&mut self, pkt: BroadcastShardPacket) -> Result<Option<ReassembledFrame>, FecError> {
        // Evict stale old frames if sliding window overflows
        while self.inflight.len() > self.max_inflight_frames {
            if let Some((&oldest_id, _)) = self.inflight.iter().next() {
                if let Some(evicted) = self.inflight.remove(&oldest_id) {
                    if !evicted.completed {
                        self.total_frames_dropped += 1;
                    }
                }
            }
        }

        let state = self.inflight.entry(pkt.frame_id).or_insert_with(|| FrameAssemblyState {
            stream_id: pkt.stream_id,
            frame_kind: pkt.frame_kind,
            data_shards: pkt.data_shards as usize,
            parity_shards: pkt.parity_shards as usize,
            original_frame_len: pkt.original_frame_len as usize,
            capture_ts_us: pkt.capture_ts_us,
            received_original: HashMap::new(),
            received_recovery: HashMap::new(),
            completed: false,
            first_seen: Instant::now(),
        });

        if state.completed {
            return Ok(None);
        }

        let idx = pkt.shard_index as usize;
        if idx < state.data_shards {
            state.received_original.entry(idx).or_insert(pkt.payload);
        } else {
            let rec_idx = idx - state.data_shards;
            if rec_idx < state.parity_shards {
                state.received_recovery.entry(rec_idx).or_insert(pkt.payload);
            }
        }

        let total_received = state.received_original.len() + state.received_recovery.len();
        if total_received < state.data_shards {
            return Ok(None);
        }

        // Fast path: all original data shards arrived intact (zero FEC decode CPU!)
        let used_fec = state.received_original.len() < state.data_shards;
        let restored = if used_fec {
            reed_solomon_simd::decode(
                state.data_shards,
                state.parity_shards,
                state.received_original.iter().map(|(&i, v)| (i, v.as_slice())),
                state.received_recovery.iter().map(|(&i, v)| (i, v.as_slice())),
            )
            .map_err(|e| FecError::ReedSolomon(format!("{e:?}")))?
        } else {
            BTreeMap::new()
        };

        let mut frame_buf = Vec::with_capacity(state.original_frame_len);
        for i in 0..state.data_shards {
            let shard = state
                .received_original
                .get(&i)
                .or_else(|| restored.get(&i))
                .ok_or(FecError::InsufficientShards {
                    received: total_received,
                    required: state.data_shards,
                })?;
            frame_buf.extend_from_slice(shard);
        }
        frame_buf.truncate(state.original_frame_len);
        state.completed = true;

        let out = ReassembledFrame {
            stream_id: state.stream_id,
            frame_id: pkt.frame_id,
            frame_kind: state.frame_kind,
            capture_ts_us: state.capture_ts_us,
            used_fec_recovery: used_fec,
            payload: frame_buf,
        };

        self.total_frames_ok += 1;
        if used_fec {
            self.total_frames_recovered_by_fec += 1;
        }
        Ok(Some(out))
    }

    /// Expires frames older than `max_age` so memory stays strictly bounded.
    pub fn expire_stale(&mut self, max_age: Duration) -> usize {
        let now = Instant::now();
        let stale_ids: Vec<u32> = self
            .inflight
            .iter()
            .filter(|(_, s)| now.duration_since(s.first_seen) > max_age)
            .map(|(&id, _)| id)
            .collect();
        let mut dropped = 0;
        for id in stale_ids {
            if let Some(evicted) = self.inflight.remove(&id) {
                if !evicted.completed {
                    self.total_frames_dropped += 1;
                    dropped += 1;
                }
            }
        }
        dropped
    }
}

/// Token-Bucket UDP Packet Pacer:
/// Spreads a 100+ packet IDR Keyframe burst evenly across 8-12ms instead of
/// dumping it in 0.1ms and overflowing 64KB buffers on cheap 100Mbps switches.
pub struct TokenBucketPacer {
    bytes_per_sec: f64,
    burst_bytes: f64,
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucketPacer {
    pub fn new_mbps(rate_mbps: f64, burst_kb: f64) -> Self {
        let bytes_per_sec = (rate_mbps * 1_000_000.0) / 8.0;
        let burst_bytes = (burst_kb * 1024.0).max(1500.0);
        Self {
            bytes_per_sec,
            burst_bytes,
            tokens: burst_bytes,
            last_refill: Instant::now(),
        }
    }

    /// Computes how long to wait before sending `packet_bytes` to stay within the paced budget.
    pub fn reserve(&mut self, packet_bytes: usize) -> Duration {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.last_refill = now;
        self.tokens = (self.tokens + elapsed * self.bytes_per_sec).min(self.burst_bytes);

        let needed = packet_bytes as f64;
        if self.tokens >= needed {
            self.tokens -= needed;
            Duration::ZERO
        } else {
            let deficit = needed - self.tokens;
            self.tokens = 0.0;
            Duration::from_secs_f64(deficit / self.bytes_per_sec)
        }
    }
}
