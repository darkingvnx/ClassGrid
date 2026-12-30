//! Encrypted P2P File Distribution (1-to-80 Cut-Through Relay Tree) &
//! Concurrency-Bounded File Collection (80-to-1 Pull Queue + Resume + SHA-256).
//!
//! - **Distribute (1 -> 80):** Teacher streams a large file from disk ONCE (fixed 512 KB buffer)
//!   to at most `K=4` Tier-1 Student Relay Nodes over `Noise_XXpsk3` encrypted TCP. Each Relay
//!   Node verifies chunk SHA-256, writes locally, and immediately cut-through forwards the chunk
//!   to its downstream children (`4 -> 16 -> 64 = 84` machines in 3 hops!).
//! - **Collect (80 -> 1):** Teacher bounds simultaneous disk writes via `ConcurrencySlotManager`
//!   (default 4-6 slots) so 80 students submitting assignments never thrash Teacher's disk or OOM.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use classgrid_proto::file_transfer::{
    FileChunkPacket, FileEntryMetadata, P2pFileStreamMessage, DEFAULT_CHUNK_SIZE,
};
use thiserror::Error;
use tokio::fs::{self, File};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::file_engine::{
    compute_file_sha256, finalize_submission_file, sha256_bytes, write_verified_chunk,
    ConcurrencySlotManager, FileEngineError,
};
use crate::secure_transport::{
    accept_noise_server, connect_noise_client, CryptoTransportError, SecureControlReader,
    SecureControlWriter,
};

