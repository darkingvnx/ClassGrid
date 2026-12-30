//! Transport-Layer Encryption for ClassGrid LAN:
//! 1. **Control & File Channel (TCP):** `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s`
//!    - Mutual authentication + Perfect Forward Secrecy (X25519) + Classroom PSK binding.
//!    - Zero X.509 certificate expiration issues on offline lab PCs or Deep Freeze machines.
//!    - Lock-free full-duplex `SecureControlReader` / `SecureControlWriter` via `StatelessTransportState`.
//! 2. **Broadcast Media Channel (UDP Multicast / Relay Tree):** Stateless `ChaCha20-Poly1305` AEAD
//!    - Unique 96-bit nonce derived from `(stream_id, frame_id, shard_index, frame_kind)`.
//!    - 24-byte shard header authenticated as AAD (prevents spoofing/tampering).
//!    - Zero-transcoding Relay Nodes forward encrypted UDP shards without decrypting!

use std::sync::Arc;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use classgrid_proto::media::{BroadcastShardPacket, SHARD_HEADER_LEN};
use classgrid_proto::{encode_frame, MAX_FRAME_BYTES};
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use snow::{Builder, StatelessTransportState};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

/// Noise protocol pattern: Mutual Auth + X25519 + ChaCha20-Poly1305 + BLAKE2s + Classroom PSK.
pub const NOISE_PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
/// Maximum plaintext bytes per Noise transport chunk (strictly < 65535 - 16 tag - 1 flag).
const MAX_NOISE_CHUNK_PLAIN: usize = 60_000;
const NOISE_TAG_LEN: usize = 16;

#[derive(Debug, Error)]
pub enum CryptoTransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Noise protocol error: {0}")]
    Noise(#[from] snow::Error),
    #[error("protocol framing error: {0}")]
    Proto(#[from] classgrid_proto::ProtoError),
    #[error("serialization error: {0}")]
    Codec(#[from] bincode::Error),
    #[error("encrypted message exceeded max frame limit")]
    MessageTooLarge,
    #[error("AEAD decryption/authentication failed (wrong key or tampered packet)")]
    AeadFailed,
}

/// Derives a deterministic 32-byte Pre-Shared Classroom Key (PSK) from an admin classroom passphrase.
pub fn derive_classroom_psk(passphrase: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"ClassGrid-LAN-PSK-v1:");
    h.update(passphrase.as_bytes());
    h.finalize().into()
}

/// Derives a 32-byte Broadcast Media AEAD key from the classroom passphrase and `stream_id`.
pub fn derive_media_session_key(passphrase: &str, stream_id: u32) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"ClassGrid-Media-AEAD-v1:");
    h.update(passphrase.as_bytes());
    h.update(stream_id.to_be_bytes());
    h.finalize().into()
}

/// Lock-free encrypted TCP writer half of an established Noise session.
pub struct SecureControlWriter {
    writer: OwnedWriteHalf,
    state: Arc<StatelessTransportState>,
    send_nonce: u64,
}

/// Lock-free encrypted TCP reader half of an established Noise session.
pub struct SecureControlReader {
    reader: OwnedReadHalf,
    state: Arc<StatelessTransportState>,
    recv_nonce: u64,
}

/// Performs the 3-message `Noise_XXpsk3` client handshake (Student -> Teacher)
/// and returns full-duplex encrypted reader/writer halves.
pub async fn connect_noise_client(
    mut stream: TcpStream,
    classroom_psk: &[u8; 32],
) -> Result<(SecureControlReader, SecureControlWriter), CryptoTransportError> {
    let params: snow::params::NoiseParams = NOISE_PATTERN.parse()?;
    let builder = Builder::new(params);
    let local_kp = builder.generate_keypair()?;
    let mut hs = builder
        .local_private_key(&local_kp.private)?
        .psk(3, classroom_psk)?
        .build_initiator()?;

    let mut buf = vec![0u8; 65535];

    // -> e
    let n1 = hs.write_message(&[], &mut buf)?;
    write_u16_packet(&mut stream, &buf[..n1]).await?;

    // <- e, ee, s, es
    let msg2 = read_u16_packet(&mut stream).await?;
    hs.read_message(&msg2, &mut buf)?;

    // -> s, se, psk
    let n3 = hs.write_message(&[], &mut buf)?;
    write_u16_packet(&mut stream, &buf[..n3]).await?;

    let state = Arc::new(hs.into_stateless_transport_mode()?);
    let (reader, writer) = stream.into_split();
    Ok((
        SecureControlReader {
            reader,
            state: state.clone(),
            recv_nonce: 0,
        },
        SecureControlWriter {
            writer,
            state,
            send_nonce: 0,
        },
    ))
}

