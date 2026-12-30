# BẢN THIẾT KẾ KỸ THUẬT (TECHNICAL DESIGN DOCUMENT)
## Hệ Thống Quản Lý Phòng Máy Mạng LAN Thương Mại — **ClassGrid**

> [!NOTE]
> **Phạm vi thiết kế:** Hệ thống quản lý phòng máy mạng LAN thương mại (mô hình 1 Teacher Console — N Student Agents) trên Windows 10/11, mục tiêu vận hành ổn định **>= 80 máy con đồng thời** trên hạ tầng mạng LAN phổ thông (kể cả Switch 100Mbps không quản lý), Student Agent siêu nhẹ (**< 20–30 MB RAM**, **< 1–2% CPU ở trạng thái nghỉ**), và giải quyết triệt để nút thắt cổ chai khi trình chiếu màn hình 1-to-80.

---

## Phần 1: Tech Stack "Siêu nhẹ" & Kiến trúc tổng thể

### 1.1. So sánh & Lựa chọn Tech Stack cho Core & Student Agent

Để đáp ứng đồng thời 4 tiêu chí khắc nghiệt: **(1) Siêu nhẹ trên máy yếu**, **(2) Không phụ thuộc runtime nặng**, **(3) Can thiệp sâu Windows Internals (DXGI, WFP, ETW, Session 0, DACL)**, và **(4) Khó reverse-engineer hơn code thông dịch/bytecode**, bảng dưới đây đánh giá các lựa chọn thực chiến nhất:

| Tiêu chí đánh giá | **Rust** (`tokio` + `windows-rs`) | **C++20** (Win32 / Asio / COM) | **C# .NET 8/9 Native AOT** | **Go** (`golang.org/x/sys`) | **Electron / Python** |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **RAM Idle (Student Agent)** | **6 – 14 MB** | **5 – 12 MB** | 18 – 35 MB (vẫn có GC heap) | 15 – 28 MB (GC) | 120 – 250 MB *(Loại)* |
| **CPU Idle** | **< 0.3%** | **< 0.3%** | 0.5 – 1.0% | 0.5 – 1.0% | 2 – 5% *(Loại)* |
| **Kích thước Binary (Static)** | **3 – 6 MB** (1 file duy nhất) | **2 – 5 MB** (thường cần VC++ Redist) | 8 – 18 MB (sau trim) | 7 – 12 MB | > 100 MB *(Loại)* |
| **Win32 / COM / DXGI Interop** | **Xuất sắc** (`windows` crate chính chủ Microsoft) | **Tuyệt đối** (Native SDK) | Tốt (nhưng COM/DXGI AOT dễ lỗi trimming) | Trung bình (CGO chậm, COM cực khổ) | Rất kém |
| **An toàn bộ nhớ (Stability)** | **Rất cao** (tránh crash hàng loạt 80 máy do buffer overflow/UAF) | Rủi ro cao (pointer/COM leak, crash dịch vụ SYSTEM) | Cao | Cao | Cao |
| **Chống Reverse Engineering** | **Tốt** (Native machine code) | **Tốt** (Native machine code) | Trung bình – Tốt | Trung bình | Rất kém |
| **Tốc độ phát triển & Maintain** | Cao (Cargo ecosystem mạnh: FEC, Ed25519, Zstd, Tokio) | Trung bình – Thấp (CMake/vcpkg phức tạp) | Rất cao | Cao | Cao |

> [!TIP]
> **Kiến trúc Tech Stack khuyến nghị (Hybrid Pragmatic Stack):**
> - **Shared Core Engine (`classgrid-proto`, `classgrid-net`, `classgrid-media`, `classgrid-sys`, `classgrid-license`):** **100% Rust**. Dùng chung cho cả Teacher và Student để đồng bộ tuyệt đối giao thức mạng, thuật toán FEC, mã hóa và codec, triệt tiêu lỗi lệch phiên bản giữa Client/Server.
> - **Student Agent (`ClassGrid.Service.exe` + `ClassGrid.SessionHost.exe`):** **100% Pure Rust + Win32/Direct3D 11/Direct2D thuần**. **Tuyệt đối KHÔNG dùng WebView2 hay .NET trên máy học sinh.** Kết quả: gói cài đặt Student chỉ ~5–7 MB, không đòi hỏi cài thêm bất kỳ runtime nào, RAM nghỉ thực tế ~12–18 MB cho cả 2 tiến trình cộng lại.
> - **Teacher Console UI (`ClassGrid.Teacher.exe`):** Tách biệt hoàn toàn khỏi Core Engine. Có 2 lựa chọn tối ưu:
>   1. **Lựa chọn 1 (Khuyến nghị ưu tiên): Tauri v2 (Rust backend + React/TypeScript + WebGL2/Canvas Texture Atlas)** — Tận dụng Edge WebView2 đã có sẵn trên Windows 10/11 (installer chỉ ~10 MB), gọi trực tiếp Rust Core không cần tầng FFI C-ABI phức tạp. Riêng lưới **80 Thumbnail Wall** render trên **1 thẻ `<canvas>` WebGL2 (hoặc `OffscreenCanvas` + `ImageBitmap`)** thay vì 80 thẻ `<img>` Base64 để tránh DOM reflow, giữ RAM Teacher ở ~100–150 MB.
>   2. **Lựa chọn 2 (Nếu muốn Native 100% & nhúng DirectX SwapChain trực tiếp):** **C# WPF / WinUI 3** gọi Rust Core qua FFI (`cbindgen` / `csbindgen`) và nhúng `D3DImage` / `SwapChainPanel` cho Remote Control 60fps không qua copy bộ nhớ.

---

### 1.2. Kiến trúc Tổng thể & Giải quyết bài toán Windows Session 0 Isolation

Từ Windows Vista trở đi, Windows cô lập toàn bộ **Windows Services** vào **Session 0** (một phiên không tương tác — non-interactive). Nếu chỉ viết 1 tiến trình duy nhất:
- Chạy như App thường (User Session): Học sinh mở Task Manager là End Task được ngay, không có quyền cấu hình WFP hay dừng tiến trình khác.
- Chạy như Windows Service (Session 0): Học sinh không tắt được, nhưng Service **không thể gọi DXGI Desktop Duplication để chụp màn hình User**, **không thể hiển thị cửa sổ Broadcast/Lock Screen**, và **không thể dùng `SendInput` hay Hook chuột/phím ở User Session**.

**Giải pháp chuẩn Production: Kiến trúc 2 Tiến trình Tách biệt (Split-Process Architecture) trên máy Học sinh:**

```mermaid
flowchart LR
    subgraph TeacherPC["May Giao Vien (Teacher Console)"]
        TUI["UI Layer (Thumbnail Wall 80 / Controls)"]
        TCore["Rust Core Engine (Control / Broadcast / File / License)"]
        TUI <--> TCore
    end

    subgraph LAN["Mang LAN 100Mbps / 1Gbps"]
        CtrlCh["Control & File (TCP/TLS + QUIC)"]
        MediaCh["Broadcast Stream (UDP Multicast + FEC / Relay Tree)"]
    end

    subgraph StudentPC["May Hoc Sinh (Student Agent)"]
        subgraph Session0["Windows Session 0 (NT AUTHORITY SYSTEM)"]
            Svc["ClassGrid.Service.exe\n- Network & Auth Core\n- WFP Net Blocker & Local DNS\n- ETW App Blocker\n- Power / WoL / File I/O\n- Session Monitor & Watchdog"]
        end

        subgraph IPC["Secured Local IPC (SYSTEM-only ACL)"]
            Pipe["Named Pipe (Control Commands)"]
            ShMem["Shared Memory RingBuffer (Zero-Copy Frames)"]
        end

        subgraph SessionUser["Interactive User Session 1/2 (SYSTEM Token + User SessionId)"]
            Host["ClassGrid.SessionHost.exe\n- DXGI Desktop Duplication\n- Hardware H.264 Decoder & D3D11 Viewer\n- SendInput & Remote Control\n- LockDesktop (CreateDesktopW)"]
        end

        Svc <--> Pipe
        Pipe <--> Host
        Svc <--> ShMem
        ShMem <--> Host
        Svc -. "Watchdog: Respawn < 200ms" .-> Host
    end

    TCore <--> CtrlCh
    TCore --> MediaCh
    CtrlCh <--> Svc
    MediaCh --> Svc
```

#### Cơ chế vận hành Session 0 -> User Session an toàn:
1. **Khởi chạy `ClassGrid.Service.exe` (Session 0, quyền `SYSTEM`):**
   - Đăng ký nhận sự kiện phiên đăng nhập qua `SERVICE_ACCEPT_SESSIONCHANGE` (`WTS_SESSION_LOGON`, `WTS_SESSION_LOGOFF`, `WTS_CONSOLE_CONNECT`).
2. **Spawn `ClassGrid.SessionHost.exe` vào đúng phiên đang hoạt động:**
   - Service lấy Active Console Session ID bằng `WTSGetActiveConsoleSessionId()`.
   - Thay vì dùng token của user thường (học sinh có thể kill tiến trình chạy bằng token của chính mình!), Service **nhân bản Token của chính `SYSTEM`** (hoặc tìm `winlogon.exe` trong session đó), sau đó gọi `SetTokenInformation(hDupToken, TokenSessionId, &sessionId, ...)` rồi gọi `CreateProcessAsUserW` với `lpDesktop = "winsta0\\default"`.
   - **Kết quả:** `ClassGrid.SessionHost.exe` vừa nằm trong màn hình tương tác của học sinh (chụp được DXGI, vẽ được cửa sổ trình chiếu/khóa màn hình, thấy được cả UAC Secure Desktop), vừa mang quyền `SYSTEM` và DACL khóa quyền `PROCESS_TERMINATE` -> **học sinh không thể End Task qua Task Manager hay `taskkill`**.
