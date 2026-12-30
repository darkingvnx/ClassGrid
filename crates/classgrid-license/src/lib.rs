pub mod embedded_key;
pub mod hwid;
pub mod seat_manager;
pub mod updater;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use embedded_key::{
    embedded_vendor_verifying_key, format_masked_key_for_release, format_pubkey_rust_array,
    mask_vendor_key_const, render_embedded_key_rs_source, resolve_vendor_verifying_key,
};
pub use hwid::{collect_local_hwid, HwidComponents};
pub use seat_manager::{
    check_clock_rollback, now_unix_secs, verify_seat_lease_student_side, ActiveSeat, SeatManager,
};
pub use updater::{
    sign_update_manifest, verify_signed_update_manifest, verify_update_package_bytes,
    UpdateManifest,
};

pub const LICENSE_PREFIX: &str = "CG1";

#[derive(Debug, Error)]
pub enum LicenseError {
    #[error("malformed license token format (expected CG1.<payload>.<signature>)")]
    MalformedFormat,
    #[error("base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("JSON payload error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid Ed25519 signature length or encoding")]
    InvalidSignatureEncoding,
    #[error("Ed25519 cryptographic signature verification failed")]
    InvalidSignature,
    #[error("hardware ID mismatch (requires at least 2 of 3 components to match)")]
    HwidMismatch,
    #[error("license expired at unix timestamp {expires_at}")]
    Expired { expires_at: u64 },
    #[error("floating LAN seat limit exceeded (max_seats = {max_seats})")]
    SeatLimitExceeded { max_seats: u32 },
    #[error("system clock rollback detected (high_water={high_water_mark_unix}, now={now_unix})")]
    ClockRollbackDetected {
        high_water_mark_unix: u64,
        now_unix: u64,
    },
}

/// Canonical commercial license payload signed by the vendor's offline Ed25519 private key.
/// Supports both Perpetual (`expires_at == 0`) and Subscription (`expires_at > 0`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LicensePayload {
    pub version: u8,
    pub lic_id: String,
    pub org: String,
    pub edition: String,
    pub max_seats: u32,
    pub features: Vec<String>,
    /// 3 SHA-256 component hashes `[motherboard, cpu, disk]` (or `["*","*","*"]` for eval/site).
    pub hwid_components: [String; 3],
    pub issued_at: u64,
    /// `0` = Perpetual license; non-zero = Unix timestamp expiration for Subscription.
    pub expires_at: u64,
}

impl LicensePayload {
    pub fn is_perpetual(&self) -> bool {
        self.expires_at == 0
    }

    pub fn has_feature(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature || f == "*")
    }
}

/// Generates a new Ed25519 vendor keypair (used only by internal `license-generator`).
pub fn generate_keypair() -> (SigningKey, VerifyingKey) {
    let mut rng = rand::rngs::OsRng;
    let signing_key = SigningKey::generate(&mut rng);
    let verifying_key = signing_key.verifying_key();
    (signing_key, verifying_key)
}

/// Signs a `LicensePayload` into the portable `.cglic` token format:
/// `CG1.<base64url(payload_json)>.<base64url(ed25519_sig)>`
pub fn issue_license(
    signing_key: &SigningKey,
    payload: &LicensePayload,
) -> Result<String, LicenseError> {
    let payload_bytes = serde_json::to_vec(payload)?;
    let signature: Signature = signing_key.sign(&payload_bytes);
    let encoded_payload = URL_SAFE_NO_PAD.encode(&payload_bytes);
    let encoded_sig = URL_SAFE_NO_PAD.encode(signature.to_bytes());
    Ok(format!("{LICENSE_PREFIX}.{encoded_payload}.{encoded_sig}"))
}

/// Verifies only the Ed25519 cryptographic signature and returns the payload.
/// Used by Student Agents during Dual-Side Enforcement (since HWID binds to Teacher PC).
pub fn verify_license_signature_only(
    token: &str,
    verifying_key: &VerifyingKey,
) -> Result<LicensePayload, LicenseError> {
    let trimmed = token.trim();
    let mut parts = trimmed.split('.');
    let prefix = parts.next().ok_or(LicenseError::MalformedFormat)?;
    let payload_b64 = parts.next().ok_or(LicenseError::MalformedFormat)?;
    let sig_b64 = parts.next().ok_or(LicenseError::MalformedFormat)?;
    if prefix != LICENSE_PREFIX || parts.next().is_some() {
        return Err(LicenseError::MalformedFormat);
    }

    let payload_bytes = URL_SAFE_NO_PAD.decode(payload_b64)?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64)?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| LicenseError::InvalidSignatureEncoding)?;
    let signature = Signature::from_bytes(&sig_arr);

    verifying_key
        .verify(&payload_bytes, &signature)
        .map_err(|_| LicenseError::InvalidSignature)?;

    let payload: LicensePayload = serde_json::from_slice(&payload_bytes)?;
    Ok(payload)
}

