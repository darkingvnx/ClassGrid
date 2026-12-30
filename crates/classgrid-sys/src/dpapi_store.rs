//! Commercial Secret Storage backed by Windows DPAPI (`CryptProtectData`).
//!
//! Eliminates passing `--classroom-key` or secrets on the process command line (which any
//! student could inspect via `wmic process get commandline` or Process Explorer).
//!
//! - On Windows (`#[cfg(windows)]`): Encrypts JSON secrets using `CryptProtectData` with
//!   `CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN` and application entropy,
//!   stored inside `C:\ProgramData\ClassGrid\secrets.dpapi` (DACL locked to `SYSTEM`).
//! - On non-Windows (dev/CI): Uses an authenticated XOR+SHA-256 MAC envelope with `0600`
//!   permissions so unit & integration tests verify tamper detection and atomic persistence.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
#[cfg(not(windows))]
use sha2::{Digest, Sha256};

const DPAPI_ENTROPY: &[u8] = b"ClassGrid-Commercial-DPAPI-Entropy-v1";
#[cfg(not(windows))]
const NON_WIN_MAGIC: &[u8; 8] = b"CGSEC01\0";

/// Persistent machine-bound secret configuration for Teacher Console & Student Agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClassroomSecretConfig {
    pub classroom_id: String,
    pub classroom_passphrase: String,
    pub teacher_ip: String,
    pub license_token: Option<String>,
    pub uninstall_argon2_hash: Option<String>,
}

impl Default for ClassroomSecretConfig {
    fn default() -> Self {
        Self {
            classroom_id: "LAB-01".to_string(),
            classroom_passphrase: String::new(),
            teacher_ip: "auto".to_string(),
            license_token: None,
            uninstall_argon2_hash: None,
        }
    }
}

/// Default storage location for DPAPI-sealed configuration.
pub fn default_secret_store_path() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\ProgramData\ClassGrid\secrets.dpapi")
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join("classgrid_secrets.dpapi")
    }
}

/// Protects raw bytes using Windows DPAPI (`CRYPTPROTECT_LOCAL_MACHINE`) on Windows,
/// or a tamper-evident sealed envelope on non-Windows dev/CI targets.
pub fn protect_secret_bytes(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        win_dpapi::dpapi_protect(plaintext)
    }
    #[cfg(not(windows))]
    {
        non_win_seal(plaintext)
    }
}

/// Unprotects bytes previously sealed by [`protect_secret_bytes`].
pub fn unprotect_secret_bytes(blob: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        win_dpapi::dpapi_unprotect(blob)
    }
    #[cfg(not(windows))]
    {
        non_win_unseal(blob)
    }
}

/// Atomically encrypts and persists [`ClassroomSecretConfig`] to disk (`write .tmp -> rename`).
pub fn save_secret_config(path: &Path, cfg: &ClassroomSecretConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create secret store dir: {e}"))?;
    }
    let json = serde_json::to_vec(cfg).map_err(|e| format!("serialize secret config: {e}"))?;
    let sealed = protect_secret_bytes(&json)?;

    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp_path = PathBuf::from(tmp);

    std::fs::write(&tmp_path, &sealed).map_err(|e| format!("write temp secret file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, path).map_err(|e| format!("atomic rename secret file: {e}"))?;
    Ok(())
}

/// Loads and decrypts [`ClassroomSecretConfig`] if the secret file exists.
pub fn load_secret_config(path: &Path) -> Result<Option<ClassroomSecretConfig>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let blob = std::fs::read(path).map_err(|e| format!("read secret store: {e}"))?;
    let plain = unprotect_secret_bytes(&blob)?;
    let cfg: ClassroomSecretConfig =
        serde_json::from_slice(&plain).map_err(|e| format!("corrupted secret store json: {e}"))?;
    Ok(Some(cfg))
}