/// Performs the 3-message `Noise_XXpsk3` server handshake (Teacher <- Student)
/// and returns full-duplex encrypted reader/writer halves.
pub async fn accept_noise_server(
    mut stream: TcpStream,
    classroom_psk: &[u8; 32],
) -> Result<(SecureControlReader, SecureControlWriter), CryptoTransportError> {
    let params: snow::params::NoiseParams = NOISE_PATTERN.parse()?;
    let builder = Builder::new(params);
    let local_kp = builder.generate_keypair()?;
    let mut hs = builder
        .local_private_key(&local_kp.private)?
        .psk(3, classroom_psk)?
        .build_responder()?;

    let mut buf = vec![0u8; 65535];

    // <- e
    let msg1 = read_u16_packet(&mut stream).await?;
    hs.read_message(&msg1, &mut buf)?;

    // -> e, ee, s, es
    let n2 = hs.write_message(&[], &mut buf)?;
    write_u16_packet(&mut stream, &buf[..n2]).await?;

    // <- s, se, psk
    let msg3 = read_u16_packet(&mut stream).await?;
    hs.read_message(&msg3, &mut buf)?;

    let state = Arc::new(hs.into_stateless_transport_mode()?);
    let (reader, writer) = stream.into_split();
    Ok((
        SecureControlReader {
            reader,
            state: state.clone(),
            recv_nonce: 0,
        },
        SecureControlWriter {
            writer,
            state,
            send_nonce: 0,
        },
    ))
}

impl SecureControlWriter {
    /// Serializes, frames, chunks, and encrypts `msg` over the Noise ChaCha20-Poly1305 channel.
    pub async fn send<T: Serialize>(&mut self, msg: &T) -> Result<(), CryptoTransportError> {
        let framed = encode_frame(msg)?;
        let total_chunks = framed.len().div_ceil(MAX_NOISE_CHUNK_PLAIN).max(1);
        let mut cipher_buf = vec![0u8; MAX_NOISE_CHUNK_PLAIN + 1 + NOISE_TAG_LEN];

        for (idx, chunk) in framed.chunks(MAX_NOISE_CHUNK_PLAIN).enumerate() {
            let has_more = u8::from(idx + 1 < total_chunks);
            let mut plain = Vec::with_capacity(1 + chunk.len());
            plain.push(has_more);
            plain.extend_from_slice(chunk);

            let ct_len = self
                .state
                .write_message(self.send_nonce, &plain, &mut cipher_buf)?;
            self.send_nonce = self.send_nonce.checked_add(1).ok_or(CryptoTransportError::MessageTooLarge)?;

            self.writer.write_all(&(ct_len as u16).to_be_bytes()).await?;
            self.writer.write_all(&cipher_buf[..ct_len]).await?;
        }
        self.writer.flush().await?;
        Ok(())
    }
}

