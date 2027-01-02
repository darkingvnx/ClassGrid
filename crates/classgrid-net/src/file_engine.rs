use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::fs::{self, File};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Debug, Error)]
pub enum FileEngineError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SHA-256 chunk checksum mismatch at chunk {chunk_index}")]
    ChunkChecksumMismatch { chunk_index: u32 },
    #[error("final file SHA-256 mismatch (expected {expected}, got {actual})")]
    FileChecksumMismatch { expected: String, actual: String },
}

/// Bounds concurrent uploads/downloads (e.g., max 4-6 students uploading simultaneously)
/// so Teacher's SSD/HDD writes sequentially without disk thrashing or RAM spikes.
#[derive(Clone)]
pub struct ConcurrencySlotManager {
    semaphore: Arc<Semaphore>,
    max_slots: usize,
}

impl ConcurrencySlotManager {
    pub fn new(max_concurrent: usize) -> Self {
        let cap = max_concurrent.max(1);
        Self {
            semaphore: Arc::new(Semaphore::new(cap)),
            max_slots: cap,
        }
    }

    pub fn max_slots(&self) -> usize {
        self.max_slots
    }

    pub fn available_slots(&self) -> usize {
        self.semaphore.available_permits()
    }

    pub async fn acquire_slot(&self) -> OwnedSemaphorePermit {
        self.semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("slot semaphore closed")
    }
}

/// Computes SHA-256 of a byte slice (used per chunk).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

pub fn sha256_hex(bytes: &[u8; 32]) -> String {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(LUT[(b >> 4) as usize] as char);
        out.push(LUT[(b & 0x0F) as usize] as char);
    }
    out
}

/// Streams a file from disk in fixed chunks to compute its SHA-256 without loading it into RAM.
pub async fn compute_file_sha256(path: &Path) -> Result<String, FileEngineError> {
    let mut file = File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Ok(sha256_hex(&digest))
}

/// Writes a verified chunk into a `.cgpart` temporary file at the exact chunk offset
/// (supports resuming interrupted transfers).
pub async fn write_verified_chunk(
    part_path: &Path,
    chunk_index: u32,
    chunk_size: u32,
    expected_sha256: &[u8; 32],
    data: &[u8],
) -> Result<(), FileEngineError> {
    let actual = sha256_bytes(data);
    if &actual != expected_sha256 {
        return Err(FileEngineError::ChunkChecksumMismatch { chunk_index });
    }

    if let Some(parent) = part_path.parent() {
        fs::create_dir_all(parent).await?;
    }

    let mut file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(part_path)
        .await?;

    let offset = (chunk_index as u64) * (chunk_size as u64);
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    file.write_all(data).await?;
    file.flush().await?;
    Ok(())
}

/// Verifies the completed `.cgpart` file against `expected_file_sha256` and atomically
/// renames it into the organized submission path:
/// `<base_dir>/<session_name>/<computer_name>_<student_name>/<file_name>`.
pub async fn finalize_submission_file(
    part_path: &Path,
    base_dir: &Path,
    session_name: &str,
    computer_name: &str,
    student_name: &str,
    file_name: &str,
    expected_file_sha256: &str,
) -> Result<PathBuf, FileEngineError> {
    let actual_hex = compute_file_sha256(part_path).await?;
    if !actual_hex.eq_ignore_ascii_case(expected_file_sha256) {
        return Err(FileEngineError::FileChecksumMismatch {
            expected: expected_file_sha256.to_string(),
            actual: actual_hex,
        });
    }

    let safe_session = sanitize_path_segment(session_name);
    let safe_folder = format!(
        "{}_{}",
        sanitize_path_segment(computer_name),
        sanitize_path_segment(student_name)
    );
    let safe_file = sanitize_path_segment(file_name);

    let target_dir = base_dir.join(safe_session).join(safe_folder);
    fs::create_dir_all(&target_dir).await?;
    let final_path = target_dir.join(safe_file);

    fs::rename(part_path, &final_path).await?;
    Ok(final_path)
}

fn sanitize_path_segment(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed.to_string()
    }
}
