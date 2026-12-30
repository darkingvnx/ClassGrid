# ClassGrid — Ultra-Lightweight Commercial LAN Classroom Management System

**ClassGrid** là hệ thống quản lý phòng máy mạng LAN thương mại (mô hình 1 Teacher — ≥ 80 Student Clients) dành cho Windows 10/11, được xây dựng với **lõi 100% Rust** nhằm đạt hiệu năng siêu nhẹ (**< 20 MB RAM**, **< 1% CPU** ở trạng thái nghỉ trên máy học sinh) và giải quyết triệt để lỗi giật/lag/đen màn hình khi trình chiếu đồng thời 80 máy.

> Tài liệu thiết kế kỹ thuật đầy đủ 7 phần: [docs/TECHNICAL_DESIGN.md](docs/TECHNICAL_DESIGN.md)

## Kiến trúc đã chốt

- **Lõi hệ thống (100% Rust Workspace):** Dùng chung hoàn toàn giữa Teacher và Student (`classgrid-proto`, `classgrid-net`, `classgrid-media`, `classgrid-sys`, `classgrid-license`).
- **Student Agent (100% Pure Rust, không runtime phụ thuộc):** Tách 2 tiến trình giải quyết **Windows Session 0 Isolation**:
  - `ClassGrid.Service.exe` (Session 0, `NT AUTHORITY\SYSTEM`): Mạng LAN, WFP/DNS Net Blocker, ETW App Blocker, File Transfer, Watchdog.
  - `ClassGrid.SessionHost.exe` (Interactive User Session với `SYSTEM` token): DXGI Capture, D3D11 Hardware Broadcast Viewer, `SendInput`, `CreateDesktopW` Lock Screen.
- **Broadcast 1-to-80 không lag / không đen màn hình:**
  - **Adaptive Dual-Mode Transport:** Tự động dò Switch LAN (`Active Probe`), chọn **UDP Multicast + Reed-Solomon FEC (`reed-solomon-simd`) + Token-Bucket Pacer** hoặc tự động fallback sang **Hierarchical Relay Tree (Fan-out K=5, 3 tầng)** kèm **Self-Healing** khi nút trung gian mất kết nối.
  - **Variable Frame Rate + Hybrid Sharp-Text:** Chụp DXGI Dirty-Rect, mã hóa Hardware H.264 (MFT/NVENC/QSV/AMF) + tinh chỉnh chữ sắc nét khi màn hình dừng.
- **Bảo mật thương mại:**
  - **Offline/LAN Ed25519 Licensing:** Hỗ trợ cả **Perpetual** và **Subscription**, ràng buộc phần cứng **Fuzzy HWID (2-of-3)**, **Floating LAN Seats** có xác thực 2 chiều (**Dual-Side Enforcement** chống patch Teacher).
  - **Self-Protection & Uninstall Password:** DACL khóa Service/Process/Thư mục + Argon2id hash + WiX v4 MSI Custom Action.
- **Teacher Console UI:** Tauri v2 (Rust backend + React/TypeScript + WebGL2/Canvas 80-Thumbnail Wall).

## Cấu trúc Workspace

```text
ClassGrid/
├── crates/
│   ├── classgrid-proto/       # Binary wire protocol, framing + CRC32
│   ├── classgrid-license/     # Ed25519 offline keys, Fuzzy 2-of-3 HWID, Dual-Side SeatManager
│   ├── classgrid-net/         # Discovery, TCP Control, Reed-Solomon FEC, Pacer, Relay Tree, File Engine
│   ├── classgrid-sys/         # Session 0 launcher, IPC, WFP, ETW, LockDesktop, WoL, Argon2id
│   └── classgrid-media/       # DXGI capture, VFR + Dirty-Rect XXHash64, Sharp-Text trigger
├── apps/
│   ├── student-service/       # ClassGrid.Service.exe
│   ├── student-session/       # ClassGrid.SessionHost.exe
│   ├── teacher-console/       # Rust Teacher Core + UI scaffold (WebGL2 Thumbnail Wall)
│   └── load-simulator/        # Giả lập 80-200 Student Clients & đo tải FEC/Relay/RAM
├── tools/
│   └── license-generator/     # CLI nội bộ tạo cặp khóa Ed25519 & ký file .cglic
├── installer/
│   └── wix/                   # Mẫu WiX v4 MSI + Uninstall Password Custom Action
└── docs/
    └── TECHNICAL_DESIGN.md    # Bản Thiết Kế Kỹ Thuật chi tiết 7 phần
```

## Chạy Kiểm thử & Giả lập tải 80 máy ngay lập tức

```bash
# 1. Chạy toàn bộ unit & integration tests
cargo test --workspace

# 2. Kiểm tra biên dịch Windows API (từ Linux/macOS hoặc Windows)
cargo check --workspace --target x86_64-pc-windows-gnu

# 3. Tạo cặp khóa Ed25519 và ký file bản quyền 80 máy (Offline)
cargo run --bin license-generator -- keygen --out-dir ./tmp-keys
cargo run --bin license-generator -- issue \
  --private-key ./tmp-keys/vendor_ed25519.key \
  --org "THPT Lab 01" \
  --seats 80 \
  --out ./tmp-keys/lab01_80.cglic

# 4. Chạy Teacher Core (Terminal 1) và giả lập 80 Student Clients kèm 5% packet loss (Terminal 2)
cargo run --release --bin classgrid-teacher -- --bind 127.0.0.1:49200 --license ./tmp-keys/lab01_80.cglic --pubkey ./tmp-keys/vendor_ed25519.pub --auto-broadcast
cargo run --release --bin load-simulator -- --teacher 127.0.0.1:49200 --count 80 --drop-rate 0.05 --duration-secs 10 --pubkey ./tmp-keys/vendor_ed25519.pub
```