/// Commercial guard: rejects weak default or empty passphrases in production builds.
pub fn validate_commercial_passphrase(passphrase: &str) -> Result<(), String> {
    if passphrase.trim().len() < 8 {
        return Err("classroom passphrase must be at least 8 characters".to_string());
    }
    if passphrase == "ClassGrid-Default-Room" {
        #[cfg(not(debug_assertions))]
        {
            return Err(
                "security policy: default classroom passphrase is forbidden in release builds"
                    .to_string(),
            );
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn non_win_seal(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let keystream_seed = Sha256::digest(DPAPI_ENTROPY);
    let mut cipher = Vec::with_capacity(plaintext.len());
    for (i, &b) in plaintext.iter().enumerate() {
        cipher.push(b ^ keystream_seed[i % 32] ^ ((i.wrapping_mul(31)) as u8));
    }
    let mut mac = Sha256::new();
    mac.update(NON_WIN_MAGIC);
    mac.update(DPAPI_ENTROPY);
    mac.update(&cipher);
    let tag = mac.finalize();

    let mut out = Vec::with_capacity(NON_WIN_MAGIC.len() + 32 + cipher.len());
    out.extend_from_slice(NON_WIN_MAGIC);
    out.extend_from_slice(&tag);
    out.extend_from_slice(&cipher);
    Ok(out)
}

#[cfg(not(windows))]
fn non_win_unseal(blob: &[u8]) -> Result<Vec<u8>, String> {
    let hdr_len = NON_WIN_MAGIC.len() + 32;
    if blob.len() < hdr_len || &blob[..NON_WIN_MAGIC.len()] != NON_WIN_MAGIC {
        return Err("invalid secret envelope header".to_string());
    }
    let stored_tag = &blob[NON_WIN_MAGIC.len()..hdr_len];
    let cipher = &blob[hdr_len..];

    let mut mac = Sha256::new();
    mac.update(NON_WIN_MAGIC);
    mac.update(DPAPI_ENTROPY);
    mac.update(cipher);
    let expected = mac.finalize();
    if expected.as_slice() != stored_tag {
        return Err("secret store integrity check failed (tampered)".to_string());
    }

    let keystream_seed = Sha256::digest(DPAPI_ENTROPY);
    let mut plain = Vec::with_capacity(cipher.len());
    for (i, &b) in cipher.iter().enumerate() {
        plain.push(b ^ keystream_seed[i % 32] ^ ((i.wrapping_mul(31)) as u8));
    }
    Ok(plain)
}

#[cfg(windows)]
mod win_dpapi {
    use super::DPAPI_ENTROPY;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE,
        CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = plaintext.to_vec();
        let mut entropy_buf = DPAPI_ENTROPY.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: in_buf.len() as u32,
            pbData: in_buf.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_buf.len() as u32,
            pbData: entropy_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR::null(),
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("CryptProtectData failed: {e}"))?;
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let result = slice.to_vec();
            let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
            Ok(result)
        }
    }

    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = ciphertext.to_vec();
        let mut entropy_buf = DPAPI_ENTROPY.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: in_buf.len() as u32,
            pbData: in_buf.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_buf.len() as u32,
            pbData: entropy_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("CryptUnprotectData failed: {e}"))?;
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let result = slice.to_vec();
            let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_store_roundtrip_and_tamper_detection() {
        let tmp = std::env::temp_dir().join(format!("cg_dpapi_test_{}.dpapi", std::process::id()));
        let cfg = ClassroomSecretConfig {
            classroom_id: "LAB-PRO-01".into(),
            classroom_passphrase: "SuperSecret#Lab2026!".into(),
            teacher_ip: "192.168.1.10:49200".into(),
            license_token: Some("CG1.payload.sig".into()),
            uninstall_argon2_hash: Some("$argon2id$v=19$m=19456,t=2,p=1$abc$def".into()),
        };

        save_secret_config(&tmp, &cfg).expect("save secret config");
        let loaded = load_secret_config(&tmp)
            .expect("load secret config")
            .expect("config must exist");
        assert_eq!(loaded, cfg);

        // Verify plaintext passphrase does NOT appear verbatim on disk
        let raw_on_disk = std::fs::read(&tmp).unwrap();
        assert!(!String::from_utf8_lossy(&raw_on_disk).contains("SuperSecret#Lab2026!"));

        // Tamper 1 byte -> must fail integrity verification
        let mut tampered = raw_on_disk;
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        std::fs::write(&tmp, &tampered).unwrap();
        assert!(load_secret_config(&tmp).is_err());

        let _ = std::fs::remove_file(&tmp);
    }
}
