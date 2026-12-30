//! Embedded Vendor Ed25519 Public Key (Commercial Anti-Crack Hardening).
//!
//! Storing the vendor's Ed25519 public key in an external `.pub` file allows trivial
//! license cracking by replacing the file with an attacker's own keypair.
//!
//! Commercial release builds (`--release`) ALWAYS verify `.cglic` licenses and signed
//! offline updates (`F14`) against this compiled-in key and explicitly reject external
//! `--pubkey` CLI overrides. Debug/test builds still permit `--pubkey` for automated tests.

use std::path::Path;

use ed25519_dalek::{SigningKey, VerifyingKey};

#[cfg(debug_assertions)]
use crate::decode_key_bytes;

/// Compile-time XOR mask applied to the embedded 32-byte Ed25519 public key so raw key bytes
/// do not appear verbatim in binary `strings` dumps.
const KEY_OBFUSCATION_MASK: [u8; 32] = [
    0x5A, 0xC3, 0x19, 0xE4, 0x72, 0x0B, 0x8F, 0x3D,
    0xA1, 0x66, 0x2E, 0xD9, 0x4C, 0xF0, 0x83, 0x15,
    0x9B, 0x47, 0xE2, 0x38, 0xC5, 0x1A, 0x7F, 0x60,
    0x24, 0xB8, 0x51, 0x9E, 0x0D, 0xEA, 0x73, 0x49,
];

/// Default masked Ed25519 vendor public key (replace with production HSM-backed vendor public
/// key masked by `KEY_OBFUSCATION_MASK` prior to final commercial signing).
/// Generated from canonical valid Ed25519 point so verification is mathematically sound.
// BEGIN_VENDOR_PUBKEY
const MASKED_VENDOR_PUBKEY: [u8; 32] = mask_vendor_key_const([
    0xD7, 0x5A, 0x98, 0x01, 0x82, 0xB1, 0x0A, 0xB7,
    0xD5, 0x4B, 0xFE, 0xD3, 0xC9, 0x64, 0x07, 0x3A,
    0x0E, 0xE1, 0x72, 0xF3, 0xDA, 0xA6, 0x23, 0x25,
    0xAF, 0x02, 0x1A, 0x68, 0xF7, 0x07, 0x51, 0x1A,
]);
// END_VENDOR_PUBKEY

/// Helper to XOR-mask/unmask a 32-byte key at compile time or runtime.
pub const fn mask_vendor_key_const(raw: [u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = raw[i] ^ KEY_OBFUSCATION_MASK[i];
        i += 1;
    }
    out
}

/// Reconstructs the compiled-in vendor Ed25519 [`VerifyingKey`].
pub fn embedded_vendor_verifying_key() -> VerifyingKey {
    let raw = mask_vendor_key_const(MASKED_VENDOR_PUBKEY);
    VerifyingKey::from_bytes(&raw).expect("embedded vendor Ed25519 public key must be valid")
}

/// Resolves the vendor Ed25519 public key according to commercial security rules:
/// - In `--release` builds (`not(debug_assertions)`): external `override_path` is REJECTED
///   to prevent `.pub` file swapping cracks; returns the compiled-in vendor key.
/// - In debug/test builds (`debug_assertions`): permits loading `override_path` for local
///   testing and falls back to the embedded key when `None`.
pub fn resolve_vendor_verifying_key(override_path: Option<&Path>) -> Result<VerifyingKey, String> {
    if let Some(path) = override_path {
        #[cfg(not(debug_assertions))]
        {
            let _ = path;
            return Err(
                "security policy: external --pubkey override is forbidden in commercial release builds"
                    .to_string(),
            );
        }
        #[cfg(debug_assertions)]
        {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read dev pubkey {}: {e}", path.display()))?;
            let bytes = decode_key_bytes(&raw).map_err(|e| format!("invalid dev pubkey: {e}"))?;
            return VerifyingKey::from_bytes(&bytes)
                .map_err(|e| format!("invalid Ed25519 key: {e}"));
        }
    }
    Ok(embedded_vendor_verifying_key())
}

/// Formats a newly generated vendor `VerifyingKey` into the masked Rust array literal
/// for pasting into `embedded_key.rs` during commercial release key rotation.
pub fn format_masked_key_for_release(signing_key: &SigningKey) -> [u8; 32] {
    mask_vendor_key_const(signing_key.verifying_key().to_bytes())
}

/// Formats 32 raw Ed25519 public key bytes into a 4-line Rust array literal (`0xAA, ...`).
pub fn format_pubkey_rust_array(raw_bytes: &[u8; 32]) -> String {
    let mut lines = Vec::with_capacity(4);
    for chunk in raw_bytes.chunks(8) {
        let row: Vec<String> = chunk.iter().map(|b| format!("0x{b:02X}")).collect();
        lines.push(format!("    {},", row.join(", ")));
    }
    lines.join("\n")
}

/// Generates a complete, self-preserving drop-in replacement for
/// `crates/classgrid-license/src/embedded_key.rs` containing the vendor's newly generated
/// Ed25519 public key (0 PowerShell needed).
pub fn render_embedded_key_rs_source(verifying_key: &VerifyingKey) -> String {
    const SELF_TEMPLATE: &str = include_str!("embedded_key.rs");
    const START_MARK: &str = "// BEGIN_VENDOR_PUBKEY";
    const END_MARK: &str = "// END_VENDOR_PUBKEY";
    let raw_literal = format_pubkey_rust_array(&verifying_key.to_bytes());
    let replacement = format!(
        "{START_MARK}\nconst MASKED_VENDOR_PUBKEY: [u8; 32] = mask_vendor_key_const([\n{raw_literal}\n]);\n{END_MARK}"
    );
    if let (Some(s), Some(e)) = (SELF_TEMPLATE.find(START_MARK), SELF_TEMPLATE.find(END_MARK)) {
        let mut out = String::with_capacity(SELF_TEMPLATE.len() + 64);
        out.push_str(&SELF_TEMPLATE[..s]);
        out.push_str(&replacement);
        out.push_str(&SELF_TEMPLATE[e + END_MARK.len()..]);
        out
    } else {
        replacement
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_vendor_key_reconstructs_valid_ed25519_point() {
        let vk = embedded_vendor_verifying_key();
        assert_eq!(vk.as_bytes().len(), 32);
        // Raw bytes must not equal masked bytes
        assert_ne!(vk.to_bytes(), MASKED_VENDOR_PUBKEY);
    }

    #[test]
    fn mask_is_involution() {
        let (sk, vk) = crate::generate_keypair();
        let masked = format_masked_key_for_release(&sk);
        assert_eq!(mask_vendor_key_const(masked), vk.to_bytes());
    }

    #[test]
    fn renders_valid_embedded_key_source() {
        let (_, vk) = crate::generate_keypair();
        let src = render_embedded_key_rs_source(&vk);
        let expected_row = format_pubkey_rust_array(&vk.to_bytes());
        assert!(src.contains(&expected_row));
        assert!(src.contains("BEGIN_VENDOR_PUBKEY"));
        assert!(src.contains("END_VENDOR_PUBKEY"));
        assert!(src.contains("resolve_vendor_verifying_key"));
    }
}
