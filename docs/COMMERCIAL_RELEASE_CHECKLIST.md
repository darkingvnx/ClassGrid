# ClassGrid Commercial Release & Field Verification Checklist

## 1. Security & Anti-Crack Sign-Off (Implemented in Code)
- [x] **Embedded Ed25519 Vendor Public Key** (`crates/classgrid-license/src/embedded_key.rs`): XOR-masked inside compiled binary; `--pubkey` CLI overrides rejected in `--release` builds.
- [x] **Windows DPAPI Secret Store** (`crates/classgrid-sys/src/dpapi_store.rs`): Classroom Noise PSK, License Token, and Uninstall Hash sealed with `CryptProtectData(CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN)`.
- [x] **Dual-Side Floating License Enforcement**: Both Teacher (`TeacherController`) and Student (`ClassGrid.Service.exe`) independently verify the vendor Ed25519 signature and `seat_index <= max_seats`.
- [x] **Crash-Safe C1 Rollback Journal & Dead-Man's Switch**: Automatically reconciles lingering WFP/DNS/USBSTOR/LockDesktop state on service boot or when Teacher heartbeat stops > 45s.
- [x] **MSI Uninstall Guard + Policy Cleanup** (`installer/custom-actions/src/lib.rs`, `installer/wix/ClassGridStudent.wxs`): Verifies Argon2id password in both UI and `/qn` GPO mode, unlocks Service DACL only when valid, restores USBSTOR & Rollback Journal, and removes Firewall rules cleanly.

## 2. Before Public Commercial Distribution (Operator Action Required)
1. **Rotate Production Vendor Keypair:**
   - Generate offline HSM/air-gapped Ed25519 keypair via `license-generator`.
   - Paste masked public key bytes (`format_masked_key_for_release`) into `crates/classgrid-license/src/embedded_key.rs`.
   - Keep private signing key strictly offline (never commit to Git).
2. **EV Code Signing (Authenticode + RFC 3161 Timestamp):**
   - Configure `CODESIGN_PFX_B64` and `CODESIGN_PFX_PASSWORD` in GitHub Repository Secrets to enable automatic signing in `.github/workflows/release-windows.yml`.
   - Submit the signed `ClassGridStudent_1.0.0_x64.msi` and `ClassGrid Teacher Console` installer to **Microsoft Security Intelligence (Software Developer Portal)** to prevent Windows Defender / SmartScreen false positives on school PCs.
3. **Real Windows 10/11 Lab Field Matrix (Minimum 1 Pilot Lab before mass rollout):**
   - Test DXGI + Media Foundation HW H.264 encode/decode across **Intel UHD QuickSync**, **NVIDIA NVENC**, **AMD AMF**, and older integrated GPUs (verifying clean fallback).
   - Test **Hot-Unplug LAN Cable** during Lock Screen + Exam Mode: confirm C1 Dead-Man's Switch unlocks desktop and restores DNS/Internet/USB automatically within 45–60 seconds.
   - Test **GPO Silent Install & Uninstall**:
     - Install: `msiexec /i ClassGridStudent_1.0.0_x64.msi TEACHER_IP="192.168.1.10:49200" CLASSROOM_ID="LAB-01" UNINSTALL_HASH="<argon2id>" /qn`
     - Unauthorized uninstall (must abort with exit code `1602`): `msiexec /x ClassGridStudent_1.0.0_x64.msi /qn`
     - Authorized uninstall (must succeed & keep Internet/USB working): `msiexec /x ClassGridStudent_1.0.0_x64.msi UNINSTALL_PWD="<password>" /qn`
