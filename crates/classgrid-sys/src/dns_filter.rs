use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use classgrid_proto::control::NetPolicy;
use tokio::net::UdpSocket;
use tokio::sync::RwLock;

use crate::policy_eval::evaluate_domain_policy;

/// Parsed minimal metadata of an RFC 1035 DNS Query packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsQuestion {
    pub txid: u16,
    pub domain: String,
    pub qtype: u16,
    pub qclass: u16,
    /// Byte offset right after the question section (used to synthesize NXDOMAIN cleanly).
    pub question_end_offset: usize,
}

/// Parses the first question (`QDCOUNT >= 1`) of a raw RFC 1035 DNS UDP datagram.
pub fn parse_dns_query(packet: &[u8]) -> Option<DnsQuestion> {
    if packet.len() < 12 {
        return None;
    }
    let txid = u16::from_be_bytes([packet[0], packet[1]]);
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    // QR bit (0x8000) must be 0 for a query
    if (flags & 0x8000) != 0 {
        return None;
    }
    let qdcount = u16::from_be_bytes([packet[4], packet[5]]);
    if qdcount == 0 {
        return None;
    }

    let mut labels = Vec::new();
    let mut pos = 12usize;
    loop {
        if pos >= packet.len() {
            return None;
        }
        let len = packet[pos] as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        // Compression pointers (top 2 bits = 11) are unexpected in standard first QNAME
        if (len & 0xC0) != 0 || pos + len > packet.len() {
            return None;
        }
        let label = std::str::from_utf8(&packet[pos..pos + len]).ok()?;
        labels.push(label.to_ascii_lowercase());
        pos += len;
    }

    if pos + 4 > packet.len() {
        return None;
    }
    let qtype = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
    let qclass = u16::from_be_bytes([packet[pos + 2], packet[pos + 3]]);
    let question_end_offset = pos + 4;

    Some(DnsQuestion {
        txid,
        domain: labels.join("."),
        qtype,
        qclass,
        question_end_offset,
    })
}

/// Builds a valid RFC 1035 `NXDOMAIN` (RCODE=3) response for a blocked domain.
/// Takes < 1 microsecond and requires zero heap allocations beyond the small response packet.
pub fn build_nxdomain_response(query: &[u8], question: &DnsQuestion) -> Vec<u8> {
    let mut resp = Vec::with_capacity(question.question_end_offset);
    // Header (12 bytes)
    resp.extend_from_slice(&question.txid.to_be_bytes());
    // Flags: QR=1 (response), RD copied from query, RA=1, RCODE=3 (NXDOMAIN)
    let rd = query[2] & 0x01;
    resp.push(0x80 | rd);
    resp.push(0x83);
    // QDCOUNT = 1, ANCOUNT = 0, NSCOUNT = 0, ARCOUNT = 0
    resp.extend_from_slice(&1u16.to_be_bytes());
    resp.extend_from_slice(&0u16.to_be_bytes());
    resp.extend_from_slice(&0u16.to_be_bytes());
    resp.extend_from_slice(&0u16.to_be_bytes());
    // Echo exact question section
    resp.extend_from_slice(&query[12..question.question_end_offset]);
    resp
}

/// Builds an RFC 1035 DNS query packet (helper for tests & health probes).
pub fn build_dns_query(txid: u16, domain: &str, qtype: u16) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&txid.to_be_bytes());
    buf.extend_from_slice(&0x0100u16.to_be_bytes()); // Standard query, RD=1
    buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT=1
    buf.extend_from_slice(&[0u8; 6]); // AN/NS/AR=0
    for label in domain.trim_end_matches('.').split('.') {
        buf.push(label.len() as u8);
        buf.extend_from_slice(label.as_bytes());
    }
    buf.push(0); // root label
    buf.extend_from_slice(&qtype.to_be_bytes());
    buf.extend_from_slice(&1u16.to_be_bytes()); // QCLASS=IN
    buf
}

/// Ultra-lightweight Local DNS Filter Proxy (`127.0.0.1:53` in production).
/// Paired with WFP blocking external `UDP/TCP 53`, `DoT 853`, and known DoH IPs
/// so every browser and native app respects classroom domain Whitelist/Blacklist policies
/// without installing a MITM Root CA or breaking HSTS/TLS pinning.
pub struct LocalDnsFilterServer {
    socket: Arc<UdpSocket>,
    upstream_dns: SocketAddr,
    policy: Arc<RwLock<NetPolicy>>,
}

impl LocalDnsFilterServer {
    pub async fn bind(
        bind_addr: SocketAddr,
        upstream_dns: SocketAddr,
        policy: Arc<RwLock<NetPolicy>>,
    ) -> std::io::Result<Self> {
        let socket = Arc::new(UdpSocket::bind(bind_addr).await?);
        Ok(Self {
            socket,
            upstream_dns,
            policy,
        })
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Runs the DNS proxy loop until the task is aborted/cancelled.
    pub async fn run(self) -> std::io::Result<()> {
        let mut buf = vec![0u8; 1500];
        loop {
            let (n, client_addr) = self.socket.recv_from(&mut buf).await?;
            let query_bytes = buf[..n].to_vec();
            let sock = self.socket.clone();
            let policy_ref = self.policy.clone();
            let upstream = self.upstream_dns;

            tokio::spawn(async move {
                if let Some(question) = parse_dns_query(&query_bytes) {
                    let allowed = {
                        let pol = policy_ref.read().await;
                        if pol.block_all_internet {
                            false
                        } else {
                            evaluate_domain_policy(
                                &question.domain,
                                pol.domain_whitelist_mode,
                                &pol.domains,
                            )
                        }
                    };

                    if !allowed {
                        let nx = build_nxdomain_response(&query_bytes, &question);
                        let _ = sock.send_to(&nx, client_addr).await;
                        return;
                    }
                }

                // Allowed: forward query to upstream LAN DNS server
                if let Ok(fwd) = UdpSocket::bind("0.0.0.0:0").await {
                    if fwd.send_to(&query_bytes, upstream).await.is_ok() {
                        let mut resp_buf = [0u8; 1500];
                        if let Ok(Ok((rn, _))) =
                            tokio::time::timeout(Duration::from_secs(2), fwd.recv_from(&mut resp_buf))
                                .await
                        {
                            let _ = sock.send_to(&resp_buf[..rn], client_addr).await;
                        }
                    }
                }
            });
        }
    }
}
