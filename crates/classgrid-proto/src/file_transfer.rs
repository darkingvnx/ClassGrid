use std::net::SocketAddr;
use serde::{Deserialize, Serialize};

/// Default chunk size (512 KB) to balance LAN throughput and low RAM footprint on 80 clients.
pub const DEFAULT_CHUNK_SIZE: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntryMetadata {
    pub relative_path: String,
    pub total_bytes: u64,
    pub chunk_size: u32,
    pub total_chunks: u32,
    pub sha256_hex: String,
}

/// Control-channel messages coordinating 1-to-80 P2P Distribute and 80-to-1 Pull-Queue Collect.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileTransferControl {
    /// Teacher -> Student: announce a 1-to-80 file distribution job and this student's
    /// downstream P2P Relay Tree children (cut-through pipelining over Noise TCP).
    DistributeOffer {
        job_id: u64,
        destination_dir: String,
        file: FileEntryMetadata,
        relay_children: Vec<SocketAddr>,
    },
    /// Teacher -> Student: request student to scan submission directory and reply with manifest.
    CollectRequest {
        job_id: u64,
        session_name: String,
        source_dir: String,
        allowed_extensions: Vec<String>,
        max_total_bytes: u64,
    },
    /// Student -> Teacher: lightweight manifest of files ready to upload before slot assignment.
    CollectManifest {
        job_id: u64,
        machine_id: String,
        computer_name: String,
        student_name: String,
        files: Vec<FileEntryMetadata>,
    },
    /// Teacher -> Student: grant one of the bounded concurrent upload slots (4-6 max)
    /// pointing to the dedicated encrypted CollectServer endpoint (supports chunk resume).
    UploadTicketGrant {
        job_id: u64,
        ticket_id: u64,
        collect_addr: SocketAddr,
        file_index: u16,
        resume_from_chunk: u32,
    },
    /// Completion acknowledgement sent over Control Channel after atomic `.cgpart` rename.
    TransferComplete {
        job_id: u64,
        machine_id: String,
        verified_ok: bool,
        error: Option<String>,
    },
}

/// Chunk payload carried on the dedicated Noise-encrypted P2P Distribute / Collect TCP sockets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileChunkPacket {
    pub job_id: u64,
    pub file_index: u16,
    pub chunk_index: u32,
    pub chunk_sha256: [u8; 32],
    pub data: Vec<u8>,
}

/// Messages exchanged on the dedicated Noise-encrypted P2P file data streams
/// (kept separate from the Control Channel so large transfers never block Lock/RemoteInput).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum P2pFileStreamMessage {
    /// Sent first on a P2P Distribute TCP stream (`Teacher -> Tier1 -> Tier2 -> Tier3`).
    DistributeStart {
        job_id: u64,
        destination_dir: String,
        file: FileEntryMetadata,
        /// Full subtree relay routing map: `child_addr -> grandchildren_addrs` so every node
        /// knows who to forward chunks to in cut-through pipeline mode without extra roundtrips.
        subtree_routes: Vec<(SocketAddr, Vec<SocketAddr>)>,
    },
    /// Sent first on a Collect upload TCP stream (`Student -> Teacher CollectServer`).
    CollectStart {
        job_id: u64,
        ticket_id: u64,
        session_name: String,
        machine_id: String,
        computer_name: String,
        student_name: String,
        file_index: u16,
        file: FileEntryMetadata,
    },
    /// Verified 512 KB chunk with per-chunk SHA-256.
    Chunk(FileChunkPacket),
    /// End-of-file marker.
    EndOfFile {
        job_id: u64,
        file_index: u16,
    },
    /// Final acknowledgement from receiver after full-file SHA-256 + atomic rename.
    TransferAck {
        job_id: u64,
        verified_ok: bool,
        error: Option<String>,
    },
}
