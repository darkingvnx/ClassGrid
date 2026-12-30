use std::env;
use std::fs;
use std::path::PathBuf;

use classgrid_license::{
    collect_local_hwid, decode_key_bytes, encode_key_bytes, generate_keypair, issue_license,
    now_unix_secs, verify_license_signature_only, HwidComponents, LicensePayload,
};
use ed25519_dalek::{SigningKey, VerifyingKey};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        std::process::exit(1);
    }

    match args[1].as_str() {
        "keygen" => cmd_keygen(&args[2..]),
        "issue" => cmd_issue(&args[2..]),
        "verify" => cmd_verify(&args[2..]),
        _ => {
            print_usage();
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!(
        "ClassGrid Offline License Generator (Ed25519)\n\n\
         Commands:\n  \
           keygen --out-dir <dir>\n  \
           issue  --private-key <path> --org <name> --seats <N> [--expires-days <D>] [--hwid wildcard|local] --out <file.cglic>\n  \
           verify --public-key <path> --license <file.cglic>"
    );
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}

fn cmd_keygen(args: &[String]) {
    let out_dir = PathBuf::from(flag_value(args, "--out-dir").unwrap_or("./keys"));
    fs::create_dir_all(&out_dir).expect("failed to create output dir");

    let (sk, vk) = generate_keypair();
    let sk_path = out_dir.join("vendor_ed25519.key");
    let vk_path = out_dir.join("vendor_ed25519.pub");

    fs::write(&sk_path, encode_key_bytes(&sk.to_bytes())).expect("failed to write private key");
    fs::write(&vk_path, encode_key_bytes(&vk.to_bytes())).expect("failed to write public key");

    println!("Generated Ed25519 vendor keypair:");
    println!("  Private key (KEEP SECRET!): {}", sk_path.display());
    println!("  Public key  (embed in app): {}", vk_path.display());
}

fn cmd_issue(args: &[String]) {
    let sk_path = flag_value(args, "--private-key").expect("missing --private-key");
    let org = flag_value(args, "--org").unwrap_or("ClassGrid Lab");
    let seats: u32 = flag_value(args, "--seats")
        .unwrap_or("80")
        .parse()
        .expect("invalid --seats");
    let expires_days: u64 = flag_value(args, "--expires-days")
        .unwrap_or("0")
        .parse()
        .expect("invalid --expires-days");
    let hwid_mode = flag_value(args, "--hwid").unwrap_or("local");
    let out_path = flag_value(args, "--out").expect("missing --out");

    let sk_raw = fs::read_to_string(sk_path).expect("failed to read private key");
    let sk_bytes = decode_key_bytes(&sk_raw).expect("invalid private key format");
    let signing_key = SigningKey::from_bytes(&sk_bytes);

    let now = now_unix_secs();
    let expires_at = if expires_days == 0 {
        0
    } else {
        now + expires_days * 86_400
    };

    let hwid_components = match hwid_mode {
        "wildcard" => ["*".into(), "*".into(), "*".into()],
        "local" => collect_local_hwid().to_array(),
        custom => {
            let parts: Vec<&str> = custom.split(',').collect();
            if parts.len() == 3 {
                HwidComponents::from_raw(parts[0], parts[1], parts[2]).to_array()
            } else {
                panic!("--hwid must be 'local', 'wildcard', or 'mb,cpu,disk'");
            }
        }
    };

    let payload = LicensePayload {
        version: 1,
        lic_id: format!("CG-{now}"),
        org: org.to_string(),
        edition: "PRO".to_string(),
        max_seats: seats,
        features: vec![
            "broadcast".into(),
            "remote_ctrl".into(),
            "web_filter".into(),
            "app_block".into(),
            "file_sync".into(),
        ],
        hwid_components,
        issued_at: now,
        expires_at,
    };

    let token = issue_license(&signing_key, &payload).expect("failed to sign license");
    fs::write(out_path, &token).expect("failed to write license file");

    println!(
        "Issued {} license -> {} (org='{}', max_seats={}, mode={})",
        if payload.is_perpetual() {
            "PERPETUAL"
        } else {
            "SUBSCRIPTION"
        },
        out_path,
        payload.org,
        payload.max_seats,
        hwid_mode
    );
}

fn cmd_verify(args: &[String]) {
    let vk_path = flag_value(args, "--public-key").expect("missing --public-key");
    let lic_path = flag_value(args, "--license").expect("missing --license");

    let vk_raw = fs::read_to_string(vk_path).expect("failed to read public key");
    let vk_bytes = decode_key_bytes(&vk_raw).expect("invalid public key");
    let verifying_key = VerifyingKey::from_bytes(&vk_bytes).expect("invalid Ed25519 public key");

    let token = fs::read_to_string(lic_path).expect("failed to read license file");
    let payload = verify_license_signature_only(&token, &verifying_key)
        .expect("INVALID LICENSE SIGNATURE");
    println!("VALID LICENSE: {payload:#?}");
}