3. **Giao tiếp IPC hiệu năng cao & bảo mật:**
   - **Control IPC:** Named Pipe `\\.\pipe\ClassGrid_IPC_<SessionId>` gắn **SDDL Security Descriptor** (`D:(A;;GA;;;SY)`) chỉ cho phép `SYSTEM` mở kết nối; phía Service xác thực thêm PID client qua `GetNamedPipeClientProcessId`.
   - **Data IPC (Zero-Copy Video/Thumbnail):** Tạo vùng nhớ chia sẻ (`CreateFileMappingW` + `MapViewOfFile`) kiểu **Lock-free Ring Buffer** (2–4 MB) kết hợp Windows Named Event (`CreateEventW`) để đẩy gói video H.264/FEC từ Service sang SessionHost và đẩy Thumbnail WebP từ SessionHost về Service mà không phải copy lặp lại qua kernel pipe buffer.

---

## Phần 2: Mổ xẻ & Giải quyết triệt để lỗi Lag / Đen màn hình khi trình chiếu 80 máy

### 2.1. Phân tích nguyên nhân gốc rễ (Root Cause Analysis)

Tại sao NetSupport School và các giải pháp truyền thống thường bị **giật lag cực nặng, trễ 10–30 giây, đứng hình hoặc đen màn hình** khi trình chiếu đồng thời ~80 máy? Có **6 nút thắt kỹ thuật cộng hưởng**:

1. **Bùng nổ băng thông 80x do TCP Unicast (`1 -> 80`):**
   - Để đọc rõ chữ/code ở 1080p, 1 luồng hình ảnh cần trung bình `3–5 Mbps` (và burst lên `12–20 Mbps` khi xuất Keyframe hoặc cuộn màn hình toàn trang).
   - Nếu đẩy Unicast tới 80 máy: NIC máy giáo viên phải phát `4 Mbps × 80 = 320 Mbps` trung bình, và **burst chạm mức `1.0 – 1.6 Gbps`** -> **bão hòa hoàn toàn Switch 100Mbps** và làm tràn bộ đệm (TX Ring Buffer) ngay cả trên card mạng Gigabit phổ thông (Realtek/Intel tích hợp mainboard).
2. **Hiệu ứng TCP Head-of-Line (HoL) Blocking & "Máy yếu kéo chết cả lớp":**
   - Khi dùng TCP, chỉ cần 3–5 máy học sinh đời cũ bị CPU 100% hoặc dây mạng bấm lỗi (rớt gói 2%), cơ chế TCP Retransmission và Congestion Control khiến send queue phía máy giáo viên phình to. Nhiều phần mềm cũ giữ buffer chung hoặc gửi tuần tự theo vòng lặp socket, khiến 5 máy chậm kéo độ trễ toàn bộ 75 máy khỏe lên hàng chục giây.
3. **Bẫy UDP Multicast trên Switch phổ thông:**
   - **Trường hợp A (Switch không quản lý - Unmanaged Switch):** Không có **IGMP Snooping**. Khi máy giáo viên gửi UDP Multicast, Switch xử lý như **Broadcast L2 (flood ra mọi cổng)** -> gây bão mạng, đơ các Access Point Wi-Fi cùng nhánh và nghẽn port uplink.
   - **Trường hợp B (Switch có quản lý nhưng cấu hình sai / Storm Control):** Thiếu **IGMP Querier**, hoặc bật **Multicast Storm Control** ngưỡng thấp (5–10%), hoặc bật **Port Isolation / Client Isolation** -> Switch âm thầm **drop toàn bộ gói Multicast** -> máy học sinh vẫn hiện trạng thái Online (vì TCP control còn sống) nhưng màn hình chiếu **đen thui hoàn toàn**.
4. **Mất 1 gói UDP trong Keyframe (IDR) -> Đen màn hình vĩnh viễn:**
   - Một Keyframe (IDR) H.264 nặng ~150 KB bị cắt thành ~110 gói UDP (MTU 1400 bytes). Nếu không có Packet Pacing, máy giáo viên xả 110 gói này trong < 0.2ms làm tràn micro-buffer (thường chỉ 64–128 KB) trên Switch giá rẻ.
   - Chỉ cần rớt **1/110 gói** của IDR frame -> Decoder H.264 ở máy học sinh hủy toàn bộ IDR -> mọi P-frame theo sau (GOP kéo dài 5–10 giây hoặc vô hạn) không có khung tham chiếu để giải mã -> **đứng hình hoặc đen màn hình kéo dài**.
5. **CPU máy Giáo viên quá tải khi Capture & Encode phần mềm:**
   - Dùng GDI `BitBlt` cũ kéo ảnh từ GPU về RAM + nén phần mềm trên CPU ngốn 50–80% CPU máy giáo viên. Khi giáo viên vừa trình chiếu vừa mở IDE (Visual Studio, Android Studio, Chrome), luồng encode bị đói CPU, FPS tụt xuống 1–2 fps.
6. **Không bắt lỗi DXGI `ACCESS_LOST` khi UAC / Lock / Fullscreen App bật lên:**
   - Khi máy giáo viên hiện hộp thoại UAC hoặc đổi độ phân giải, `IDXGIOutputDuplication` mất hiệu lực. Nếu không tái khởi tạo đúng cách, pipeline capture bị chết ngầm -> client nhận khung hình đen.

---

### 2.2. Tính toán Băng thông (Bandwidth Budget) cho 80 máy

Mục tiêu chất lượng: `1920×1080`, **Variable Frame Rate (VFR)** từ `0 fps` (màn hình đứng yên) đến `30 fps` (video/cuộn mượt), chữ/code sắc nét tuyệt đối.

- **Bitrate luồng chuẩn (Single Stream):**
  - Màn hình tĩnh (Slide, IDE không gõ): `0.0 – 0.3 Mbps` (nhờ DXGI Dirty-Rect bỏ qua frame trùng).
  - Thao tác giảng dạy chuẩn (gõ code, di chuột, cuộn tài liệu): `1.5 – 3.0 Mbps`.
  - Video / Animation toàn màn hình (Cap cứng MaxBitrate): `5.0 Mbps`.
  - **Cộng thêm FEC Overhead (~15–20%):** Trung bình luồng hoàn chỉnh ~**`2.5 – 4.0 Mbps`**, Peak tối đa **`6.0 Mbps`**.

| Mô hình truyền tải (Stream 4.0 Mbps + 15% FEC = **4.6 Mbps/luồng**) | Băng thông đẩy tại NIC Máy Giáo Viên | Tải trên Switch 100Mbps | Tải trên Switch 1Gbps | Độ trễ mạng LAN (Network Latency) |
| :--- | :--- | :--- | :--- | :--- |
| **Naive Unicast (1 -> 80)** *(Kiểu cũ)* | **368 Mbps** (Burst > 1.2 Gbps) | **368% (SẬP MẠNG)** | 37% (Nghẽn khi burst) | 500ms – 15,000ms (HoL blocking) |
| **Mode A: UDP Multicast + FEC (1 -> 80)** | **4.6 Mbps** (Giảm 80x!) | **4.6%** (Cực nhàn) | **0.46%** | **1 – 3 ms** |
| **Mode B: Hierarchical Relay Tree (Fan-out K=5)** | **23.0 Mbps** (5 luồng ra) | **23%** (Chạy cực ổn!) | **2.3%** | **2 – 5 ms** (3 tầng hop) |

> [!IMPORTANT]
> Với **Mode B (Cây phân cấp K=5)**, kể cả trong tình huống tệ nhất là **Switch 100Mbps không quản lý và chặn Multicast hoàn toàn**, tổng băng thông tại máy giáo viên cũng chỉ là **23 Mbps (23% dung lượng cổng 100Mbps)**! Mỗi máy trung gian (Relay Node) chỉ nhận 4.6 Mbps và chuyển tiếp thô 5 gói UDP (~23 Mbps) ở tầng transport **không giải mã lại (zero transcoding)**, tốn **< 0.5% CPU**.

---

### 2.3. Kiến trúc Truyền tải Thông minh: Adaptive Dual-Mode (Multicast + FEC + Auto-Fallback Relay Tree)

```mermaid
flowchart TD
    Start["Giao vien bat dau Broadcast"] --> Probe["Active LAN Probe (500ms)\nGui 20 goi UDP Multicast 239.255.42.10 TTL=1"]
    Probe --> Eval{"Ty le nhan Multicast\n>= 95% va khong Storm?"}

    Eval -- "Co (Switch ho tro tot)" --> ModeA["Mode A: UDP Multicast + Reed-Solomon FEC"]
    ModeA --> PartialFallback{"Co < 5% may khong nhan?\n(Vi du: Wi-Fi / khac VLAN)"}
    PartialFallback -- "Co" --> LocalBridge["Chi dinh 1 may gan nhat\nUnicast Relay cho nhom nho nay"]
    PartialFallback -- "Khong" --> StableA["Phat on dinh 1 luong 4.6 Mbps"]

    Eval -- "Khong (Switch chan / Unmanaged flood)" --> ModeB["Mode B: Hierarchical UDP Relay Tree\n(Tu dong chon Fan-out K=4..6)"]
    ModeB --> TreeBuild["Chon 5 Relay Nodes tang 1\n(Score: NIC 1Gbps + CPU ranh + Latency thap)"]
    TreeBuild --> LeafDist["Tang 1 -> 25 Nodes tang 2 -> 50 Leaf Nodes\n(Tong 80 may trong 3 tang)"]
    LeafDist --> Health{"Relay Node mat ket noi?\n(Heartbeat timeout 1.5s)"}
    Health -- "Co" --> Rebalance["Tu dong noi nhanh con sang\nParent du phong trong < 300ms"]
```

#### 4 Cơ chế Cốt lõi Diệt tận gốc Lag & Đen màn hình:

1. **Packet Pacing (Token Bucket / Leaky Bucket):**
   - Không bao giờ xả đồng loạt 100+ gói UDP của một Keyframe trong 1 lần gọi `sendto()`.
   - Bộ điều phối (Pacer) rải đều các gói UDP trong cửa sổ `8–12 ms` với giới hạn burst tối đa 4–6 KB/ms -> triệt tiêu hoàn toàn hiện tượng tràn buffer Switch giá rẻ.