impl SecureControlReader {
    /// Decrypts, reassembles, verifies CRC32, and deserializes the next message.
    pub async fn recv<T: DeserializeOwned>(&mut self) -> Result<T, CryptoTransportError> {
        let mut assembled = Vec::new();
        let mut plain_buf = vec![0u8; MAX_NOISE_CHUNK_PLAIN + 1];

        loop {
            let mut len_b = [0u8; 2];
            self.reader.read_exact(&mut len_b).await?;
            let ct_len = u16::from_be_bytes(len_b) as usize;

            let mut cipher = vec![0u8; ct_len];
            self.reader.read_exact(&mut cipher).await?;

            let pt_len = self
                .state
                .read_message(self.recv_nonce, &cipher, &mut plain_buf)?;
            self.recv_nonce = self.recv_nonce.checked_add(1).ok_or(CryptoTransportError::MessageTooLarge)?;

            if pt_len == 0 {
                return Err(CryptoTransportError::AeadFailed);
            }
            let has_more = plain_buf[0] != 0;
            assembled.extend_from_slice(&plain_buf[1..pt_len]);
            if assembled.len() > MAX_FRAME_BYTES + 16 {
                return Err(CryptoTransportError::MessageTooLarge);
            }
            if !has_more {
                break;
            }
        }

        let mut cursor = std::io::Cursor::new(assembled);
        let msg = classgrid_proto::read_frame(&mut cursor).await?;
        Ok(msg)
    }
}

async fn write_u16_packet(stream: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    stream.write_all(&(data.len() as u16).to_be_bytes()).await?;
    stream.write_all(data).await?;
    stream.flush().await
}

async fn read_u16_packet(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut len_b = [0u8; 2];
    stream.read_exact(&mut len_b).await?;
    let len = u16::from_be_bytes(len_b) as usize;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Stateless ChaCha20-Poly1305 AEAD cipher for UDP Broadcast FEC shards (`1-to-80`).
/// - Tolerates arbitrary UDP packet loss and out-of-order delivery.
/// - Authenticates the 24-byte `BroadcastShardPacket` header as AAD so spoofed/corrupted
///   headers are dropped before reaching FEC or the H.264 decoder.
/// - Adds only 16 bytes overhead (`<= 1340 bytes` total, strictly below Ethernet MTU 1500).
pub struct MediaShardCipher {
    cipher: ChaCha20Poly1305,
}

impl MediaShardCipher {
    pub fn new(session_key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(Key::from_slice(session_key)),
        }
    }

    fn derive_nonce(pkt: &BroadcastShardPacket) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[0..4].copy_from_slice(&pkt.stream_id.to_be_bytes());
        nonce[4..8].copy_from_slice(&pkt.frame_id.to_be_bytes());
        nonce[8..10].copy_from_slice(&pkt.shard_index.to_be_bytes());
        nonce[10..12].copy_from_slice(&(pkt.frame_kind as u16).to_be_bytes());
        nonce
    }

    /// Encrypts `pkt` into an authenticated wire UDP datagram (`[24B Header][Ciphertext + 16B Tag]`).
    pub fn seal_packet(&self, pkt: &BroadcastShardPacket) -> Result<Vec<u8>, CryptoTransportError> {
        let raw = pkt.to_bytes();
        let header = &raw[..SHARD_HEADER_LEN];
        let nonce_bytes = Self::derive_nonce(pkt);
        let ciphertext = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &pkt.payload,
                    aad: header,
                },
            )
            .map_err(|_| CryptoTransportError::AeadFailed)?;

        let mut out = Vec::with_capacity(SHARD_HEADER_LEN + ciphertext.len());
        out.extend_from_slice(header);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Verifies AAD + Poly1305 tag and decrypts an incoming UDP datagram back into a `BroadcastShardPacket`.
    pub fn open_packet(&self, wire: &[u8]) -> Result<BroadcastShardPacket, CryptoTransportError> {
        if wire.len() < SHARD_HEADER_LEN + NOISE_TAG_LEN {
            return Err(CryptoTransportError::AeadFailed);
        }
        let header = &wire[..SHARD_HEADER_LEN];
        let mut pkt = BroadcastShardPacket::from_bytes(wire)
            .map_err(|_| CryptoTransportError::AeadFailed)?;
        let nonce_bytes = Self::derive_nonce(&pkt);

        let plaintext = self
            .cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &wire[SHARD_HEADER_LEN..],
                    aad: header,
                },
            )
            .map_err(|_| CryptoTransportError::AeadFailed)?;
        pkt.payload = plaintext;
        Ok(pkt)
    }
}
