#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use classgrid_license::{
    decode_key_bytes, embedded_vendor_verifying_key, encode_key_bytes, format_pubkey_rust_array,
    generate_keypair, issue_license, now_unix_secs, render_embedded_key_rs_source,
    verify_license_signature_only, HwidComponents, LicensePayload,
};
use classgrid_sys::self_protect::hash_uninstall_password;
use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::Deserialize;

fn documents_subdir(name: &str) -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Documents").join(name)
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(name)
    } else {
        std::env::temp_dir().join(name)
    }
}

fn sanitize_filename(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if ch == ' ' || ch == '-' || ch == '_' {
            if !out.ends_with('_') {
                out.push('_');
            }
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "ClassGrid_Customer".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueLicenseRequest {
    private_key_b64: String,
    org: String,
    edition: Option<String>,
    seats: u32,
    expires_days: u64,
    hwid_spec: String,
    save_to_disk: bool,
}

#[tauri::command]
fn generate_vendor_keypair(out_dir: Option<String>) -> Result<serde_json::Value, String> {
    let dir = out_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| documents_subdir("ClassGrid_VendorKeys"));

    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Không tạo được thư mục lưu khóa {}: {e}", dir.display()))?;

    let (sk, vk) = generate_keypair();
    let sk_b64 = encode_key_bytes(&sk.to_bytes());
    let vk_b64 = encode_key_bytes(&vk.to_bytes());
    let rust_bytes = format_pubkey_rust_array(&vk.to_bytes());
    let embedded_rs = render_embedded_key_rs_source(&vk);

    let sk_path = dir.join("vendor_ed25519.key");
    let vk_path = dir.join("vendor_ed25519.pub");
    let rs_path = dir.join("embedded_key.rs");

    std::fs::write(&sk_path, &sk_b64)
        .map_err(|e| format!("Không ghi được file private key: {e}"))?;
    std::fs::write(&vk_path, &vk_b64)
        .map_err(|e| format!("Không ghi được file public key: {e}"))?;
    std::fs::write(&rs_path, &embedded_rs)
        .map_err(|e| format!("Không ghi được file embedded_key.rs: {e}"))?;

    Ok(serde_json::json!({
        "outDir": dir.to_string_lossy(),
        "privateKeyPath": sk_path.to_string_lossy(),
        "publicKeyPath": vk_path.to_string_lossy(),
        "embeddedKeyRsPath": rs_path.to_string_lossy(),
        "privateKeyB64": sk_b64,
        "publicKeyB64": vk_b64,
        "rustByteArray": rust_bytes,
        "embeddedKeyRsSource": embedded_rs,
    }))
}

#[tauri::command]
fn convert_pub_to_embedded_rs(
    public_key_b64: String,
    save_to_disk: bool,
) -> Result<serde_json::Value, String> {
    let bytes = decode_key_bytes(&public_key_b64)
        .map_err(|e| format!("Public key không đúng định dạng Base64URL 32 byte: {e}"))?;
    let vk = VerifyingKey::from_bytes(&bytes)
        .map_err(|e| format!("Public key Ed25519 không hợp lệ: {e}"))?;
    let rust_bytes = format_pubkey_rust_array(&vk.to_bytes());
    let embedded_rs = render_embedded_key_rs_source(&vk);

    let mut saved_path = String::new();
    if save_to_disk {
        let dir = documents_subdir("ClassGrid_VendorKeys");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Không tạo được thư mục {}: {e}", dir.display()))?;
        let p = dir.join("embedded_key.rs");
        std::fs::write(&p, &embedded_rs)
            .map_err(|e| format!("Không ghi được file embedded_key.rs: {e}"))?;
        saved_path = p.to_string_lossy().to_string();
    }

    Ok(serde_json::json!({
        "rustByteArray": rust_bytes,
        "embeddedKeyRsSource": embedded_rs,
        "savedPath": saved_path,
    }))
}

#[tauri::command]
fn issue_customer_license(req: IssueLicenseRequest) -> Result<serde_json::Value, String> {
    if req.org.trim().is_empty() {
        return Err("Vui lòng nhập Tên trường / Đơn vị khách hàng.".into());
    }
    if req.seats == 0 || req.seats > 2000 {
        return Err("Số lượng máy học sinh phải từ 1 đến 2000.".into());
    }

    let sk_bytes = decode_key_bytes(&req.private_key_b64)
        .map_err(|e| format!("Khóa bí mật vendor_ed25519.key không hợp lệ: {e}"))?;
    let signing_key = SigningKey::from_bytes(&sk_bytes);

    let hwid_components = HwidComponents::parse_hwid_spec(&req.hwid_spec)?;
    let now = now_unix_secs();
    let expires_at = if req.expires_days == 0 {
        0
    } else {
        now + req.expires_days * 86_400
    };

    let edition = req
        .edition
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "PRO".into());

    let payload = LicensePayload {
        version: 1,
        lic_id: format!("CG-{now}"),
        org: req.org.trim().to_string(),
        edition,
        max_seats: req.seats,
        features: vec![
            "broadcast".into(),
            "student_exhibit".into(),
            "audio_opus".into(),
            "remote_ctrl".into(),
            "web_filter".into(),
            "app_block".into(),
            "file_sync".into(),
            "offline_updater".into(),
        ],
        hwid_components: hwid_components.clone(),
        issued_at: now,
        expires_at,
    };

    let token = issue_license(&signing_key, &payload)
        .map_err(|e| format!("Ký bản quyền Ed25519 thất bại: {e}"))?;

    let mut file_path = String::new();
    let mut folder_path = String::new();
    if req.save_to_disk {
        let dir = documents_subdir("ClassGrid_Issued_Licenses");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Không tạo được thư mục lưu bản quyền: {e}"))?;
        let fname = format!("{}_{}may.cglic", sanitize_filename(&payload.org), payload.max_seats);
        let full = dir.join(fname);
        std::fs::write(&full, &token)
            .map_err(|e| format!("Không ghi được file .cglic: {e}"))?;
        file_path = full.to_string_lossy().to_string();
        folder_path = dir.to_string_lossy().to_string();
    }

    let is_wildcard = hwid_components.iter().all(|s| s == "*");

    Ok(serde_json::json!({
        "token": token,
        "filePath": file_path,
        "folderPath": folder_path,
        "licId": payload.lic_id,
        "org": payload.org,
        "edition": payload.edition,
        "maxSeats": payload.max_seats,
        "isPerpetual": payload.is_perpetual(),
        "expiresAt": payload.expires_at,
        "isWildcardHwid": is_wildcard,
    }))
}