#[derive(Debug, Error)]
pub enum FileP2pError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("file engine error: {0}")]
    Engine(#[from] FileEngineError),
    #[error("encrypted transport error: {0}")]
    Crypto(#[from] CryptoTransportError),
    #[error("unexpected protocol message during P2P file transfer")]
    UnexpectedMessage,
    #[error("remote peer rejected or failed transfer: {0}")]
    RemoteFailed(String),
    #[error("no destination student peers available")]
    NoPeers,
}

/// Planned K-ary P2P Relay Tree for 1-to-80 file distribution.
#[derive(Debug, Clone)]
pub struct FileRelayTreePlan {
    pub fanout: usize,
    pub teacher_children: Vec<SocketAddr>,
    pub routes: HashMap<SocketAddr, Vec<SocketAddr>>,
    pub max_depth: u8,
}

impl FileRelayTreePlan {
    /// Extracts the minimal subtree routing entries reachable from `root_child`
    /// so `root_child` and all its descendants know their forwarding targets immediately.
    pub fn subtree_routes_for(&self, root_child: SocketAddr) -> Vec<(SocketAddr, Vec<SocketAddr>)> {
        let mut out = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(root_child);
        while let Some(node) = q.pop_front() {
            if let Some(children) = self.routes.get(&node) {
                if !children.is_empty() {
                    out.push((node, children.clone()));
                    for &c in children {
                        q.push_back(c);
                    }
                }
            }
        }
        out
    }
}

/// Builds a balanced K-ary tree across `peer_addrs` (default `K=4` -> 84 machines in 3 hops).
pub fn plan_file_relay_tree(peer_addrs: &[SocketAddr], fanout: usize) -> FileRelayTreePlan {
    let fanout = fanout.clamp(2, 8);
    let mut teacher_children = Vec::new();
    let mut routes: HashMap<SocketAddr, Vec<SocketAddr>> = HashMap::new();
    let mut max_depth = 0u8;

    // BFS queue: `(Option<parent_addr>, parent_tier, remaining_slots)`
    let mut queue: VecDeque<(Option<SocketAddr>, u8, usize)> = VecDeque::new();
    queue.push_back((None, 0, fanout));

    for &addr in peer_addrs {
        let (parent, parent_tier) = loop {
            let front = queue.front_mut().expect("BFS queue cannot be empty");
            if front.2 > 0 {
                front.2 -= 1;
                let info = (front.0, front.1);
                if front.2 == 0 {
                    queue.pop_front();
                }
                break info;
            } else {
                queue.pop_front();
            }
        };

        let tier = parent_tier + 1;
        max_depth = max_depth.max(tier);

        match parent {
            None => teacher_children.push(addr),
            Some(p) => routes.entry(p).or_default().push(addr),
        }
        routes.entry(addr).or_default();
        queue.push_back((Some(addr), tier, fanout));
    }

    FileRelayTreePlan {
        fanout,
        teacher_children,
        routes,
        max_depth,
    }
}

/// Summary report returned after a 1-to-80 P2P file distribution completes.
#[derive(Debug, Clone)]
pub struct DistributeReport {
    pub job_id: u64,
    pub total_peers: usize,
    pub teacher_direct_peers: usize,
    pub tree_depth: u8,
    pub total_chunks: u32,
    pub total_bytes: u64,
    pub sha256_hex: String,
}

/// Teacher-side 1-to-80 Encrypted P2P File Distributor:
/// - Reads `source_path` from disk ONCE in fixed `chunk_size` slices (bounded RAM!).
/// - Pushes chunks ONLY to the `K` Tier-1 Super-Nodes over `Noise_XXpsk3` TCP.
/// - Tier-1 & Tier-2 students automatically cut-through relay every chunk down to all 80 leaves.
pub async fn distribute_file_p2p(
    source_path: &Path,
    job_id: u64,
    destination_dir: &str,
    peer_addrs: &[SocketAddr],
    classroom_psk: &[u8; 32],
    fanout: usize,
    chunk_size: usize,
) -> Result<DistributeReport, FileP2pError> {
    if peer_addrs.is_empty() {
        return Err(FileP2pError::NoPeers);
    }

    let chunk_size = chunk_size.max(4096);
    let meta = fs::metadata(source_path).await?;
    let total_bytes = meta.len();
    let total_chunks = ((total_bytes as usize).div_ceil(chunk_size)).max(1) as u32;
    let sha256_hex = compute_file_sha256(source_path).await?;
    let file_name = source_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("distributed.bin")
        .to_string();

    let file_meta = FileEntryMetadata {
        relative_path: file_name,
        total_bytes,
        chunk_size: chunk_size as u32,
        total_chunks,
        sha256_hex: sha256_hex.clone(),
    };

    let plan = plan_file_relay_tree(peer_addrs, fanout);

    // 1. Connect concurrently to ONLY the K Tier-1 Relay Students (e.g. 4 connections, NOT 80!)
    let mut child_streams: Vec<(SocketAddr, SecureControlReader, SecureControlWriter)> =
        Vec::with_capacity(plan.teacher_children.len());

    for &child_addr in &plan.teacher_children {
        let tcp = TcpStream::connect(child_addr).await?;
        let (reader, mut writer) = connect_noise_client(tcp, classroom_psk).await?;
        let start_msg = P2pFileStreamMessage::DistributeStart {
            job_id,
            destination_dir: destination_dir.to_string(),
            file: file_meta.clone(),
            subtree_routes: plan.subtree_routes_for(child_addr),
        };
        writer.send(&start_msg).await?;
        child_streams.push((child_addr, reader, writer));
    }

    // 2. Stream source file ONCE from disk in fixed chunks and push to Tier-1 peers
    let mut file = File::open(source_path).await?;
    let mut read_buf = vec![0u8; chunk_size];
    let mut chunk_index = 0u32;

    loop {
        let n = read_exact_or_eof(&mut file, &mut read_buf).await?;
        if n == 0 && chunk_index > 0 {
            break;
        }
        let chunk_slice = &read_buf[..n];
        let chunk_msg = P2pFileStreamMessage::Chunk(FileChunkPacket {
            job_id,
            file_index: 0,
            chunk_index,
            chunk_sha256: sha256_bytes(chunk_slice),
            data: chunk_slice.to_vec(),
        });

        for (_, _, writer) in &mut child_streams {
            writer.send(&chunk_msg).await?;
        }

        chunk_index += 1;
        if n < chunk_size {
            break;
        }
    }

    // 3. Send EndOfFile and verify subtree acknowledgements from all Tier-1 relays
    let eof_msg = P2pFileStreamMessage::EndOfFile {
        job_id,
        file_index: 0,
    };
    for (_, _, writer) in &mut child_streams {
        writer.send(&eof_msg).await?;
    }

    for (addr, reader, _) in &mut child_streams {
        match reader.recv::<P2pFileStreamMessage>().await? {
            P2pFileStreamMessage::TransferAck {
                verified_ok: true, ..
            } => {}
            P2pFileStreamMessage::TransferAck {
                verified_ok: false,
                error,
                ..
            } => {
                return Err(FileP2pError::RemoteFailed(format!(
                    "Tier-1 peer {addr} failed: {:?}",
                    error
                )));
            }
            _ => return Err(FileP2pError::UnexpectedMessage),
        }
    }

    Ok(DistributeReport {
        job_id,
        total_peers: peer_addrs.len(),
        teacher_direct_peers: plan.teacher_children.len(),
        tree_depth: plan.max_depth,
        total_chunks: chunk_index,
        total_bytes,
        sha256_hex,
    })
}

/// Notification emitted when a Student P2P server finishes receiving & verifying a distributed file.
#[derive(Debug, Clone)]
pub struct ReceivedDistributeFile {
    pub job_id: u64,
    pub saved_path: PathBuf,
    pub relayed_to_children: usize,
}

/// Student-side Encrypted P2P File Server with **Cut-Through Pipelining**:
/// Receives chunks from Teacher or an upstream Student Relay over Noise_XXpsk3,
/// verifies SHA-256, writes locally, and simultaneously forwards each chunk to its
/// assigned downstream children before the full file finishes downloading.
pub struct StudentP2pFileServer {
    listener: TcpListener,
    local_addr: SocketAddr,
    dest_root: PathBuf,
    classroom_psk: Arc<[u8; 32]>,
    completion_tx: Option<mpsc::UnboundedSender<ReceivedDistributeFile>>,
}

impl StudentP2pFileServer {
    pub async fn bind(
        bind_addr: SocketAddr,
        dest_root: PathBuf,
        classroom_psk: [u8; 32],
        completion_tx: Option<mpsc::UnboundedSender<ReceivedDistributeFile>>,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(bind_addr).await?;
        let local_addr = listener.local_addr()?;
        Ok(Self {
            listener,
            local_addr,
            dest_root,
            classroom_psk: Arc::new(classroom_psk),
            completion_tx,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub async fn run(self) -> std::io::Result<()> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            let my_addr = self.local_addr;
            let dest_root = self.dest_root.clone();
            let psk = self.classroom_psk.clone();
            let tx = self.completion_tx.clone();

            tokio::spawn(async move {
                let _ = handle_p2p_distribute_inbound(stream, my_addr, dest_root, &psk, tx).await;
            });
        }
    }
}

async fn handle_p2p_distribute_inbound(
    stream: TcpStream,
    my_addr: SocketAddr,
    dest_root: PathBuf,
    classroom_psk: &[u8; 32],
    completion_tx: Option<mpsc::UnboundedSender<ReceivedDistributeFile>>,
) -> Result<(), FileP2pError> {
    let (mut reader, mut writer) = accept_noise_server(stream, classroom_psk).await?;

    let (job_id, destination_dir, file_meta, subtree_routes) =
        match reader.recv::<P2pFileStreamMessage>().await? {
            P2pFileStreamMessage::DistributeStart {
                job_id,
                destination_dir,
                file,
                subtree_routes,
            } => (job_id, destination_dir, file, subtree_routes),
            _ => return Err(FileP2pError::UnexpectedMessage),
        };

    // Build lookup map for our subtree and find our direct downstream children
    let route_map: HashMap<SocketAddr, Vec<SocketAddr>> = subtree_routes.into_iter().collect();
    let my_children = route_map.get(&my_addr).cloned().unwrap_or_default();

    // Open Noise-encrypted cut-through relay connections to our downstream children immediately
    let mut downstream: Vec<(SecureControlReader, SecureControlWriter)> =
        Vec::with_capacity(my_children.len());
    for &child_addr in &my_children {
        let tcp = TcpStream::connect(child_addr).await?;
        let (c_reader, mut c_writer) = connect_noise_client(tcp, classroom_psk).await?;
        let child_sub = extract_subtree_from_map(&route_map, child_addr);
        c_writer
            .send(&P2pFileStreamMessage::DistributeStart {
                job_id,
                destination_dir: destination_dir.clone(),
                file: file_meta.clone(),
                subtree_routes: child_sub,
            })
            .await?;
        downstream.push((c_reader, c_writer));
    }

    let target_dir = dest_root.join(sanitize_rel_dir(&destination_dir));
    fs::create_dir_all(&target_dir).await?;
    let safe_name = Path::new(&file_meta.relative_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("received.bin");
    let part_path = target_dir.join(format!(".{job_id}_{safe_name}.cgpart"));
    let final_path = target_dir.join(safe_name);

    // Cut-through pipeline loop: verify chunk SHA-256 -> write locally -> forward to children immediately
    loop {
        match reader.recv::<P2pFileStreamMessage>().await? {
            P2pFileStreamMessage::Chunk(chunk) => {
                write_verified_chunk(
                    &part_path,
                    chunk.chunk_index,
                    file_meta.chunk_size,
                    &chunk.chunk_sha256,
                    &chunk.data,
                )
                .await?;

                let fwd = P2pFileStreamMessage::Chunk(chunk);
                for (_, c_writer) in &mut downstream {
                    c_writer.send(&fwd).await?;
                }
            }
            P2pFileStreamMessage::EndOfFile { .. } => {
                let eof = P2pFileStreamMessage::EndOfFile {
                    job_id,
                    file_index: 0,
                };
                for (_, c_writer) in &mut downstream {
                    c_writer.send(&eof).await?;
                }
                break;
            }
            _ => return Err(FileP2pError::UnexpectedMessage),
        }
    }

    // Wait for all downstream children to finish verifying their copies
    let mut downstream_err: Option<String> = None;
    for (c_reader, _) in &mut downstream {
        match c_reader.recv::<P2pFileStreamMessage>().await {
            Ok(P2pFileStreamMessage::TransferAck {
                verified_ok: true, ..
            }) => {}
            Ok(P2pFileStreamMessage::TransferAck { error, .. }) => {
                downstream_err = Some(format!("downstream relay failed: {:?}", error));
            }
            Err(e) => {
                downstream_err = Some(format!("downstream ack error: {e}"));
            }
            _ => {
                downstream_err = Some("unexpected downstream ack".into());
            }
        }
    }

    // Verify full-file SHA-256 locally and atomically rename `.cgpart` -> final destination
    let actual_sha = compute_file_sha256(&part_path).await?;
    let verified_ok = actual_sha.eq_ignore_ascii_case(&file_meta.sha256_hex) && downstream_err.is_none();

    if verified_ok {
        fs::rename(&part_path, &final_path).await?;
        if let Some(tx) = completion_tx {
            let _ = tx.send(ReceivedDistributeFile {
                job_id,
                saved_path: final_path,
                relayed_to_children: downstream.len(),
            });
        }
        writer
            .send(&P2pFileStreamMessage::TransferAck {
                job_id,
                verified_ok: true,
                error: None,
            })
            .await?;
    } else {
        let err_msg = downstream_err.unwrap_or_else(|| {
            format!(
                "SHA-256 mismatch (expected {}, got {actual_sha})",
                file_meta.sha256_hex
            )
        });
        let _ = fs::remove_file(&part_path).await;
        writer
            .send(&P2pFileStreamMessage::TransferAck {
                job_id,
                verified_ok: false,
                error: Some(err_msg),
            })
            .await?;
    }

    Ok(())
}

/// Scans a student submission folder (filtering extensions and byte caps) using streaming SHA-256.
pub async fn scan_submission_directory(
    source_dir: &Path,
    allowed_extensions: &[String],
    max_total_bytes: u64,
    chunk_size: usize,
) -> Result<Vec<FileEntryMetadata>, FileP2pError> {
    let chunk_size = chunk_size.max(4096);
    let mut entries = fs::read_dir(source_dir).await?;
    let mut files = Vec::new();
    let mut cumulative_bytes = 0u64;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let meta = entry.metadata().await?;
        if !meta.is_file() {
            continue;
        }
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if !allowed_extensions.is_empty() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let allowed = allowed_extensions.iter().any(|a| {
                a.trim_start_matches('.')
                    .eq_ignore_ascii_case(&ext)
            });
            if !allowed {
                continue;
            }
        }
        let size = meta.len();
        if max_total_bytes > 0 && cumulative_bytes + size > max_total_bytes {
            continue;
        }
        cumulative_bytes += size;
        let sha256_hex = compute_file_sha256(&path).await?;
        let total_chunks = ((size as usize).div_ceil(chunk_size)).max(1) as u32;
        files.push(FileEntryMetadata {
            relative_path: file_name,
            total_bytes: size,
            chunk_size: chunk_size as u32,
            total_chunks,
            sha256_hex,
        });
    }

    Ok(files)
}

/// Shared metrics for the Teacher's Concurrency-Bounded `CollectServer` (`80 -> 1`).
#[derive(Default)]
pub struct CollectServerMetrics {
    pub active_uploads: AtomicUsize,
    pub peak_concurrent_uploads: AtomicUsize,
    pub completed_files: AtomicU64,
    pub failed_files: AtomicU64,
}

/// Teacher-side Encrypted Submission Collector (`80 -> 1`):
/// Enforces a hard `ConcurrencySlotManager` cap (e.g. max 4-6 concurrent student uploads)
/// so 80 students submitting assignments never thrash Teacher's disk or spike RAM.
pub struct TeacherCollectServer {
    listener: TcpListener,
    local_addr: SocketAddr,
    submissions_root: PathBuf,
    classroom_psk: Arc<[u8; 32]>,
    slots: ConcurrencySlotManager,
    metrics: Arc<CollectServerMetrics>,
}

impl TeacherCollectServer {
    pub async fn bind(
        bind_addr: SocketAddr,
        submissions_root: PathBuf,
        classroom_psk: [u8; 32],
        max_concurrent_uploads: usize,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(bind_addr).await?;
        let local_addr = listener.local_addr()?;
        Ok(Self {
            listener,
            local_addr,
            submissions_root,
            classroom_psk: Arc::new(classroom_psk),
            slots: ConcurrencySlotManager::new(max_concurrent_uploads),
            metrics: Arc::new(CollectServerMetrics::default()),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn metrics(&self) -> Arc<CollectServerMetrics> {
        self.metrics.clone()
    }

    pub async fn run(self) -> std::io::Result<()> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            let root = self.submissions_root.clone();
            let psk = self.classroom_psk.clone();
            let slots = self.slots.clone();
            let metrics = self.metrics.clone();

            tokio::spawn(async move {
                // Hard concurrency limit: only `max_concurrent_uploads` (4-6) write to disk at once!
                let _permit = slots.acquire_slot().await;
                let now_active = metrics.active_uploads.fetch_add(1, Ordering::SeqCst) + 1;
                metrics
                    .peak_concurrent_uploads
                    .fetch_max(now_active, Ordering::SeqCst);

                let res = handle_collect_upload(stream, root, &psk).await;
                metrics.active_uploads.fetch_sub(1, Ordering::SeqCst);

                if res.is_ok() {
                    metrics.completed_files.fetch_add(1, Ordering::Relaxed);
                } else {
                    metrics.failed_files.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    }
}

async fn handle_collect_upload(
    stream: TcpStream,
    submissions_root: PathBuf,
    classroom_psk: &[u8; 32],
) -> Result<PathBuf, FileP2pError> {
    let (mut reader, mut writer) = accept_noise_server(stream, classroom_psk).await?;

    let (job_id, session_name, computer_name, student_name, file_meta) =
        match reader.recv::<P2pFileStreamMessage>().await? {
            P2pFileStreamMessage::CollectStart {
                job_id,
                session_name,
                computer_name,
                student_name,
                file,
                ..
            } => (job_id, session_name, computer_name, student_name, file),
            _ => return Err(FileP2pError::UnexpectedMessage),
        };

    let staging_dir = submissions_root.join(".staging");
    fs::create_dir_all(&staging_dir).await?;
    let part_path = staging_dir.join(format!(
        "{job_id}_{}_{}_{}.cgpart",
        sanitize_rel_dir(&computer_name),
        sanitize_rel_dir(&student_name),
        sanitize_rel_dir(&file_meta.relative_path)
    ));

    loop {
        match reader.recv::<P2pFileStreamMessage>().await? {
            P2pFileStreamMessage::Chunk(chunk) => {
                write_verified_chunk(
                    &part_path,
                    chunk.chunk_index,
                    file_meta.chunk_size,
                    &chunk.chunk_sha256,
                    &chunk.data,
                )
                .await?;
            }
            P2pFileStreamMessage::EndOfFile { .. } => break,
            _ => return Err(FileP2pError::UnexpectedMessage),
        }
    }

    match finalize_submission_file(
        &part_path,
        &submissions_root,
        &session_name,
        &computer_name,
        &student_name,
        &file_meta.relative_path,
        &file_meta.sha256_hex,
    )
    .await
    {
        Ok(final_path) => {
            writer
                .send(&P2pFileStreamMessage::TransferAck {
                    job_id,
                    verified_ok: true,
                    error: None,
                })
                .await?;
            Ok(final_path)
        }
        Err(e) => {
            let _ = fs::remove_file(&part_path).await;
            writer
                .send(&P2pFileStreamMessage::TransferAck {
                    job_id,
                    verified_ok: false,
                    error: Some(e.to_string()),
                })
                .await?;
            Err(FileP2pError::Engine(e))
        }
    }
}

/// Student-side Encrypted Submission Uploader (supports resuming from `resume_from_chunk`).
#[allow(clippy::too_many_arguments)]
pub async fn upload_submission_file(
    collect_addr: SocketAddr,
    classroom_psk: &[u8; 32],
    job_id: u64,
    ticket_id: u64,
    session_name: &str,
    machine_id: &str,
    computer_name: &str,
    student_name: &str,
    file_index: u16,
    file_path: &Path,
    resume_from_chunk: u32,
) -> Result<(), FileP2pError> {
    let chunk_size = DEFAULT_CHUNK_SIZE;
    let total_bytes = fs::metadata(file_path).await?.len();
    let sha256_hex = compute_file_sha256(file_path).await?;
    let total_chunks = ((total_bytes as usize).div_ceil(chunk_size)).max(1) as u32;
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("submission.bin")
        .to_string();

    let file_meta = FileEntryMetadata {
        relative_path: file_name,
        total_bytes,
        chunk_size: chunk_size as u32,
        total_chunks,
        sha256_hex,
    };

    let tcp = TcpStream::connect(collect_addr).await?;
    let (mut reader, mut writer) = connect_noise_client(tcp, classroom_psk).await?;

    writer
        .send(&P2pFileStreamMessage::CollectStart {
            job_id,
            ticket_id,
            session_name: session_name.to_string(),
            machine_id: machine_id.to_string(),
            computer_name: computer_name.to_string(),
            student_name: student_name.to_string(),
            file_index,
            file: file_meta,
        })
        .await?;

    let mut f = File::open(file_path).await?;
    let start_offset = (resume_from_chunk as u64) * (chunk_size as u64);
    if start_offset > 0 && start_offset < total_bytes {
        f.seek(std::io::SeekFrom::Start(start_offset)).await?;
    }

    let mut buf = vec![0u8; chunk_size];
    let mut chunk_index = resume_from_chunk;
    loop {
        let n = read_exact_or_eof(&mut f, &mut buf).await?;
        if n == 0 && chunk_index > resume_from_chunk {
            break;
        }
        let slice = &buf[..n];
        writer
            .send(&P2pFileStreamMessage::Chunk(FileChunkPacket {
                job_id,
                file_index,
                chunk_index,
                chunk_sha256: sha256_bytes(slice),
                data: slice.to_vec(),
            }))
            .await?;
        chunk_index += 1;
        if n < chunk_size {
            break;
        }
    }

    writer
        .send(&P2pFileStreamMessage::EndOfFile { job_id, file_index })
        .await?;

    match reader.recv::<P2pFileStreamMessage>().await? {
        P2pFileStreamMessage::TransferAck {
            verified_ok: true, ..
        } => Ok(()),
        P2pFileStreamMessage::TransferAck { error, .. } => {
            Err(FileP2pError::RemoteFailed(format!("{:?}", error)))
        }
        _ => Err(FileP2pError::UnexpectedMessage),
    }
}

fn extract_subtree_from_map(
    map: &HashMap<SocketAddr, Vec<SocketAddr>>,
    root: SocketAddr,
) -> Vec<(SocketAddr, Vec<SocketAddr>)> {
    let mut out = Vec::new();
    let mut q = VecDeque::new();
    q.push_back(root);
    while let Some(node) = q.pop_front() {
        if let Some(children) = map.get(&node) {
            if !children.is_empty() {
                out.push((node, children.clone()));
                for &c in children {
                    q.push_back(c);
                }
            }
        }
    }
    out
}

async fn read_exact_or_eof(file: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0usize;
    while total < buf.len() {
        let n = file.read(&mut buf[total..]).await?;
        if n == 0 {
            break;
        }
        total += n;
    }
    Ok(total)
}

fn sanitize_rel_dir(input: &str) -> String {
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
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}
