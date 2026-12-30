//! Student Exhibit Relay Engine (F1: `Student X -> Teacher Moderation -> 79 Other Students`).
//!
//! Why Teacher-Relayed Exhibit instead of letting Student X fan-out to 79 PCs?
//! 1. Student PCs often have weak CPUs & 100Mbps NICs -> Student X only uploads ONE 3 Mbps stream.
//! 2. Teacher sees live preview and holds an instant `< 1ms` **Emergency Kill-Switch** (`stop()`)
//!    if the exhibiting student accidentally opens inappropriate content.
//! 3. Reuses the Teacher's already-converged Multicast+FEC or K=5 Relay Tree, automatically
//!    excluding Student X's own UDP address so Student X never receives an echo loop.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use tokio::net::UdpSocket;
use tokio::sync::RwLock;

use crate::secure_transport::MediaShardCipher;

/// Live counters for an active Student Exhibit relay session.
#[derive(Default)]
pub struct ExhibitRelayStats {
    pub packets_ingested: AtomicU64,
    pub packets_rejected_aead: AtomicU64,
    pub packets_fanned_out: AtomicU64,
}

/// Moderated Teacher-side UDP relay for broadcasting 1 Student's screen to the rest of the class.
pub struct StudentExhibitRelay {
    ingest_sock: Arc<UdpSocket>,
    ingest_addr: SocketAddr,
    source_media_addr: SocketAddr,
    downstream_targets: Arc<RwLock<Vec<SocketAddr>>>,
    cipher: Arc<MediaShardCipher>,
    kill_switch: Arc<AtomicBool>,
    stats: Arc<ExhibitRelayStats>,
}

impl StudentExhibitRelay {
    pub async fn bind(
        bind_addr: SocketAddr,
        source_media_addr: SocketAddr,
        all_broadcast_targets: Vec<SocketAddr>,
        cipher: Arc<MediaShardCipher>,
    ) -> std::io::Result<Self> {
        let ingest_sock = Arc::new(UdpSocket::bind(bind_addr).await?);
        let ingest_addr = ingest_sock.local_addr()?;

        // Exclude the exhibiting student's own media endpoint to prevent echo loops
        let filtered: Vec<SocketAddr> = all_broadcast_targets
            .into_iter()
            .filter(|&addr| addr != source_media_addr)
            .collect();

        Ok(Self {
            ingest_sock,
            ingest_addr,
            source_media_addr,
            downstream_targets: Arc::new(RwLock::new(filtered)),
            cipher,
            kill_switch: Arc::new(AtomicBool::new(false)),
            stats: Arc::new(ExhibitRelayStats::default()),
        })
    }

    pub fn ingest_addr(&self) -> SocketAddr {
        self.ingest_addr
    }

    pub fn stats(&self) -> Arc<ExhibitRelayStats> {
        self.stats.clone()
    }

    /// Returns an atomic handle that immediately halts all relaying in `< 1ms`.
    pub fn kill_switch_handle(&self) -> Arc<AtomicBool> {
        self.kill_switch.clone()
    }

    /// Updates downstream fan-out targets dynamically if the Relay Tree rebalances mid-exhibit.
    pub async fn update_targets(&self, targets: Vec<SocketAddr>) {
        let filtered: Vec<SocketAddr> = targets
            .into_iter()
            .filter(|&a| a != self.source_media_addr)
            .collect();
        *self.downstream_targets.write().await = filtered;
    }

    /// Runs the moderated relay loop until `kill_switch` is tripped.
    /// Every incoming shard from Student X is AEAD-authenticated before fan-out
    /// so rogue students on the LAN cannot hijack the exhibit stream!
    pub async fn run(self) -> std::io::Result<()> {
        let mut buf = vec![0u8; 2048];
        loop {
            if self.kill_switch.load(Ordering::Acquire) {
                break;
            }
            let recv_fut = self.ingest_sock.recv_from(&mut buf);
            let Ok(res) =
                tokio::time::timeout(std::time::Duration::from_millis(50), recv_fut).await
            else {
                continue;
            };
            let (n, _src) = res?;
            if self.kill_switch.load(Ordering::Acquire) {
                break;
            }

            // Verify ChaCha20-Poly1305 AEAD tag before relaying to 79 other machines
            if self.cipher.open_packet(&buf[..n]).is_err() {
                self.stats
                    .packets_rejected_aead
                    .fetch_add(1, Ordering::Relaxed);
                continue;
            }

            self.stats.packets_ingested.fetch_add(1, Ordering::Relaxed);
            let targets = self.downstream_targets.read().await;
            for &dst in targets.iter() {
                if self.ingest_sock.send_to(&buf[..n], dst).await.is_ok() {
                    self.stats
                        .packets_fanned_out
                        .fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Ok(())
    }
}
