use serde::{Deserialize, Serialize};

/// Default chunk size (512 KB) to balance throughput and low RAM footprint on 80 clients.
pub const DEFAULT_CHUNK_SIZE: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntryMetadata {
    pub relative_path: String,
    pub total_bytes: u64,
    pub chunk_size: u32,
    pub total_chunks: u32,
    pub sha256_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileTransferControl {
    /// Teacher -> Student: announce a file distribution job (1-to-80).
    DistributeOffer {
        job_id: u64,
        destination_dir: String,
        file: FileEntryMetadata,
    },
    /// Teacher -> Student: request student to scan submission directory and send manifest.
    CollectRequest {
        job_id: u64,
        session_name: String,
        source_dir: String,
        allowed_extensions: Vec<String>,
        max_total_bytes: u64,
    },
    /// Student -> Teacher: manifest of files ready to upload (lightweight, before upload slot).
    CollectManifest {
        job_id: u64,
        machine_id: String,
        computer_name: String,
        student_name: String,
        files: Vec<FileEntryMetadata>,
    },
    /// Teacher -> Student: grant one of the 4-6 concurrent upload slots (supports resume).
    UploadTicketGrant {
        job_id: u64,
        ticket_id: u64,
        resume_from_chunk: u32,
    },
    /// Chunk payload with per-chunk SHA-256 verification.
    FileChunk {
        job_id: u64,
        file_index: u16,
        chunk_index: u32,
        chunk_sha256: [u8; 32],
        data: Vec<u8>,
    },
    /// Completion acknowledgement after atomic `.cgpart` -> final file rename.
    TransferComplete {
        job_id: u64,
        machine_id: String,
        verified_ok: bool,
        error: Option<String>,
    },
}