2. **Reed-Solomon FEC (Forward Error Correction) ở tầng Ứng dụng:**
   - Dữ liệu mỗi frame (hoặc nhóm frame) được chia thành `k` gói dữ liệu (mỗi gói `<= 1350 bytes` để tránh IP fragmentation trên MTU 1500) và sinh thêm `m` gói dư thừa (`reed-solomon-simd` trong Rust chạy bằng AVX2/SSE ở tốc độ > 5 GB/s):
     - **P-Frame:** `RS(k=10, m=2)` -> chịu được mất **20% gói tin** không cần gửi lại.
     - **IDR Keyframe (quan trọng nhất):** `RS(k=10, m=4)` -> chịu được mất **28% gói tin** vẫn khôi phục nguyên vẹn 100%!
   - **Ưu điểm sống còn:** Không cần máy con gửi NACK đòi phát lại khi mất 1–2 gói -> triệt tiêu hoàn toàn bão **NACK Implosion** từ 80 máy về máy giáo viên.
3. **Chống đen màn hình tuyệt đối (Fast IDR Recovery + NACK Coalescing):**
   - **Periodic IDR ngắn (1.5 – 2.0 giây):** Encoder tự động chèn IDR Keyframe mỗi 1.5–2 giây (hoặc bật **Periodic Intra-Refresh**). Bất kỳ máy nào mới bật lên hoặc vừa bị đứt cáp cắm lại đều **lên hình ngay trong <= 1.5 giây**.
   - **NACK/PLI Coalescing:** Nếu máy con mất quá nhiều gói vượt ngưỡng FEC không khôi phục được, nó gửi 1 bản tin `PLI` (Picture Loss Indication) nhỏ về Teacher. Teacher **gom (debounce)** toàn bộ yêu cầu PLI trong cửa sổ `300 ms` và chỉ phát **1 Keyframe duy nhất** cho cả lớp.
4. **Pipeline Video: Hardware Encoding + Hybrid Sharp-Text Mode:**
   - **Zero-Copy Capture:** Dùng `IDXGIOutputDuplication` lấy `ID3D11Texture2D` trực tiếp trên VRAM. Kiểm tra `AccumulatedFrames` và `GetFrameDirtyRects` — nếu màn hình đứng yên -> **0 frame encode, 0% GPU, 0 bps mạng**.
   - **Chuỗi ưu tiên Encoder:**
     1. **Hardware H.264 Low-Latency** qua Windows Media Foundation (`MFTEnumEx` chọn `MFT_CATEGORY_VIDEO_ENCODER` với `MFT_ENUM_FLAG_HARDWARE` -> tự động tận dụng **NVIDIA NVENC / Intel QuickSync / AMD AMF** thông qua `IMFDXGIDeviceManager` mà không phải tích hợp 3 SDK riêng lẻ). Cấu hình: `CODECAPI_AVLowLatencyMode = TRUE`, `B-Frames = 0`, `RateControl = CBR/VBR-PeakConstrained`. Tốn **< 2% CPU** máy giáo viên!
     2. **Fallback Software:** `OpenH264` (bản quyền BSD an toàn thương mại, không dính GPL như `x264`!) khi máy giáo viên dùng GPU đời quá cổ không có HW Encoder.
   - **Hybrid Sharp-Text Overlay (Đọc rõ chữ/code 100%):**
     - Video H.264 mặc định dùng chroma `YUV 4:2:0` có thể làm chữ màu (syntax highlighting trong VS Code/IDE) hơi nhoè nhẹ khi chuyển động.
     - **Kỹ thuật nâng cao:** Khi màn hình dừng chuyển động `> 400 ms`, Teacher tự động gửi **1 gói Sharp-Text Refine Frame** (nén vùng Dirty-Rect vừa thay đổi bằng **Lossless Zstd-delta hoặc WebP Lossless**, hoặc ép H.264 gửi 1 frame chất lượng cao `QP=16` ở chế độ tĩnh) -> chữ/code hiển thị sắc nét 1:1 như màn hình gốc!
   - **Giải mã siêu nhẹ trên máy Học sinh:** Dùng **Media Foundation D3D11VA Hardware Decoder** (hầu như mọi máy Windows 10/11 từ Intel HD 4000 năm 2012 trở đi đều giải mã H.264 1080p bằng phần cứng, tốn **< 3% CPU** và **~15 MB RAM**), render thẳng texture VRAM lên `IDXGISwapChain1` ở cửa sổ toàn màn hình/cửa sổ thu nhỏ.

---

## Phần 3: Giải pháp kỹ thuật sâu cho từng tính năng (OS-Level)

### 3.1. Khám phá LAN & Lưới 80 Thumbnail (Thumbnail Wall)

- **Discovery (Tự động dò máy):**
  - Hybrid **Multicast Beacon (`239.255.42.9:49150`) + Subnet Broadcast** định kỳ 3 giây/lần khi chưa kết nối.
  - **Hỗ trợ phòng máy nhiều VLAN (không truyền được Broadcast):** Cho phép cấu hình sẵn `TeacherStaticIP` hoặc `DNS SRV record` trong lúc cài đặt MSI để Student chủ động kết nối thẳng TCP tới Teacher.
- **Tối ưu 80 Thumbnail không làm nghẽn mạng hay CPU:**
  - **Downscale trên GPU:** `SessionHost` dùng D3D11 Video Processor (hoặc một pixel shader 10 dòng) thu nhỏ texture DXGI từ 1080p xuống **`320×180`** (hoặc `400×225`) ngay trên VRAM trước khi đọc về RAM -> giảm 36 lần dung lượng bộ nhớ copy!
  - **Dirty-Check & Delta Skip:** Tính nhanh XXHash64 trên buffer thumbnail; nếu màn hình học sinh không thay đổi -> bỏ qua không gửi.
  - **Nén WebP (Lossy Q=55–65) hoặc `libjpeg-turbo`:** Mỗi ảnh chỉ **4 – 8 KB**.
  - **Staggered Jitter Scheduling:** Gửi ở `0.5 – 1.0 FPS`, mỗi máy tự cộng độ trễ lệch pha `offset = hash(machine_id) % 1000ms` để 80 máy không bao giờ bắn ảnh về cùng một mili-giây.
  - **Viewport Virtualization:** Teacher Console chỉ gửi tín hiệu `SUBSCRIBE_THUMB` cho các máy đang thực sự hiển thị trên màn hình (ví dụ trang 1 có 40 máy, hoặc zoom lớn chỉ thấy 12 máy). Các máy khuất tầm nhìn tự động dừng chụp thumbnail (`0% CPU`).
  - **Tổng băng thông 80 Thumbnail về Teacher:** `80 × 6 KB × 8 bit × 0.5 fps ≈ 1.9 Mbps` (cực nhẹ!).

---

### 3.2. Điều khiển từ xa & Khóa Màn hình / Input an toàn

| Tính năng | Windows API / Cơ chế cốt lõi | Ghi chú triển khai thực chiến |
| :--- | :--- | :--- |
| **Chụp màn hình 1-to-1** | `IDXGIOutputDuplication` (DXGI 1.2+) | Chuyển sang chế độ High-FPS (30–60fps) riêng cho 1 máy đang được điều khiển. |
| **Giả lập Chuột & Phím** | `SendInput` (`INPUT_MOUSE`, `INPUT_KEYBOARD`) | Chuột: dùng `MOUSEEVENTF_ABSOLUTE \| MOUSEEVENTF_VIRTUALDESK` với tọa độ chuẩn hóa `[0..65535]` để hỗ trợ đa màn hình. Phím: dùng **`KEYEVENTF_SCANCODE`** để hoạt động chuẩn xác với bộ gõ tiếng Việt (UniKey/EVKey) và game/IDE. |
| **Gửi tổ hợp `Ctrl+Alt+Del`** | `SendSAS(FALSE)` từ `sas.dll` | Gọi từ `ClassGrid.Service.exe` (SYSTEM), bật trước registry `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System\SoftwareSASGeneration = 1`. |
| **Khóa màn hình & Input** | **`CreateDesktopW` + `SwitchDesktop`** (tuyến chính) + `WH_KEYBOARD_LL`/`WH_MOUSE_LL` (phụ) | Tạo một Desktop cô lập (`ClassGrid_LockDesktop`) và chuyển màn hình sang đó -> **chặn triệt để `Alt+Tab`, `Win+D`, `Win+Tab`, `Alt+F4`, Taskbar** mà không cần hack kernel! Kết hợp tạm chặn `taskmgr.exe` qua ETW Blocker trong lúc khóa để học sinh không bấm `Ctrl+Alt+Del -> Task Manager`. |
| **Fail-Safe (Chống treo khóa)** | **Dead-man's Switch Timer** | Nếu mất kết nối Teacher quá `T` giây (cấu hình mặc định 45–60s), `SessionHost` tự động `SwitchDesktop` về `Default` -> phòng tránh sự cố sập điện/rút dây mạng khóa chết cả 80 máy. |

---

### 3.3. Chặn Ứng dụng (App Blocking — Chống đổi tên `.exe`)

Học sinh phòng máy rất hay copy `chrome.exe`, `cs16.exe` hoặc trình duyệt portable rồi đổi tên thành `notepad.exe` hay `calc.exe` để lách luật.

- **Cơ chế bắt tiến trình (0% Polling CPU):**
  - **Không dùng vòng lặp `EnumProcesses` (tốn CPU, dễ lọt tiến trình ngắn) và không dùng WMI (chậm, tốn ~30MB RAM cho WMI provider).**
  - Sử dụng **ETW (Event Tracing for Windows) Real-time Session** lắng nghe kernel provider **`Microsoft-Windows-Kernel-Process`** (`{22FB2CD6-0E7B-422B-A0C7-2FAD1FD0E716}`, keyword `WINEVENT_KEYWORD_PROCESS`).
  - Ngay khi có `ProcessStart` event (độ trễ < 2–5 ms): `ClassGrid.Service.exe` mở handle tiến trình (`OpenProcess`), gọi `NtSuspendProcess` (tạm đóng băng tiến trình ngay lập tức để nó chưa kịp vẽ cửa sổ hay kết nối mạng), tiến hành kiểm tra đa tầng; nếu vi phạm -> `TerminateProcess` + gửi thông báo popup sang `SessionHost`; nếu hợp lệ -> `NtResumeProcess`.
