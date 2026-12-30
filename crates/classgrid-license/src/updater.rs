//! Ed25519-Signed Offline LAN Auto-Updater Manifest Verification (F14).
//!
//! Allows the Teacher Console to push a new `ClassGridStudent.msi` to 80 PCs over the
//! P2P K=4 Relay Tree in < 30s without Internet. Because every Student Agent verifies
//! the **Vendor Ed25519 signature** on `UpdateManifest` AND checks the package's `SHA-256`,
//! even a compromised Teacher PC or rogue LAN host CANNOT push malicious code to 80 machines!

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::hwid::hex_encode;
use crate::LicenseError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateManifest {
    pub target_version: String,
    pub min_current_version: String,
    pub package_filename: String,
    pub package_size_bytes: u64,
    pub package_sha256_hex: String,
    pub release_notes: String,
}

/// Signs an `UpdateManifest` using the vendor's offline Ed25519 private key.
/// Returns `(canonical_manifest_json, base64url_signature)`.
pub fn sign_update_manifest(
    signing_key: &SigningKey,
    manifest: &UpdateManifest,
) -> Result<(String, String), LicenseError> {
    let json = serde_json::to_string(manifest)?;
    let sig: Signature = signing_key.sign(json.as_bytes());
    Ok((json, URL_SAFE_NO_PAD.encode(sig.to_bytes())))
}

/// Verifies the vendor Ed25519 signature over `manifest_json` on each Student PC.
pub fn verify_signed_update_manifest(
    manifest_json: &str,
    signature_b64: &str,
    vendor_public_key: &VerifyingKey,
) -> Result<UpdateManifest, LicenseError> {
    let sig_bytes = URL_SAFE_NO_PAD.decode(signature_b64.trim())?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| LicenseError::InvalidSignatureEncoding)?;
    let sig = Signature::from_bytes(&sig_arr);
    vendor_public_key
        .verify(manifest_json.as_bytes(), &sig)
        .map_err(|_| LicenseError::InvalidSignature)?;

    let manifest: UpdateManifest = serde_json::from_str(manifest_json)?;
    Ok(manifest)
}

/// Verifies downloaded P2P update binary bytes against the signed manifest's SHA-256 & byte size.
pub fn verify_update_package_bytes(
    manifest: &UpdateManifest,
    package_bytes: &[u8],
) -> Result<(), LicenseError> {
    if package_bytes.len() as u64 != manifest.package_size_bytes {
        return Err(LicenseError::InvalidSignature);
    }
    let mut h = Sha256::new();
    h.update(package_bytes);
    let actual_hex = hex_encode(&h.finalize());
    if !actual_hex.eq_ignore_ascii_case(&manifest.package_sha256_hex) {
        return Err(LicenseError::InvalidSignature);
    }
    Ok(())
}