/// Full Teacher-side offline license verification:
/// 1. Ed25519 cryptographic signature check
/// 2. Fuzzy 2-of-3 HWID hardware match
/// 3. Expiration check (bypassed when `expires_at == 0` Perpetual)
pub fn verify_teacher_license(
    token: &str,
    verifying_key: &VerifyingKey,
    local_hwid: &HwidComponents,
    now_unix: u64,
) -> Result<LicensePayload, LicenseError> {
    let payload = verify_license_signature_only(token, verifying_key)?;

    if !local_hwid.matches_fuzzy(&payload.hwid_components) {
        return Err(LicenseError::HwidMismatch);
    }

    if payload.expires_at > 0 && now_unix > payload.expires_at {
        return Err(LicenseError::Expired {
            expires_at: payload.expires_at,
        });
    }

    Ok(payload)
}

/// Encodes a 32-byte Ed25519 key to Base64Url for CLI/config transport.
pub fn encode_key_bytes(bytes: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodes a Base64Url-encoded 32-byte Ed25519 key.
pub fn decode_key_bytes(s: &str) -> Result<[u8; 32], LicenseError> {
    let raw = URL_SAFE_NO_PAD.decode(s.trim())?;
    raw.try_into()
        .map_err(|_| LicenseError::InvalidSignatureEncoding)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload(hwid: &HwidComponents, max_seats: u32, expires_at: u64) -> LicensePayload {
        LicensePayload {
            version: 1,
            lic_id: "CG-2026-0001".into(),
            org: "THPT Nguyen Trai - Lab 01".into(),
            edition: "PRO".into(),
            max_seats,
            features: vec![
                "broadcast".into(),
                "remote_ctrl".into(),
                "web_filter".into(),
                "app_block".into(),
                "file_sync".into(),
            ],
            hwid_components: hwid.to_array(),
            issued_at: 1_700_000_000,
            expires_at,
        }
    }

    #[test]
    fn ed25519_issue_and_verify_perpetual_with_fuzzy_hwid() {
        let (sk, vk) = generate_keypair();
        let original_hwid = HwidComponents::from_raw("MB-991", "INTEL-I7", "NVME-001");
        let payload = sample_payload(&original_hwid, 80, 0);

        let token = issue_license(&sk, &payload).unwrap();
        // Exact HWID passes
        let verified = verify_teacher_license(&token, &vk, &original_hwid, 1_800_000_000).unwrap();
        assert_eq!(verified.max_seats, 80);
        assert!(verified.is_perpetual());

        // Single component replaced (e.g., new SSD) still passes 2-of-3 fuzzy match
        let upgraded_ssd = HwidComponents::from_raw("MB-991", "INTEL-I7", "NVME-NEW-999");
        assert!(verify_teacher_license(&token, &vk, &upgraded_ssd, 1_800_000_000).is_ok());

        // Different machine (only 0 or 1 match) is rejected
        let stolen_pc = HwidComponents::from_raw("MB-OTHER", "AMD-RYZEN", "NVME-001");
        assert!(matches!(
            verify_teacher_license(&token, &vk, &stolen_pc, 1_800_000_000),
            Err(LicenseError::HwidMismatch)
        ));
    }

    #[test]
    fn rejects_tampered_payload_and_wrong_key() {
        let (sk, vk) = generate_keypair();
        let (_, other_vk) = generate_keypair();
        let hwid = HwidComponents::from_raw("MB-1", "CPU-1", "DSK-1");
        let token = issue_license(&sk, &sample_payload(&hwid, 40, 0)).unwrap();

        // Wrong verifying key fails
        assert!(matches!(
            verify_teacher_license(&token, &other_vk, &hwid, 1_750_000_000),
            Err(LicenseError::InvalidSignature)
        ));

        // Attacker alters payload to raise 40 -> 100 seats without vendor private key
        let parts: Vec<&str> = token.split('.').collect();
        let mut fake_payload = sample_payload(&hwid, 100, 0);
        fake_payload.max_seats = 100;
        let forged_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&fake_payload).unwrap());
        let forged = format!("CG1.{forged_b64}.{}", parts[2]);
        assert!(matches!(
            verify_teacher_license(&forged, &vk, &hwid, 1_750_000_000),
            Err(LicenseError::InvalidSignature)
        ));
    }

    #[test]
    fn floating_seats_and_dual_side_enforcement_for_80_clients() {
        let (sk, vk) = generate_keypair();
        let hwid = HwidComponents::from_raw("MB-LAB", "CPU-LAB", "DSK-LAB");
        let token = issue_license(&sk, &sample_payload(&hwid, 80, 0)).unwrap();
        let mut mgr = SeatManager::new(80, 60, token.clone());
        let t0 = 1_750_000_000;

        for i in 1..=80 {
            let seat = mgr.acquire_or_renew(&format!("PC-{i:02}"), t0).unwrap();
            assert_eq!(seat.seat_index, i);
            // Student independently verifies vendor signature + seat bounds
            verify_seat_lease_student_side(&token, &vk, seat.seat_index, t0).unwrap();
        }

        // 81st client rejected
        assert!(matches!(
            mgr.acquire_or_renew("PC-81", t0),
            Err(LicenseError::SeatLimitExceeded { max_seats: 80 })
        ));

        // Even if Teacher binary was patched to assign seat 81, Student rejects it!
        assert!(matches!(
            verify_seat_lease_student_side(&token, &vk, 81, t0),
            Err(LicenseError::SeatLimitExceeded { max_seats: 80 })
        ));

        // After 61 seconds without heartbeat, expired seats are reclaimed automatically
        let seat_reclaimed = mgr.acquire_or_renew("PC-81", t0 + 61).unwrap();
        assert_eq!(seat_reclaimed.seat_index, 1);
    }

    #[test]
    fn subscription_expiry_and_deep_freeze_clock_guard() {
        let (sk, vk) = generate_keypair();
        let hwid = HwidComponents::from_raw("MB-1", "CPU-1", "DSK-1");

        // Subscription expires at 1_800_000_000
        let sub_payload = sample_payload(&hwid, 80, 1_800_000_000);
        let sub_token = issue_license(&sk, &sub_payload).unwrap();
        assert!(matches!(
            verify_teacher_license(&sub_token, &vk, &hwid, 1_800_000_001),
            Err(LicenseError::Expired { .. })
        ));

        // Clock rolled back by 48h triggers guard on subscription
        assert!(matches!(
            check_clock_rollback(&sub_payload, 1_790_000_000, 1_790_000_000 - 48 * 3600),
            Err(LicenseError::ClockRollbackDetected { .. })
        ));

        // Perpetual license bypasses clock guard (Deep Freeze safe)
        let perp_payload = sample_payload(&hwid, 80, 0);
        assert!(check_clock_rollback(&perp_payload, 1_790_000_000, 1_700_000_000).is_ok());
    }

    #[test]
    fn signed_offline_updater_verifies_package_and_rejects_tampering() {
        use sha2::{Digest, Sha256};

        let (sk, vk) = generate_keypair();
        let fake_msi = b"MSI-BINARY-PAYLOAD-CLASSGRID-0.2.0";
        let mut h = Sha256::new();
        h.update(fake_msi);
        let sha_hex = hwid::hex_encode(&h.finalize());

        let manifest = UpdateManifest {
            target_version: "0.2.0".into(),
            min_current_version: "0.1.0".into(),
            package_filename: "ClassGridStudent_0.2.0.msi".into(),
            package_size_bytes: fake_msi.len() as u64,
            package_sha256_hex: sha_hex,
            release_notes: "Performance improvements".into(),
        };

        let (json, sig) = sign_update_manifest(&sk, &manifest).unwrap();
        let verified = verify_signed_update_manifest(&json, &sig, &vk).unwrap();
        assert_eq!(verified, manifest);
        assert!(verify_update_package_bytes(&verified, fake_msi).is_ok());

        // Tampered MSI binary fails SHA-256 verification
        assert!(verify_update_package_bytes(&verified, b"TAMPERED-MSI-BINARY-PAYLOAD-0.2.0!").is_err());

        // Tampered manifest fails Ed25519 signature check
        let tampered_json = json.replace("0.2.0", "9.9.9");
        assert!(verify_signed_update_manifest(&tampered_json, &sig, &vk).is_err());
    }
}