- **Nhận diện Đa tầng (Multi-Factor Fingerprinting) chống lách luật:**
  1. **PE Version Resource (`GetFileVersionInfoW`):** Đọc các trường nhúng bên trong binary: `OriginalFilename`, `InternalName`, `ProductName`, `CompanyName`. Đổi tên file ngoài Windows Explorer **không thể thay đổi `OriginalFilename`**.
  2. **Authenticode Digital Signature (`WinVerifyTrust` / `CryptQueryObject`):** So khớp tên nhà phát hành (Signer Organization, ví dụ: chặn theo chữ ký `"Riot Games, Inc."`, `"Valve"`, `"Garena"`).
  3. **SHA-256 File Hash (có LRU Cache theo `(Path, FileSize, LastWriteTime)`):** Nhận diện tuyệt đối ngay cả khi file bị xóa metadata hoặc ứng dụng portable không ký số.
  4. **Path / Zone Policy (Chế độ Thi cử - Strict Whitelist):** Chỉ cho phép chạy binary nằm trong `C:\Windows`, `C:\Program Files`, và danh sách phần mềm thi được ký/hash trước; chặn toàn bộ file chạy từ `USB (DRIVE_REMOVABLE)`, `%TEMP%`, `%USERPROFILE%\Downloads`.

---

### 3.4. Chặn Mạng / Web (Giữ nguyên kết nối LAN)

#### Bảng so sánh 4 cơ chế chặn mạng trên Windows:

| Cơ chế | Tác động RAM/CPU | Độ triệt để (Chặn DoH/VPN/App?) | Giữ LAN sạch sẽ? | Rủi ro lỗi mạng / Độ phức tạp |
| :--- | :--- | :--- | :--- | :--- |
| **File `hosts`** | 0 MB | **Rất yếu** (Chrome/Edge dùng DNS-over-HTTPS sẽ bỏ qua `hosts`, không chặn được IP trực tiếp hay app) | Có | Dễ bị AV cảnh báo khi sửa `hosts` liên tục |
| **Windows Firewall API (`INetFwPolicy2`)** | < 1 MB | Khá tốt cho IP/Port, **không chặn được theo Domain/URL** | Khá (nhưng dễ xung đột nếu user/GPO tắt Windows Firewall!) | Xung đột luật Firewall có sẵn của trường học |
| **Local HTTP/HTTPS Proxy (WinINET/PAC)** | 10 – 25 MB | **Yếu** (App ngoài/game/Firefox bỏ qua System Proxy; muốn lọc HTTPS path phải cài Root CA MITM dễ lỗi HSTS/ngân hàng) | Có | Phức tạp quản lý chứng chỉ, giảm tốc độ duyệt web |
| **WFP User-mode API + Local DNS Filter** *(Khuyến nghị)* | **< 2 MB RAM, < 0.2% CPU** | **Rất cao** (Hoạt động ở tầng Kernel BFE không cần viết Driver; chặn mọi app/IP/DoH; lọc Domain chính xác) | **Tuyệt đối** | **Cực an toàn** nhờ cờ `FWPM_SESSION_FLAG_DYNAMIC` |

#### Kiến trúc Chặn Mạng Hybrid 2 Lớp (Không cần Kernel Driver, Không cần Root CA MITM):

