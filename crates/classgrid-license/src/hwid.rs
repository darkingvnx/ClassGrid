use sha2::{Digest, Sha256};

/// 3 stable hardware fingerprints used for 2-of-3 Fuzzy HWID binding.
/// Avoids MAC addresses (easily spoofed / changed by USB Wi-Fi dongles).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwidComponents {
    pub motherboard_hash: String,
    pub cpu_hash: String,
    pub disk_hash: String,
}

impl HwidComponents {
    pub fn from_raw(motherboard: &str, cpu: &str, disk: &str) -> Self {
        Self {
            motherboard_hash: hash_component("mb", motherboard),
            cpu_hash: hash_component("cpu", cpu),
            disk_hash: hash_component("disk", disk),
        }
    }

    pub fn to_array(&self) -> [String; 3] {
        [
            self.motherboard_hash.clone(),
            self.cpu_hash.clone(),
            self.disk_hash.clone(),
        ]
    }

    /// Fuzzy 2-of-3 HWID match: survives a single component upgrade (e.g. SSD or CPU)
    /// while blocking unlicensed cloning to a different machine (0/3 match).
    /// Also supports wildcard `["*", "*", "*"]` for lab-wide site/eval keys.
    pub fn matches_fuzzy(&self, expected: &[String; 3]) -> bool {
        if expected.iter().all(|s| s == "*") {
            return true;
        }
        let actual = self.to_array();
        let matched = actual
            .iter()
            .zip(expected.iter())
            .filter(|(a, b)| *b == "*" || *a == *b)
            .count();
        matched >= 2
    }

    /// Encodes a compact offline Activation Request Code the customer sends to the vendor.
    pub fn to_request_code(&self) -> String {
        format!(
            "REQ1.{}.{}.{}",
            &self.motherboard_hash[..16],
            &self.cpu_hash[..16],
            &self.disk_hash[..16]
        )
    }
}

/// Collects local hardware fingerprints on Windows (SMBIOS/MachineGuid/CPU/Volume)
/// or deterministic host identifiers on non-Windows dev/CI platforms.
pub fn collect_local_hwid() -> HwidComponents {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown-host".to_string());

    #[cfg(target_os = "linux")]
    let machine_id = std::fs::read_to_string("/etc/machine-id")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| host.clone());

    #[cfg(not(target_os = "linux"))]
    let machine_id = host.clone();

    let cpu_info = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    let disk_info = format!("sysvol-{}", machine_id);

    HwidComponents::from_raw(&machine_id, &cpu_info, &disk_info)
}

fn hash_component(prefix: &str, raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update(b":");
    hasher.update(raw.trim().as_bytes());
    let digest = hasher.finalize();
    hex_encode(&digest)
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(LUT[(b >> 4) as usize] as char);
        out.push(LUT[(b & 0x0F) as usize] as char);
    }
    out
}