#[tauri::command]
fn verify_customer_license(
    token: String,
    public_key_b64: Option<String>,
) -> Result<serde_json::Value, String> {
    let (vk, source_label) = match public_key_b64.filter(|s| !s.trim().is_empty()) {
        Some(raw) => {
            let bytes = decode_key_bytes(&raw)
                .map_err(|e| format!("File vendor_ed25519.pub không hợp lệ: {e}"))?;
            let key = VerifyingKey::from_bytes(&bytes)
                .map_err(|e| format!("Ed25519 public key không hợp lệ: {e}"))?;
            (key, "Khóa công khai tùy chọn (vendor_ed25519.pub)")
        }
        None => (
            embedded_vendor_verifying_key(),
            "Khóa gốc đang nhúng cứng trong bản build này (embedded_key.rs)",
        ),
    };

    let payload = verify_license_signature_only(&token, &vk)
        .map_err(|e| format!("CHỮ KÝ KHÔNG HỢP LỆ ({source_label}): {e}"))?;

    let is_wildcard = payload.hwid_components.iter().all(|s| s == "*");

    Ok(serde_json::json!({
        "valid": true,
        "checkedWith": source_label,
        "licId": payload.lic_id,
        "org": payload.org,
        "edition": payload.edition,
        "maxSeats": payload.max_seats,
        "issuedAt": payload.issued_at,
        "expiresAt": payload.expires_at,
        "isPerpetual": payload.is_perpetual(),
        "isWildcardHwid": is_wildcard,
        "features": payload.features,
    }))
}

#[tauri::command]
fn hash_uninstall_password_cmd(password: String) -> Result<serde_json::Value, String> {
    if password.trim().len() < 8 {
        return Err("Mật khẩu gỡ cài đặt nên có tối thiểu 8 ký tự.".into());
    }
    let hash = hash_uninstall_password(password.trim())
        .map_err(|e| format!("Không băm được Argon2id: {e}"))?;
    Ok(serde_json::json!({ "argon2Hash": hash }))
}

#[tauri::command]
fn open_folder_in_explorer(path: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("Đường dẫn trống.".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Không mở được Explorer: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            generate_vendor_keypair,
            convert_pub_to_embedded_rs,
            issue_customer_license,
            verify_customer_license,
            hash_uninstall_password_cmd,
            open_folder_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error running ClassGrid License Studio");
}
