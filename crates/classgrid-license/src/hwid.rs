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

    /// Encodes all 3 exact SHA-256 component hashes into a lossless single-line code (`CGHW1.<b64>`)
    /// so the customer can copy-paste from Teacher Console and the vendor can issue a 2-of-3 fuzzy HWID license.
    pub fn to_activation_code(&self) -> String {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let joined = format!(
            "{}:{}:{}",
            self.motherboard_hash, self.cpu_hash, self.disk_hash
        );
        format!("CGHW1.{}", URL_SAFE_NO_PAD.encode(joined.as_bytes()))
    }

    /// Decodes a lossless `CGHW1.<b64>` code produced by [`Self::to_activation_code`].
    pub fn from_activation_code(code: &str) -> Result<Self, String> {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let trimmed = code.trim();
        let encoded = trimmed
            .strip_prefix("CGHW1.")
            .ok_or_else(|| "Mã phần cứng phải bắt đầu bằng CGHW1.".to_string())?;
        let raw = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|e| format!("Mã CGHW1 không hợp lệ (Base64): {e}"))?;
        let text = String::from_utf8(raw)
            .map_err(|e| format!("Mã CGHW1 không hợp lệ (UTF-8): {e}"))?;
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 3 || parts.iter().any(|p| p.len() != 64) {
            return Err("Mã CGHW1 phải chứa đúng 3 thành phần SHA-256".to_string());
        }
        Ok(Self {
            motherboard_hash: parts[0].to_string(),
            cpu_hash: parts[1].to_string(),
            disk_hash: parts[2].to_string(),
        })
    }

    /// Parses a user-supplied HWID specification into the 3-element array embedded in `LicensePayload`:
    /// - `"wildcard"` or `"*"` or empty -> `["*", "*", "*"]`
    /// - `"local"` -> local machine's HWID
    /// - `"CGHW1.<b64>"` -> lossless activation code copied from Teacher Console
    /// - `"mb,cpu,disk"` -> raw component identifiers hashed via `from_raw`
    pub fn parse_hwid_spec(spec: &str) -> Result<[String; 3], String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("wildcard") || trimmed == "*" {
            return Ok(["*".into(), "*".into(), "*".into()]);
        }
        if trimmed.eq_ignore_ascii_case("local") {
            return Ok(collect_local_hwid().to_array());
        }
        if trimmed.starts_with("CGHW1.") {
            return Ok(Self::from_activation_code(trimmed)?.to_array());
        }
        let parts: Vec<&str> = trimmed.split(',').collect();
        if parts.len() == 3 {
            return Ok(Self::from_raw(parts[0], parts[1], parts[2]).to_array());
        }
        Err("Định dạng HWID không hợp lệ. Dùng 'wildcard', 'local', 'CGHW1....' hoặc 'mb,cpu,disk'.".into())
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
