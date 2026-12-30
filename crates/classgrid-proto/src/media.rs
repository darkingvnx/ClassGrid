use serde::{Deserialize, Serialize};

/// Compact UDP shard packet header size (24 bytes fixed) so every UDP datagram
/// stays strictly below Ethernet MTU 1500 bytes (target <= 1350 bytes total).
pub const SHARD_HEADER_LEN: usize = 24;
pub const MAX_SHARD_PAYLOAD: usize = 1300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum FrameKind {
    /// H.264/HEVC IDR Keyframe (receives higher Reed-Solomon parity, e.g., RS(10,4)).
    IdrKeyframe = 1,
    /// Inter-frame (P-frame, standard FEC parity, e.g., RS(10,2)).
    DeltaPFrame = 2,
    /// Hybrid Sharp-Text lossless refine tile emitted after motion stops > 400ms.
    SharpTextTile = 3,
    /// Active LAN Multicast Probe packet sent before starting a broadcast.
    MulticastProbe = 4,
    /// Synchronized Opus audio frame (48 kHz, 20ms, 32-64 kbps) riding the unified FEC/AEAD stream.
    AudioOpus = 5,
}

impl TryFrom<u8> for FrameKind {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::IdrKeyframe),
            2 => Ok(Self::DeltaPFrame),
            3 => Ok(Self::SharpTextTile),
            4 => Ok(Self::MulticastProbe),
            5 => Ok(Self::AudioOpus),
            _ => Err("unknown frame kind"),
        }
    }
}

/// Fixed-layout UDP packet carrying a single Reed-Solomon data or parity shard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastShardPacket {
    pub stream_id: u32,
    pub frame_id: u32,
    pub frame_kind: FrameKind,
    /// Shard index: `0..data_shards` are original data shards;
    /// `data_shards..(data_shards + parity_shards)` are RS parity shards.
    pub shard_index: u16,
    pub data_shards: u16,
    pub parity_shards: u16,
    /// Total original encoded frame length in bytes (used to trim padding after FEC).
    pub original_frame_len: u32,
    /// Capture timestamp in microseconds (truncated to u32 wrap-around for latency metrics).
    pub capture_ts_us: u32,
    pub payload: Vec<u8>,
}

impl BroadcastShardPacket {
    /// Encodes header + payload into a single contiguous UDP datagram buffer.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(SHARD_HEADER_LEN + self.payload.len());
        out.extend_from_slice(&self.stream_id.to_be_bytes());
        out.extend_from_slice(&self.frame_id.to_be_bytes());
        out.push(self.frame_kind as u8);
        out.push(0u8); // reserved flags
        out.extend_from_slice(&self.shard_index.to_be_bytes());
        out.extend_from_slice(&self.data_shards.to_be_bytes());
        out.extend_from_slice(&self.parity_shards.to_be_bytes());
        out.extend_from_slice(&self.original_frame_len.to_be_bytes());
        out.extend_from_slice(&self.capture_ts_us.to_be_bytes());
        out.extend_from_slice(&self.payload);
        out
    }

    /// Decodes a UDP datagram back into a `BroadcastShardPacket`.
    pub fn from_bytes(buf: &[u8]) -> Result<Self, &'static str> {
        if buf.len() < SHARD_HEADER_LEN {
            return Err("shard packet shorter than fixed header");
        }
        let stream_id = u32::from_be_bytes(buf[0..4].try_into().unwrap());
        let frame_id = u32::from_be_bytes(buf[4..8].try_into().unwrap());
        let frame_kind = FrameKind::try_from(buf[8])?;
        let shard_index = u16::from_be_bytes(buf[10..12].try_into().unwrap());
        let data_shards = u16::from_be_bytes(buf[12..14].try_into().unwrap());
        let parity_shards = u16::from_be_bytes(buf[14..16].try_into().unwrap());
        let original_frame_len = u32::from_be_bytes(buf[16..20].try_into().unwrap());
        let capture_ts_us = u32::from_be_bytes(buf[20..24].try_into().unwrap());
        let payload = buf[SHARD_HEADER_LEN..].to_vec();

        Ok(Self {
            stream_id,
            frame_id,
            frame_kind,
            shard_index,
            data_shards,
            parity_shards,
            original_frame_len,
            capture_ts_us,
            payload,
        })
    }
}
