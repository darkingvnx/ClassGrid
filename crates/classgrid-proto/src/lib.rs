pub mod control;
pub mod file_transfer;
pub mod media;

use serde::{de::DeserializeOwned, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const FRAME_MAGIC: [u8; 4] = *b"CGRD";
pub const PROTOCOL_VERSION: u8 = 1;
/// Hard cap of 16 MiB per control frame to prevent malicious OOM allocations.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ProtoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid frame magic header")]
    InvalidMagic,
    #[error("unsupported protocol version: {0}")]
    UnsupportedVersion(u8),
    #[error("frame payload length {0} exceeds maximum allowed {MAX_FRAME_BYTES}")]
    FrameTooLarge(usize),
    #[error("CRC32 checksum mismatch (expected {expected:#x}, got {actual:#x})")]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("serialization error: {0}")]
    Codec(#[from] bincode::Error),
}

/// Encodes any serializable message into a framed byte buffer:
/// `[4B Magic "CGRD"][1B Version][4B Len BE][4B CRC32 BE][Payload]`
pub fn encode_frame<T: Serialize>(msg: &T) -> Result<Vec<u8>, ProtoError> {
    let payload = bincode::serialize(msg)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtoError::FrameTooLarge(payload.len()));
    }
    let crc = crc32fast::hash(&payload);
    let mut buf = Vec::with_capacity(13 + payload.len());
    buf.extend_from_slice(&FRAME_MAGIC);
    buf.push(PROTOCOL_VERSION);
    buf.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    buf.extend_from_slice(&crc.to_be_bytes());
    buf.extend_from_slice(&payload);
    Ok(buf)
}

/// Writes a length-prefixed, CRC32-verified frame asynchronously.
pub async fn write_frame<W, T>(writer: &mut W, msg: &T) -> Result<(), ProtoError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let frame = encode_frame(msg)?;
    writer.write_all(&frame).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads and verifies a length-prefixed, CRC32-checked frame asynchronously.
pub async fn read_frame<R, T>(reader: &mut R) -> Result<T, ProtoError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut header = [0u8; 13];
    reader.read_exact(&mut header).await?;

    if header[0..4] != FRAME_MAGIC {
        return Err(ProtoError::InvalidMagic);
    }
    if header[4] != PROTOCOL_VERSION {
        return Err(ProtoError::UnsupportedVersion(header[4]));
    }
    let len = u32::from_be_bytes(header[5..9].try_into().unwrap()) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtoError::FrameTooLarge(len));
    }
    let expected_crc = u32::from_be_bytes(header[9..13].try_into().unwrap());

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;

    let actual_crc = crc32fast::hash(&payload);
    if actual_crc != expected_crc {
        return Err(ProtoError::ChecksumMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }

    let msg = bincode::deserialize(&payload)?;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{ControlMessage, StudentCapabilities};
    use crate::media::{BroadcastShardPacket, FrameKind};

    #[tokio::test]
    async fn roundtrip_framed_control_message() {
        let msg = ControlMessage::Register {
            machine_id: "LAB01-PC42".to_string(),
            capabilities: StudentCapabilities {
                computer_name: "PC42".to_string(),
                os_version: "Windows 11 24H2".to_string(),
                mac_address: [0xAA, 0xBB, 0xCC, 0x11, 0x22, 0x33],
                nic_speed_mbps: 1000,
                cpu_cores: 4,
                ram_total_mb: 8192,
                has_hw_h264_decode: true,
                udp_media_port: 49210,
                file_p2p_port: 49211,
            },
        };

        let mut wire = Vec::new();
        write_frame(&mut wire, &msg).await.unwrap();

        let mut cursor = std::io::Cursor::new(wire);
        let decoded: ControlMessage = read_frame(&mut cursor).await.unwrap();
        assert_eq!(msg, decoded);
    }

    #[tokio::test]
    async fn detects_corrupted_crc() {
        let msg = ControlMessage::Heartbeat {
            machine_id: "PC01".into(),
            timestamp_ms: 123456,
            cpu_usage_pct: 2,
            ram_usage_mb: 14,
        };
        let mut wire = encode_frame(&msg).unwrap();
        let last = wire.len() - 1;
        wire[last] ^= 0xFF;

        let mut cursor = std::io::Cursor::new(wire);
        let err = read_frame::<_, ControlMessage>(&mut cursor)
            .await
            .unwrap_err();
        assert!(matches!(err, ProtoError::ChecksumMismatch { .. }));
    }

    #[test]
    fn roundtrip_media_shard_packet() {
        let pkt = BroadcastShardPacket {
            stream_id: 7,
            frame_id: 1024,
            frame_kind: FrameKind::IdrKeyframe,
            shard_index: 3,
            data_shards: 10,
            parity_shards: 4,
            original_frame_len: 12800,
            capture_ts_us: 987_654,
            payload: vec![0xAB; 1280],
        };
        let bytes = pkt.to_bytes();
        assert!(bytes.len() <= 1350, "must stay below Ethernet MTU");
        let parsed = BroadcastShardPacket::from_bytes(&bytes).unwrap();
        assert_eq!(pkt, parsed);
    }
}