1. **Lớp 1 — Chặn toàn bộ Internet (giữ LAN) bằng Windows Filtering Platform (WFP User-mode API):**
   - Dùng `FwpmEngineOpen0` với cờ **`FWPM_SESSION_FLAG_DYNAMIC`** (điểm cực kỳ quan trọng: nếu Service bị crash hoặc bị gỡ, Windows tự động xóa sạch toàn bộ filter, **không bao giờ làm chết mạng vĩnh viễn**).
   - Tạo một Sublayer riêng có trọng số cao tại tầng `FWPM_LAYER_ALE_AUTH_CONNECT_V4` và `V6`:
     - **Weight 100 (PERMIT):** Loopback (`127.0.0.0/8`, `::1`), dải Subnet LAN hiện tại & RFC1918 (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fe80::/10`), cổng DHCP (`UDP 67-68`).
     - **Weight 50 (BLOCK):** Toàn bộ kết nối ra ngoài (`0.0.0.0/0`, `::/0`) khi giáo viên bật **"Chặn Internet"**.
2. **Lớp 2 — Chặn theo Tên miền / URL (Web Whitelist / Blacklist):**
   - **Kiểm soát Domain (Tầng hệ thống cho mọi trình duyệt & App):**
     - Khi bật Web Filter, `ClassGrid.Service.exe` kích hoạt **Local DNS Filter Proxy** lắng nghe tại `127.0.0.1:53` (chỉ ~1 MB RAM trong Rust), tạm trỏ DNS của Network Adapter về `127.0.0.1` và **dùng WFP chặn toàn bộ lưu lượng DNS ra ngoài** (`UDP/TCP 53`, `DoT 853`, và chặn IP các DoH server phổ biến như `1.1.1.1`, `8.8.8.8`, `9.9.9.9` kèm tắt DoH qua Enterprise Policy Registry của Chrome/Edge `DnsOverHttpsMode = "off"`).
     - Mọi truy vấn tên miền đều đi qua Local DNS Filter -> áp dụng luật Whitelist/Blacklist (hỗ trợ wildcard `*.youtube.com`, `*.facebook.com`) -> trả `NXDOMAIN` (hoặc IP trỏ về trang thông báo cục bộ `127.0.0.1:8088` đẹp mắt) nếu bị chặn, hoặc forward tới DNS gốc của LAN nếu hợp lệ.
   - **Kiểm soát URL cụ thể (Path-level, ví dụ cho phép `drive.google.com/file/d/XYZ` nhưng chặn phần còn lại):**
     - Triển khai thêm **Browser Policy Extension** (tự động cài bắt buộc qua Registry `ExtensionInstallForcelist` cho Chrome/Edge) giao tiếp Localhost/Native Messaging với Agent để chặn chính xác theo URL path mà không cần giải mã HTTPS (không phá vỡ SSL Pinning/HSTS).

---

### 3.5. Gửi file & Thu file hàng loạt 80 máy (Không nghẽn ổ cứng / Tràn RAM)

1. **Đẩy file từ Giáo viên xuống 80 máy (Distribute `1 -> 80`):**
   - **Cơ chế Chunking + Sliding Window:** Chia file thành từng chunk `512 KB` (hoặc `1 MB`), kèm mã **SHA-256** cho từng chunk và toàn file. Đọc file trên máy Giáo viên bằng **Memory-Mapped File / Ring Cache cố định 8 MB** -> **dù gửi file 2 GB xuống 80 máy, RAM máy giáo viên chỉ tốn cố định ~10–15 MB**.
   - **Hai chế độ theo dung lượng:**
     - *File nhỏ (< 5 MB):* Đẩy trực tiếp TCP/QUIC song song với **Concurrency Semaphore = 8** (chỉ 8 kết nối truyền đồng thời, xong máy nào mở tiếp máy khác) để không làm quá tải Disk I/O và TCP buffers.
     - *File lớn (>= 5 MB, ví dụ bộ cài phần mềm/video/tài liệu 500 MB):* Tận dụng chính **Hierarchical Relay Tree (K=4)** -> Teacher chỉ phải đọc đĩa và đẩy dữ liệu **4 lần** thay vì 80 lần; các máy Relay nhận chunk nào verify SHA-256 xong là vừa ghi đĩa vừa forward tiếp chunk đó xuống tầng dưới (**Cut-through Pipelining**). Thời gian đẩy file 500 MB cho 80 máy trên Switch 100Mbps giảm từ ~60 phút xuống còn **~2–3 phút**!
2. **Thu bài từ 80 máy về Giáo viên (Collect `80 -> 1`):**
   - **Kiến trúc Pull Queue (Cấp Ticket/Slot):**
     - Teacher gửi lệnh `COLLECT_REQUEST` (kèm đường dẫn thư mục thu bài, filter định dạng `.docx,.cpp,.zip`, giới hạn dung lượng tối đa/máy).
     - 80 Student tự quét file, tính SHA-256 và chỉ gửi **Manifest nhẹ (vài KB)** về Teacher.
     - Teacher đưa 80 máy vào hàng đợi và cấp **Upload Ticket giới hạn tối đa 4 – 6 máy upload đồng thời** (tránh 80 luồng ghi ngẫu nhiên cùng lúc làm ổ cứng HDD/SSD bị 100% Disk Thrashing).
   - **Lưu trữ nguyên tử & tự phân loại:**
     - Ghi vào file tạm `*.cgpart`, hỗ trợ **Resume theo Chunk Index** nếu đứt mạng giữa chừng.
     - Verify SHA-256 khớp 100% mới thực hiện Atomic Rename vào cấu trúc tự động:
       `D:\ClassGrid_Submissions\<YYYY-MM-DD_HHmm_TenBai>\<TenMay>_<TenHocSinh>\<FileGoc>`

---

### 3.6. Tác vụ Hệ thống (System Tasks)

- **Wake-on-LAN (WoL):** Khi máy học sinh kết nối lần đầu, Teacher lưu `(MachineID, MAC Address, SubnetBroadcastIP)` vào SQLite cục bộ. Khi bật máy từ xa, Teacher gửi **Magic Packet** (`6 bytes 0xFF` + `16 lần MAC Address 6 bytes`) qua UDP port 9 (lặp lại 3 lần cách nhau 100ms để chống rớt gói).
- **Tắt máy / Khởi động lại / Đăng xuất:** `ClassGrid.Service.exe` bật privilege `SE_SHUTDOWN_NAME` và gọi `InitiateSystemShutdownExW` (có tùy chọn đếm ngược 15 giây cho học sinh kịp lưu bài hoặc Force Shutdown `bForceAppsClosed = TRUE`).
- **Chạy lệnh / Mở ứng dụng / Mở URL từ xa:**
  - Chế độ **Silent Admin (`SYSTEM`):** Thực thi qua `CreateProcessW` trong Session 0 (dùng để chạy script bảo trì, cài đặt phần mềm im lặng `.msi /qn`), trả `stdout`/`stderr` và `ExitCode` về Teacher Console.
  - Chế độ **Interactive Student (`User Session`):** Đẩy lệnh qua IPC sang `SessionHost` gọi `ShellExecuteExW` / `CreateProcessAsUserW` (dùng để mở nhanh trang web thi, mở đề bài PDF hoặc phần mềm thực hành ngay trước mặt học sinh).

---

## Phần 4: Kiến trúc Bảo mật thương mại (Chống gỡ & Key bản quyền)

### 4.1. Mật khẩu gỡ cài đặt (Uninstall Password) & Tự bảo vệ (Self-Protection)

Mục tiêu: Học sinh (kể cả trên máy phòng lab cấu hình lỏng lẻo hoặc có quyền cục bộ) **không thể Kill tiến trình, Stop Service, Xóa thư mục cài đặt, hay Gỡ ứng dụng** nếu không biết mật khẩu của giáo viên/quản trị viên.

1. **Lưu trữ mật khẩu an toàn:**
   - Tuyệt đối không lưu plaintext hoặc MD5/SHA1 thô.
   - Băm bằng **Argon2id** (kèm Salt ngẫu nhiên 16 bytes) và lưu tại `HKLM\SOFTWARE\ClassGrid\Security\UninstallHash` với Registry ACL khóa chặt (chỉ `SYSTEM` có quyền Write).
2. **Bảo vệ Service, Process & File (Windows DACL Hardening):**
   - **Service DACL (`SetServiceObjectSecurity`):** Thu hồi quyền `SERVICE_STOP`, `SERVICE_PAUSE_CONTINUE`, `SERVICE_CHANGE_CONFIG`, `DELETE`, `WRITE_DAC` của nhóm `Users`, `Authenticated Users` và chặn cả lệnh `sc stop` / `net stop` thông thường từ Local Admin nếu chưa qua xác thực của ClassGrid.
   - **Process DACL (`SetSecurityInfo` với `SE_KERNEL_OBJECT`):** Khi khởi động, cả `ClassGrid.Service.exe` và `ClassGrid.SessionHost.exe` tự áp dụng DACL loại bỏ quyền `PROCESS_TERMINATE`, `PROCESS_SUSPEND_RESUME`, `PROCESS_VM_WRITE` đối với non-SYSTEM accounts -> Task Manager báo **"Access is denied"**.
   - **NTFS File Protection:** Thư mục `C:\Program Files\ClassGrid` thiết lập ACL: `SYSTEM: Full Control`, `Users: Read & Execute Only` (tước quyền `Delete`, `Write`, `Modify`).
   - **Watchdog 2 lớp:** `ClassGrid.Service` giám sát `SessionHost` bằng `WaitForSingleObject` (hồi sinh < 200ms). Một **Windows Scheduled Task** chạy quyền `SYSTEM` định kỳ (hoặc trigger `OnEvent`) kiểm tra trạng thái dịch vụ chính để phòng trường hợp bị vô hiệu hóa trái phép.
3. **Cơ chế Mật khẩu gỡ cài đặt trong MSI Installer (WiX Toolset v4/v5):**
   - Dùng **WiX Toolset (MSI)** (chuẩn vàng cho phần mềm thương mại Windows, hỗ trợ triển khai hàng loạt qua Active Directory GPO).
   - Thiết lập `ARPNOMODIFY=1` và `ARPNOREPAIR=1` để ẩn các nút sửa/phá gói cài đặt trong Control Panel.
   - **Luồng xác thực gỡ cài đặt (Custom Action Native DLL):**
     1. Gắn Custom Action vào cả `InstallUISequence` (gỡ bằng giao diện) và `InstallExecuteSequence` (chống học sinh dùng lệnh `msiexec /x {ProductCode} /qn` để bỏ qua UI!) với điều kiện: `REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE`.
     2. Khi gỡ bằng giao diện: hiện hộp thoại nhập mật khẩu. Khi Admin gỡ hàng loạt qua GPO/CMD: truyền tham số `msiexec /x ClassGridStudent.msi UNINSTALL_PWD="MatKhau" /qn`.
     3. Custom Action gửi mật khẩu qua Named Pipe (hoặc kiểm tra Argon2id hash) tới `ClassGrid.Service.exe`:
        - **Sai mật khẩu:** Trả về `ERROR_INSTALL_USEREXIT` -> Windows Installer hủy bỏ và rollback ngay lập tức.
        - **Đúng mật khẩu:** `ClassGrid.Service.exe` mở khóa tạm thời trong 60 giây (tự khôi phục DACL cho phép `SERVICE_STOP` & `DELETE`, tắt Watchdog, xóa sạch WFP rules) -> MSI dừng Service và gỡ sạch phần mềm không để lại rác!

---

### 4.2. Hệ thống Key Bản quyền Offline/LAN (Ed25519 + HWID + Floating Seats)

Phòng máy trường học thường **ngắt Internet hoàn toàn hoặc chặn tường lửa nghiêm ngặt**. Do đó, kiến trúc bản quyền phải hoạt động **100% Offline**, triển khai đơn giản (chỉ cần nhập Key trên **1 Máy Giáo Viên duy nhất**), nhưng vẫn chống tự tạo Keygen và chống vượt quá số lượng máy con.

```mermaid
sequenceDiagram
    participant Vendor as License Server (Nha SX)<br/>Giu Ed25519 Private Key
    participant Teacher as Teacher Console<br/>Nhung Ed25519 Public Key
    participant Student as Student Agent (x80)<br/>Nhung Ed25519 Public Key

    Note over Teacher: 1. Thu thap Fuzzy HWID (Mainboard + CPU + Disk)<br/>Sinh Request Code (hoac QR Code)
    Teacher->>Vendor: 2. Gui Request Code + Goi mua (vi du: 80 may)<br/>(Offline qua Web/Zalo/Email hoac Online API)
    Note over Vendor: 3. Tao Payload JSON/Binary<br/>Ky so bang Ed25519 Private Key -> File .cglic
    Vendor->>Teacher: 4. Tra ve License Key / File .cglic
    Note over Teacher: 5. Xac thuc chu ky Ed25519 + Kiem tra HWID + Clock Guard

    Student->>Teacher: 6. Ket noi LAN (gui StudentMachineID)
    Note over Teacher: 7. Cap SeatIndex (1..80) trong bang ActiveSeats
    Teacher->>Student: 8. Gui kem: License goc (da ky Ed25519) + SeatLease (SeatIndex=42)
    Note over Student: 9. Student TU XAC THUC chu ky Ed25519 cua License goc<br/>& kiem tra SeatIndex <= max_seats (Chong patch Teacher!)
```

#### Chi tiết kỹ thuật hệ thống bản quyền:

1. **Mật mã khóa công khai Ed25519:**
   - **Private Key (32 bytes):** Chỉ tồn tại trên máy chủ cấp phép của bạn (không bao giờ xuất hiện trong phần mềm).
   - **Public Key (32 bytes):** Nhúng trực tiếp trong cả `ClassGrid.Teacher.exe` và `ClassGrid.Service.exe`.
   - Tại sao chọn **Ed25519** thay vì RSA-2048? Chữ ký Ed25519 chỉ dài **64 bytes** (chuỗi License Key cực gọn), tốc độ verify `< 0.1 ms`, độ bảo mật tương đương RSA-3072, và **bất khả thi về mặt toán học để kẻ xấu viết tool Keygen**.
2. **Cấu trúc Payload bản quyền (Canonical Binary / CBOR / JSON):**
   ```json
   {
     "v": 1,
     "lic_id": "CG-2026-001042",
     "org": "THPT Chuyen Le Hong Phong - Lab 02",
     "edition": "PRO",
     "max_seats": 80,
     "features": ["broadcast", "remote_ctrl", "web_filter", "app_block", "file_sync"],
     "hwid_components": ["sha256(mb_uuid)", "sha256(cpu_id)", "sha256(disk_serial)"],
     "issued_at": 1767052800,
     "expires_at": 0
   }
   ```
   - Định dạng file `.cglic` (hoặc chuỗi copy-paste): `CG1.<Base64Url(PayloadBytes)>.<Base64Url(Ed25519_Sign(PrivateKey, PayloadBytes))>`.
3. **Fuzzy HWID (Chống mất bản quyền oan khi nâng cấp phần cứng nhỏ):**
   - Lấy 3 mã phần cứng bền vững qua Win32/SMBIOS/IOCTL (**không dùng MAC Address** vì dễ giả mạo và hay đổi khi cắm USB mạng): **(1) SMBIOS System/Baseboard UUID**, **(2) CPU Brand + Processor ID**, **(3) System Disk Hardware Serial**.
   - **Quy tắc khớp (2-of-3 Match):** Chỉ cần khớp **ít nhất 2/3 thành phần** là hợp lệ! Nếu nhà trường nâng cấp ổ SSD mới hoặc thay CPU -> bản quyền vẫn chạy bình thường, giảm mạnh tải hỗ trợ kỹ thuật; trong khi copy sang máy tính khác sẽ lệch cả 3/3 thành phần -> bị chặn ngay lập tức.
4. **Cơ chế Floating LAN License & Chống Crack 2 chiều (Dual-Side Enforcement):**
   - **Floating Seats:** Quản trị viên không cần nhập key vào 80 máy học sinh. Teacher quản lý `ActiveSeats` theo `StudentMachineID` (băm ổn định từ SMBIOS máy con). Nếu máy số 12 tắt nguồn hoặc hết hạn lease (60 giây không có heartbeat), slot đó tự động giải phóng cho máy khác kết nối vào.
   - **Chống Patch đơn giản trên máy Giáo viên:** Kẻ crack thường dùng x64dbg patch lệnh nhảy `if (count > max_seats)` trong `ClassGrid.Teacher.exe` để dùng gói 40 máy cho 100 máy. Với thiết kế **Dual-Side Enforcement**:
     - Teacher buộc phải gửi kèm **bản sao License gốc có chữ ký Ed25519 của hãng** + `SeatIndex` đã được ký bằng khóa phiên khi bắt tay với Student.
     - Chính **Student Agent** xác thực lại chữ ký Ed25519 và từ chối hoạt động nếu `License` không hợp lệ hoặc `SeatIndex > max_seats` (kèm phát hiện gian lận trùng lặp `SeatIndex` qua broadcast LAN định kỳ giữa các Student!).
5. **Chống lùi đồng hồ (Clock Rollback Guard cho gói Subscription):**
   - Mỗi khi Teacher khởi chạy, ghi nhận **High-Water Mark Timestamp** (lưu kèm HMAC vào 2 vị trí ẩn trong Registry/AppData). Nếu đồng hồ hệ thống bị chỉnh lùi quá 24 giờ so với mốc cao nhất từng ghi nhận -> vô hiệu hóa tạm thời và yêu cầu chỉnh lại giờ. *(Lưu ý: chỉ áp dụng khi `expires_at > 0` để tránh ảnh hưởng máy có cài Deep Freeze ở gói Vĩnh viễn).*

---

## Phần 5: Cấu trúc thư mục dự án (Project Structure)

Tổ chức theo mô hình **Monorepo (Cargo Workspace + Tauri v2 + WiX Installer)** giúp tách biệt rõ ràng từng tầng, biên dịch chéo dễ dàng và kiểm soát dependency chặt chẽ:

```text
ClassGrid/
├── Cargo.toml                        # Workspace root (shared versions, LTO/size release profiles)
├── crates/
│   ├── classgrid-proto/              # Dinh nghia Wire Protocol (Message framing, Bincode/FlatBuffers)
│   │   └── src/
│   │       ├── control.rs            # Heartbeat, Auth, Lock, AppRule, NetRule, SystemCmd
│   │       ├── media.rs              # BroadcastHeader, FecShard, PliNack, ThumbnailPacket
│   │       └── file_transfer.rs      # ChunkHeader, Manifest, UploadTicket
│   │
│   ├── classgrid-net/                # Tang mang loi (Dung chung cho Teacher & Student)
│   │   └── src/
│   │       ├── discovery.rs          # UDP Multicast/Broadcast Beacon & Static IP fallback
│   │       ├── transport_ctrl.rs     # TCP + TLS 1.3 (hoac Noise Protocol) Control Channel
│   │       ├── multicast_fec.rs      # UDP Multicast + Token Bucket Pacer + Reed-Solomon FEC
│   │       ├── relay_tree.rs         # Auto-Probe, Hierarchical Relay Tree (K=5) & Self-Healing
│   │       └── file_engine.rs        # Chunked P2P Distribute & Concurrency-Limited Collect + SHA-256
│   │
│   ├── classgrid-media/              # Media Engine (Capture, HW Codec, Render)
│   │   └── src/
│   │       ├── dxgi_capture.rs       # IDXGIOutputDuplication + Dirty-Rect + UAC ACCESS_LOST recovery
│   │       ├── gpu_scaler.rs         # D3D11 Shader downscale cho Thumbnail 320x180
│   │       ├── encoder_mft.rs        # Windows Media Foundation HW H.264 (NVENC/QSV/AMF)
│   │       ├── encoder_sw.rs         # Fallback OpenH264 + Hybrid Sharp-Text (Zstd/WebP tile)
│   │       ├── decoder_d3d11.rs      # DXVA2/D3D11VA Hardware Decoder + Fallback SW
│   │       └── d3d11_viewer.rs       # Cua so Broadcast Fullscreen/Windowed render truc tiep SwapChain
│   │
│   ├── classgrid-sys/                # Windows Internals & OS-Level Controllers
│   │   └── src/
│   │       ├── session0.rs           # WTS Session monitor + CreateProcessAsUserW (SYSTEM token)
│   │       ├── ipc.rs                # Secured Named Pipe (SDDL) + Shared Memory RingBuffer
│   │       ├── input_ctrl.rs         # SendInput (ScanCode/VirtualDesk) + SendSAS (Ctrl+Alt+Del)
│   │       ├── lock_desktop.rs       # CreateDesktopW / SwitchDesktop + Dead-man's Switch
│   │       ├── app_blocker.rs        # ETW Kernel-Process + PE Version/Authenticode/SHA-256 Check
│   │       ├── net_blocker_wfp.rs    # WFP User-mode API (FWPM_SESSION_FLAG_DYNAMIC)
│   │       ├── dns_filter.rs         # Local DNS Proxy 127.0.0.1:53 + DoH Policy Blocker
│   │       ├── self_protect.rs       # Service/Process/NTFS DACL Hardening + Argon2id verifier
│   │       └── power_wol.rs          # Wake-on-LAN Magic Packet + InitiateSystemShutdownExW
│   │
│   └── classgrid-license/            # Ban quyen thuong mai
│       └── src/
│           ├── ed25519_verify.rs     # Public key embedded + signature verification
│           ├── hwid.rs               # SMBIOS UUID + CPU ID + Disk Serial (2-of-3 Fuzzy Match)
│           ├── seat_manager.rs       # Floating LAN Seat Counter & Dual-Side Lease
│           └── clock_guard.rs        # High-Water Mark chong lui dong ho
│
├── apps/
│   ├── student-service/              # Binary 1: ClassGrid.Service.exe (Session 0 SYSTEM)
│   ├── student-session/              # Binary 2: ClassGrid.SessionHost.exe (User Session GUI/DXGI)
│   ├── teacher-console/              # Binary 3: ClassGrid.Teacher.exe (Tauri v2 + React/WebGL2)
│   │   ├── src-tauri/                # Rust Backend ket noi truc tiep crates/*
│   │   └── ui/                       # React + TypeScript + WebGL2 Thumbnail Wall
│   └── load-simulator/               # Tool Stress Test gia lap 80-200 Student Clients
│
├── installer/
│   ├── custom-actions/               # Native Rust/C++ DLL xac thuc Uninstall Password cho MSI
│   └── wix/                          # WiX v4/v5 scripts build ClassGridStudent.msi & Teacher.msi
│
├── tools/
│   └── license-generator/            # (Tach ra repo Private!) CLI/API ky .cglic bang Private Key
│
└── docs/                             # Tai lieu kien truc, GPO deployment guide, stress-test logs
```

---

## Phần 6: Lộ trình phát triển & Kiểm thử 80 máy (Phased Roadmap)

### 6.1. Lộ trình Phát triển Thực chiến (6 Giai đoạn — ~24 Tuần)

| Giai đoạn | Thời gian dự kiến | Mục tiêu & Deliverables chính | Tiêu chí hoàn thành (Definition of Done) |
| :--- | :--- | :--- | :--- |
| **Phase 1: Core & Discovery** | Tuần 1 – 4 | Kiến trúc Session 0 + SessionHost + IPC/SharedMem; LAN Discovery; Control Channel (TLS/Noise); Thumbnail Wall 80 ô (DXGI GPU downscale + WebGL2). | 80 Virtual Clients + 2 máy thật lên lưới Thumbnail mượt; Student Agent < 18 MB RAM idle, < 1% CPU. |
| **Phase 2: System & File Sync** | Tuần 5 – 8 | Wake-on-LAN, Shutdown/Restart, Remote Exec, Chat/Message; Chunked File Distribute (Relay Tree) & Collect (Upload Queue + SHA-256). | Đẩy file 500 MB xuống 80 máy thành công 100% khớp SHA-256; thu 80 bài cùng lúc RAM Teacher không vượt 200 MB. |
| **Phase 3: Control & Blocking** | Tuần 9 – 12 | Remote Control 1-to-1 (`SendInput` + `SendSAS`); Khóa màn hình (`SwitchDesktop` + Fail-Safe); ETW App Blocker (chống đổi tên `.exe`); WFP + Local DNS Web Filter. | Đổi tên `chrome.exe` -> `notepad.exe` vẫn bị chặn < 50ms; bật Chặn Internet cắt sạch Web/DoH nhưng LAN & Broadcast vẫn chạy bình thường. |
| **Phase 4: Broadcast 1-to-80** | Tuần 13 – 17 | Hardware H.264 MFT + DXGI Capture + Hybrid Sharp-Text; UDP Multicast + Token Bucket Pacer + Reed-Solomon FEC; Auto-Probe & Fallback sang Hierarchical Relay Tree. | Trình chiếu 1080p xuống 80 máy trên Switch 100Mbps: độ trễ < 120ms, mất 3% gói không đen màn hình, kill Relay Node tự nối lại < 500ms. |
| **Phase 5: Security & Installer** | Tuần 18 – 21 | Hệ thống License Offline Ed25519 + Fuzzy HWID + Dual-Side Floating Seats; DACL Self-Protection; WiX MSI Installer + Uninstall Password Custom Action. | Không thể End Task / Stop Service / Gỡ MSI khi sai mật khẩu; kích hoạt Offline trong 10 giây; patch Teacher không thể vượt quá `max_seats`. |
| **Phase 6: Pilot & Release** | Tuần 22 – 24 | Stress Test tổng lực 100 máy; Chạy thử nghiệm (Pilot) trên phòng máy trường học thật (cả máy cũ Win10 RAM 4GB + Deep Freeze); Ký số Code Signing & Submit Whitelist AV. | 0 báo động giả Windows Defender/BKAV; chạy liên tục 8 giờ (Soak Test) không leak RAM, không mất kết nối. |

---

### 6.2. Hướng dẫn Giả lập tải (Stress Test) 80 Client ngay trên 1–2 máy tính cá nhân

Bạn **không cần sở hữu sẵn 80 máy tính** mới có thể kiểm thử nút thắt mạng và bộ nhớ. Quy trình kiểm thử thực chiến gồm 3 lớp:

#### Bước 1: Xây dựng `load-simulator.exe` (Virtual Client Swarm)
- Biên dịch một công cụ Rust dùng chung đúng crate `classgrid-net`, `classgrid-proto`, `classgrid-license`.
- Trên **Máy B** (1 laptop/PC cá nhân có 16GB RAM), chạy lệnh:
  ```bash
  load-simulator.exe --count 80 --teacher-ip 192.168.1.10 --mode full-telemetry
  ```
- 80 tiến trình ảo (80 `tokio` tasks độc lập, mỗi task có `MachineID` & socket riêng) sẽ thực hiện **tải mạng và CPU thật**:
  - Đăng ký kết nối TLS, nhận License Lease, gửi Heartbeat và gửi Thumbnail WebP (đọc xoay vòng từ 10 ảnh mẫu để không tốn CPU chụp màn hình ảo) đúng lịch trình Staggered Jitter.
  - Tham gia nhận đủ 100% luồng **Broadcast UDP Multicast / Relay Tree**, **chạy giải mã Reed-Solomon FEC thực sự**, kiểm tra tính toàn vẹn của từng GOP/IDR và ghi nhận thời gian hồi hình (`IDR_Recovery_Ms`), tỷ lệ khung hình hỏng (`Corrupted_Frames`).
  - Tham gia nhận/gửi File 500 MB (ghi vào memory sink/SHA-256 verifier hoặc thư mục tạm).
- **Mẹo vàng (Đo trải nghiệm thực tế):** Nối **Máy A (Teacher)**, **Máy B (78 Virtual Clients)** và **Máy C (1 máy laptop cấu hình yếu thật, chạy full `ClassGrid.Service` + `SessionHost` có GUI/DXGI)** qua **1 chiếc Switch 100Mbps phổ thông (giá ~150.000 VNĐ)**. Như vậy bạn vừa tạo đủ tải băng thông của 80 máy đi qua đúng con Switch 100Mbps thật, vừa tận mắt nhìn chất lượng hình ảnh và đo RAM/CPU thực tế trên Máy C!

#### Bước 2: Tiêm lỗi mạng có chủ đích (Network Chaos Engineering)
Sử dụng công cụ **Clumsy** (dùng WinDivert trên Windows) hoặc **Linux `tc netem`** trên máy định tuyến trung gian để ép hệ thống qua 5 bài test khắc nghiệt:

| Bài Test (Chaos Scenario) | Cách giả lập | Tiêu chí ĐẠT (Pass Criteria) |
| :--- | :--- | :--- |
| **1. Nghẽn băng thông 100Mbps** | Cắm qua Switch 100Mbps thật (hoặc ép NIC speed về `100 Mbps Full Duplex`). | Broadcast 1080p mượt, NIC Teacher < 30 Mbps (Tree) hoặc < 8 Mbps (Multicast). |
| **2. Rớt gói cục bộ (Packet Loss)** | Tiêm `3% random packet drop` + `20ms jitter` bằng Clumsy. | Reed-Solomon FEC tự sửa 100%, **0 khung hình bị đen**, không có bão NACK. |
| **3. Switch chặn Multicast** | Dùng Windows Firewall chặn toàn bộ `239.255.0.0/16`. | Hệ thống tự phát hiện trong 500ms và **Fallback sang Relay Tree** thành công cho 80/80 máy. |
| **4. Sập nút trung gian (Node Churn)** | Kill ngẫu nhiên 2 Relay Nodes tầng 1 ngay giữa lúc đang trình chiếu video. | Các máy nhánh con tự tái kết nối sang Parent dự phòng và hồi hình trong **< 1.5 giây**. |
| **5. Soak Test 8 tiếng (Leak Check)** | Chạy liên tục 8 giờ kết hợp Broadcast 2h + Thu/Gửi file 10 lần + Bật/Tắt Lock. | RAM Student Agent ổn định phẳng (< 25 MB, tăng trưởng < 1 MB/giờ), 0 handle leak, 0 crash. |

---

## Phần 7: Các rủi ro thực tế khi thương mại hóa & Cách phòng tránh

### 7.1. Rủi ro Số 1: Windows Defender & Antivirus báo nhầm virus (False Positive)
Phần mềm quản lý phòng máy có nhiều hành vi trùng khớp với RAT/Trojan (chụp màn hình, giả lập phím chuột, chạy dịch vụ SYSTEM, tự bảo vệ chống kill/gỡ, chặn mạng). Nếu bị Defender xóa file khi cài ở trường học, dự án thương mại sẽ thất bại ngay lập tức.

**Checklist phòng tránh bắt buộc:**
1. **Chứng chỉ Ký số (Code Signing Certificate):**
   - Ký số toàn bộ `.exe`, `.dll` (kể cả Custom Action DLL) và `.msi` bằng thuật toán `SHA-256` kèm **RFC 3161 Timestamp** (để chữ ký không hết hạn sau khi cert đáo hạn).
   - **Lựa chọn tối ưu chi phí & uy tín nhất hiện nay:** **Microsoft Azure Trusted Signing** (hoặc EV Code Signing Certificate từ DigiCert/Sectigo). Azure Trusted Signing có chi phí thấp hơn nhiều so với EV Token truyền thống và được Windows SmartScreen cấp độ tin cậy (Reputation) rất nhanh.
2. **Kỷ luật viết code "Sạch" (AV-Friendly Engineering):**
   - **Tuyệt đối KHÔNG dùng Packer/Obfuscator nặng** (như UPX, Themida, VMProtect) -> các trình nén này gần như chắc chắn kích hoạt cờ Heuristic/ML của Defender!
   - **Tuyệt đối KHÔNG tiêm DLL vào tiến trình khác** (`CreateRemoteThread`, `WriteProcessMemory`, global DLL hook). Các kỹ thuật đã chọn ở Phần 3 (ETW, WFP User-mode, `CreateDesktopW`, `SendInput`) đều là API chính thống 100% của Microsoft.
   - **Không bao giờ lén lút thêm lệnh PowerShell tắt/exclude Windows Defender** trong installer — đây là dấu hiệu nhận diện Malware hạng nặng.
   - Điền đầy đủ Version Resource (`CompanyName`, `ProductName`, `FileDescription`, `LegalCopyright`) trong mọi binary.
3. **Quy trình Whitelist chủ động trước khi phát hành (Pre-Release Submission):**
   - Trước mỗi bản release chính thức, nộp file MSI/EXE lên cổng **Microsoft Security Intelligence (WDSI — Software Developer Portal)** để Microsoft quét và gắn nhãn Clean trước khi gửi khách hàng.
   - Tại thị trường Việt Nam, **nộp mẫu Whitelist cho BKAV, Kaspersky Allowlist và Bitdefender** (rất nhiều trường học Việt Nam cài sẵn BKAV Pro/Endpoint).

---

### 7.2. Rủi ro Hạ tầng Mạng: Switch "dỏm", Đa VLAN & Wi-Fi lẫn LAN
- **Vấn đề:** Phòng máy trường học thường nối ghép nhiều Switch TP-Link/D-Link 100Mbps không quản lý, hoặc có thêm 1 cục Wi-Fi cắm chung vào Switch đó. Nếu đẩy Multicast thô, cục Wi-Fi sẽ sập vì Multicast trên Wi-Fi chạy ở tốc độ cơ sở rất thấp (1–6 Mbps).
- **Phòng tránh:**
  - Luôn đặt **`IP_MULTICAST_TTL = 1`** để không bao giờ rò rỉ ra ngoài subnet.
  - Mặc định trong UI cho phép Admin chọn 3 chế độ truyền tải: **`Auto (Khuyến nghị)`**, **`Force Relay Tree (An toàn cho Switch cũ/Wi-Fi)`**, **`Force Multicast (Phòng máy có IGMP Snooping)`**.
  - Cung cấp sẵn công cụ **"LAN Diagnostic Tool"** tích hợp trong Teacher Console: bấm 1 nút để đo tốc độ Switch (100M vs 1G), kiểm tra xem Switch có chặn Multicast không, và gợi ý cấu hình tối ưu cho kỹ thuật viên nhà trường.

---

### 7.3. Rủi ro Hiển thị: DPI Scaling hỗn hợp & Đa màn hình (Multi-Monitor)
- **Vấn đề:** Máy giáo viên thường là Laptop đời mới màn hình FullHD/2K/4K chạy DPI Scaling **125% – 150%**, trong khi 80 máy học sinh dùng màn hình 19–22 inch `1366×768` hoặc `1920×1080` ở **100%**. Nếu không xử lý DPI, hình chụp bị cắt góc (chỉ thấy 2/3 màn hình) và click chuột Remote Control bị lệch tọa độ.
- **Phòng tránh:**
  - Khai báo Manifest **`PerMonitorV2`** (`dpiAwareness = PerMonitorV2`) cho cả `SessionHost` và `TeacherConsole`.
  - Giao thức tọa độ Remote Control luôn truyền giá trị chuẩn hóa `float32 [0.0 .. 1.0]` trên bounding box màn hình mục tiêu; `SessionHost` tự quy đổi sang hệ tọa độ vật lý `Virtual Screen` trước khi gọi `SendInput`.
  - Cho phép Giáo viên chọn rõ **Monitor 1 / Monitor 2** khi trình chiếu (hỗ trợ kịch bản Giáo viên cắm máy chiếu/màn hình phụ).

---

### 7.4. Rủi ro UAC Secure Desktop & Màn hình Đăng nhập (Winlogon)
- **Vấn đề:** Khi học sinh nhấn chạy file cài đặt kích hoạt hộp thoại UAC (màn hình tối lại chuyển sang Desktop `Winlogon`), DXGI Desktop Duplication trên Desktop `Default` sẽ lập tức trả về lỗi `DXGI_ERROR_ACCESS_LOST` -> Giáo viên bị mất hình hoặc không bấm nút "Yes" trên UAC giùm học sinh được.
- **Phòng tránh:**
  - Nhờ `ClassGrid.SessionHost.exe` chạy với token **`SYSTEM`**, nó có quyền truy cập cả `Winlogon` desktop.
  - Khi bắt được `DXGI_ERROR_ACCESS_LOST`, vòng lặp capture gọi `OpenInputDesktop(0, FALSE, GENERIC_ALL)` -> `SetThreadDesktop(hDesk)` -> tái khởi tạo `IDXGIOutputDuplication` trong < 100ms -> Giáo viên nhìn thấy và điều khiển được cả màn hình UAC lẫn màn hình đăng nhập Windows!

---

### 7.5. Rủi ro Đặc thù Phòng máy Việt Nam: Phần mềm Đóng băng Ổ cứng (Deep Freeze / Shadow Defender)
- **Vấn đề:** > 70% phòng máy tin học tại Việt Nam sử dụng **Deep Freeze** hoặc **Shadow Defender**. Mỗi khi khởi động lại, toàn bộ thay đổi trên ổ `C:` bị xóa sạch.
- **Phòng tránh:**
  - **Student Agent:** Không lưu trạng thái động bắt buộc phải sống sót qua reboot (như Seat Token hay log khổng lồ — chỉ ghi log giới hạn xoay vòng tối đa 10 MB). Hướng dẫn kỹ thuật viên mở băng (Thaw) trước khi cài MSI Student và đóng băng lại sau khi cài xong.
  - **Teacher Console:** Cho phép tùy chọn lưu thư mục **Thu bài (`Submissions`)** và file **License `.cglic`** sang ổ đĩa không đóng băng (ổ `D:` hoặc `ThawSpace`).
  - **Clock-Rollback Guard:** Tự động bỏ qua cảnh báo lùi đồng hồ ở bản quyền Vĩnh viễn (`expires_at == 0`) để không báo lỗi nhầm khi máy bị đóng băng reset lại Registry.

---

> [!TIP]
> **Gợi ý bước tiếp theo (Deep-Dive & Triển khai):**
> Do mỗi phân hệ trong bản thiết kế này đều có chiều sâu kỹ thuật rất lớn, nếu bạn muốn triển khai ngay vào repository `ClassGrid`, chúng ta có thể đi sâu chi tiết (kèm sơ đồ gói tin binary & mã nguồn khung chuẩn Production) vào từng phần theo nhu cầu của bạn:
> 1. **Deep-Dive Phần 1 & 5:** Khởi tạo cấu trúc Cargo Workspace `ClassGrid` + code khung **Session 0 Service <-> SessionHost IPC/SharedMem**.
> 2. **Deep-Dive Phần 2:** Thiết kế chi tiết Wire Protocol cho **UDP Multicast + Reed-Solomon FEC + Hierarchical Relay Tree** & Prototype trình chiếu 1-to-80 kèm `load-simulator`.
> 3. **Deep-Dive Phần 3:** Mã nguồn chuẩn Win32 cho **ETW App Blocker**, **WFP Dynamic Internet Blocker**, hoặc **Secure LockDesktop**.
> 4. **Deep-Dive Phần 4:** Thiết kế hoàn chỉnh hệ thống **Ed25519 Offline Licensing + WiX MSI Uninstall Password**.

---

## Phụ lục Bổ sung Kỹ thuật (Nhóm 1 → Nhóm 4: `F1` – `F15`)

Các tính năng thương mại bổ sung đã được thiết kế và tích hợp trực tiếp vào lõi Rust Workspace (`classgrid-proto`, `classgrid-net`, `classgrid-media`, `classgrid-sys`, `classgrid-license`, `classgrid-classroom`):

- **Nhóm 1 — Trình chiếu & Tương tác Màn hình Nâng cao (`F1`–`F4`):**
  - `F1` **Student Exhibit (`exhibit_relay.rs`):** Máy HS X đẩy 1 luồng H.264/FEC đã đóng gói AEAD về Máy Giáo Viên → Giáo viên kiểm duyệt và tái phát xuống 79 máy còn lại (tự loại trừ echo loop, có công tắc cắt sóng tức thì `< 1ms`).
  - `F2` **Audio Broadcast & Mute All (`audio.rs`):** Trộn PCM Stereo (WASAPI Loopback + Mic), Jitter Buffer 40ms sắp theo `capture_ts_us`, ghép chung luồng UDP (`FrameKind::AudioOpus`), kèm `IAudioEndpointVolume::SetMute` tắt loa toàn phòng.
  - `F3` **Windowed/PiP Broadcast & Screen Annotation (`annotation.rs`):** Chế độ xem cửa sổ thu nhỏ để học sinh vừa nhìn vừa thực hành + lớp nét vẽ chuẩn hóa `[0..1]` bất biến theo DPI.
  - `F4` **Zero-CPU-Reencode Lecture Recorder (`recorder.rs`):** Ghi thẳng gói H.264 + Opus vào container `.cgrec` (0% CPU encode thêm) kèm trình trích xuất `.h264`.
- **Nhóm 2 — Nghiệp vụ Giảng dạy & Tương tác (`F5`–`F9`, crate `classgrid-classroom`):**
  - `F5` **Attendance Register:** Điểm danh đầu giờ, tự gắn tên lên Thumbnail/Thu bài, xuất CSV UTF-8 BOM chuẩn tiếng Việt Excel.
  - `F6` **Student Groups & Chia đề Chẵn/Lẻ:** `split_even_odd_exam_groups` chia tự động Đề A (máy lẻ) / Đề B (máy chẵn).
  - `F7` **Help Queue & 2-Way Chat:** Hàng đợi giơ tay FIFO + chat 1-1/cả lớp.
  - `F8` **Custom Room Map:** Lưu/đọc sơ đồ dãy bàn thực tế có lối đi dạng JSON.
  - `F9` **Quick Poll:** Trắc nghiệm nhanh chống bình chọn trùng lặp theo `machine_id`.
- **Nhóm 3 — Kiểm soát Thi cử & Giám sát Sâu (`F10`–`F12`, crate `classgrid-sys`):**
  - `F10` **USB Mass Storage Block & Clipboard Wipe (`exam_controls.rs`):** Khóa `USBSTOR` (`Start=4`) giữ nguyên chuột/phím HID + `EmptyClipboard()`.
  - `F11` **Active Window Tracker (`window_tracker.rs`):** `GetForegroundWindow` + `GetWindowTextW` chỉ gửi sự kiện khi đổi cửa sổ + cảnh báo rời khỏi phần mềm thi.
  - `F12` **Remote Launch All (`launcher.rs`):** Xác thực chống command injection trước khi mở đồng loạt URL/App bằng `ShellExecuteW`.
- **Nhóm 4 — Vận hành Thương mại (`F13`–`F15`):**
  - `F13` **Multi-Room `ClassroomID` & Jittered Exponential Backoff (`reconnect.rs`):** Cách ly nhiều phòng Lab trên cùng LAN + tự kết nối lại mượt khi đổi laptop giáo viên.
  - `F14` **Ed25519-Signed Offline LAN Auto-Updater (`updater.rs`):** Xác thực chữ ký nhà sản xuất Ed25519 + SHA-256 trước khi tự nâng cấp qua P2P K=4.
  - `F15` **LAN Diagnostic & Hardware Inventory (`inventory.rs`):** Phát hiện ổ cứng `< 5 GB`, dây mạng rớt gói `> 2%`, gợi ý chế độ Broadcast và xuất CSV kiểm kê.

### Gia cố Lõi Vận hành Thực chiến (`C1` – `C7`)
- **`C1` Crash-Safe Rollback & Full Dead-Man's Switch (`rollback.rs`):** Ghi Atomic Journal trước khi thay đổi DNS/USBSTOR/Lock/WFP; tự động khôi phục sạch khi khởi động lại sau cúp điện hoặc mất heartbeat máy Giáo viên quá 45s.
- **`C2` Multi-NIC Physical Selector (`nic_selector.rs`):** Tự lọc bỏ card ảo (`VMware`, `VirtualBox`, `vEthernet`, `Docker`, `Radmin`, `ZeroTier`, `Tailscale`), ưu tiên card Ethernet vật lý `Up`, tính Directed Broadcast và ép `IP_MULTICAST_IF`.
- **`C3` Adaptive Bitrate Controller (`abr.rs`):** Tự hạ bậc bitrate/FPS (`5.0M → 3.2M → 1.8M → 1.0M`) khi `loss > 3%` và chỉ nâng lại sau 5 chu kỳ liên tiếp sạch (`< 0.5%`, chống dao động).
- **`C4` Persistent Lab Store & 10MB Rotating Audit Log (`persistence.rs`):** Lưu atomic danh sách MAC WoL, sơ đồ phòng, 3 bộ Preset môn học tiếng Việt (*Dạy học*, *Thi Lập trình*, *Thi LMS/VP*) tại phân vùng không đóng băng + log xoay vòng giới hạn cứng `<= 10 MB`.
- **`C5` Strict Exam Anti-Tamper & Single-Instance Mutex (`anti_tamper.rs`):** Khóa `cmd`, `powershell`, `regedit`, `taskmgr`, `netsh`, `control` bằng PE `OriginalFilename` + `CreateMutexW` chống chạy trùng tiến trình.
- **`C6` Aspect-Ratio Letterbox Viewport (`letterbox.rs`):** Bảo toàn tỷ lệ khung hình khi chiếu `16:10`/`16:9` xuống màn hình `4:3` cũ và ánh xạ chính xác tọa độ click Remote Control bỏ qua viền đen.
- **`C7` Reusable `TeacherController` Core API (`apps/teacher-console/src/lib.rs`):** Kiến trúc `TeacherCommand` / `TeacherEvent` (JSON-serializable) khớp 1-1 với `IClassroomAdapter` để cắm trực tiếp Tauri v2 UI mà không viết lại bất kỳ logic mạng/bản quyền nào.
