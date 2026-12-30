# DESIGN SYSTEM & UI RULES: ClassGrid Teacher Console (Linear-Style Desktop Native)

Áp dụng bắt buộc cho toàn bộ mã nguồn giao diện `apps/teacher-console/ui` (Tauri v2 + React + TypeScript + Tailwind CSS + WebGL2).

---

## 1. Triết lý cốt lõi & Lệnh cấm "AI Slop"
ClassGrid là **công cụ điều khiển phòng máy chuyên nghiệp**, không phải trang web marketing. Mọi màn hình phải đạt cảm giác: **nhanh, sắc, im lặng, mật độ cao nhưng thoáng mắt**.

* **CẤM TUYỆT ĐỐI:**
  * Không dùng gradient tím/xanh/hồng làm nền, header hay nút bấm chính.
  * Không dùng Emoji (`🔒`, `🚀`, `📡`, `⚠️`) thay cho icon. Bắt buộc dùng **Lucide Icons** (`stroke-width="1.5"` hoặc `1.75"`, kích thước chuẩn `14px` / `16px`).
  * Không lạm dụng `shadow-lg` / `shadow-xl` cho card hay panel. Phân tách vùng giao diện bằng **độ chênh màu nền 3 cấp độ** kết hợp **viền mảnh `1px`**.
  * Không dùng padding kiểu landing page (`p-8`, `gap-8`, `rounded-3xl`). Bo góc tối đa: `4px` (badge/tag), `6px` (nút/input), `8px` (ô thumbnail/panel), `10px` (modal/popover).
  * Không tạo trang cuộn dọc toàn màn hình (`body` scroll). Đây là ứng dụng Desktop.

---

## 2. Kiến trúc Khung Desktop Native (`100vh` App Shell)
Khóa chặt khung nhìn `h-screen w-screen overflow-hidden select-none` (chỉ bật `select-text` cho vùng log, IP, MAC, hoặc input).

Bố cục cố định 4 vùng:
1. **Top Titlebar / Command Bar (`h-10` — 40px):**
   * Tích hợp vùng kéo cửa sổ Tauri (`data-tauri-drag-region`).
   * Trái: Tên lớp học / Bộ lọc nhanh (Tất cả, Online, Đang khóa, Giơ tay, Cảnh báo).
   * Giữa: Ô **Command Palette (`Ctrl+K`)** kiêm tìm nhanh máy theo tên/IP/học sinh.
   * Phải: Nút **Trình chiếu (Broadcast 1-to-80)** nổi bật nhất thanh trên, nút **Chế độ Thi cử**, chuyển Light/Dark và cụm nút Minimize/Maximize/Close kiểu Windows 11.
2. **Left Icon Rail / Collapsible Sidebar (`w-12` thu gọn hoặc `w-52` mở rộng):**
   * Chuyển đổi giữa các không gian làm việc: **Giám sát lưới (80 máy)**, **Chặn Web/App**, **Gửi & Thu bài**, **Nhật ký & Chẩn đoán LAN**, **Bản quyền & Cài đặt**.
   * Dùng đường kẻ dọc `1px` phân cách, không đổ bóng.
3. **Main Workspace (`flex-1 min-h-0`):**
   * Chiếm tối thiểu **80–85% diện tích màn hình** cho **WebGL2 Thumbnail Wall** (cuộn nội bộ mượt mà, có thanh chỉnh mật độ lưới `4x3 | 6x4 | 8x5 | 10x8` hoặc slider Zoom).
   * **Right Inspector Drawer (`w-80` — 320px):** Mặc định ẩn hoặc thu gọn để nhường chỗ cho lưới 80 máy; chỉ trượt ra (`150ms`) khi click chọn 1 máy để xem preview lớn, nút Điều khiển 1-to-1, thông số phần cứng và log chặn gần nhất.
4. **Bottom Telemetry Status Bar (`h-7` — 28px):**
   * Font `11px` monospace (`tabular-nums`), hiển thị liên tục trên 1 dòng:
     * `Online: 76/80` (chấm xanh)
     * `Mode: Multicast + FEC` hoặc `Relay Tree (K=5)`
     * `NIC TX: 4.6 Mbps` | `RTT: 2ms`
     * `License: PRO (76/80 seats)`

---

## 3. Hệ thống Màu sắc & Phân tầng Bề mặt (3-Tier Surface Tokens)
Mặc định thiết kế **Dark Mode làm chuẩn** (giảm mỏi mắt khi dạy nhiều ca), hỗ trợ **Light Mode** đồng bộ cùng cấu trúc biến CSS:

| Vai trò (Token) | Dark Mode (Linear Slate/Zinc) | Light Mode (Clean Neutral) | Mục đích sử dụng |
| :--- | :--- | :--- | :--- |
| `--bg-base` | `#0B0D10` | `#F4F5F7` | Nền lưới phía sau 80 ô thumbnail |
| `--bg-surface` | `#12151A` | `#FFFFFF` | Sidebar, Topbar, Card, Drawer |
| `--bg-elevated` | `#1A1E26` | `#F9FAFB` | Nút bấm hover, Dropdown, Context Menu, Modal |
| `--border-subtle` | `rgba(255, 255, 255, 0.08)` | `rgba(15, 23, 42, 0.08)` | Viền chia khu vực, viền ô thumbnail mặc định |
| `--border-strong` | `rgba(255, 255, 255, 0.16)` | `rgba(15, 23, 42, 0.16)` | Viền input focus, viền hover |
| `--text-primary` | `#EDEDEF` | `#111827` | Tiêu đề, tên máy, nhãn chính |
| `--text-secondary` | `#8A8F98` | `#4B5563` | Tên học sinh, mô tả phụ, icon mặc định |
| `--text-muted` | `#5C626E` | `#9CA3AF` | Máy Offline, nhãn trạng thái tắt |

**Màu ngữ nghĩa (Semantic Colors — chỉ dùng cho trạng thái & hành động, không tô mảng lớn):**
* **Primary Accent (Xanh dương kỹ thuật `#3B82F6` / `#2563EB`):** Ô đang chọn, nút Trình chiếu khi hoạt động, tab đang mở.
* **Success (`#10B981`):** Máy Online, truyền file khớp SHA-256, Relay Node khỏe.
* **Warning (`#F59E0B`):** Học sinh giơ tay, đang bật Chặn Web/App, Chế độ Thi cử, Relay Node tải cao.
* **Danger (`#EF4444`):** Đang Khóa màn hình, phát hiện đổi tên `.exe` bị ETW chặn, lệnh Tắt máy / Khởi động lại.

---

## 4. Typography & Quy chuẩn Hiển thị Tiếng Việt
* **UI Sans:** `'Inter', 'Geist', 'Segoe UI', system-ui, sans-serif` (hỗ trợ dấu tiếng Việt sắc nét, không bị lệch độ cao dấu mũ).
* **Technical Mono:** `'JetBrains Mono', 'Cascadia Code', monospace`.
* **Thang chữ gọn (Compact Desktop Scale):**
  * Tiêu đề khu vực / Modal: `14px` (`font-semibold`, `tracking-[-0.01em]`).
  * Nhãn nút bấm / Menu / Tên máy: `12.5px` – `13px` (`font-medium`).
  * Metadata / Badge / Status Bar: `11px` (`font-medium`).
* **Bắt buộc `font-variant-numeric: tabular-nums`** cho mọi con số biến động (số máy `76/80`, băng thông `23.4 Mbps`, `%` tiến độ thu/gửi file, đồng hồ đếm ngược khóa máy) để chống giật ngang.
* **Nhãn Tiếng Việt ngắn gọn (1–3 từ):** Dùng `"Trình chiếu"`, `"Khóa máy"`, `"Chặn mạng"`, `"Thu bài"`, `"Gửi file"`, `"Điều khiển"` — tuyệt đối không viết câu dài lên nút bấm. Mọi chữ dài hơn chiều rộng ô phải dùng `truncate` kèm tooltip.

---

## 5. Quy tắc Thiết kế Lưới 80 Thumbnail (WebGL2 Wall)
Lưới 80 máy là trung tâm của ClassGrid, phải đảm bảo đọc nhanh trạng thái trong < 1 giây:
* **Tỷ lệ khung hình:** Cố định `16:9` cho vùng ảnh WebGL2/Canvas.
* **Thanh thông tin dưới mỗi ô (`h-6` — 24px):**
  * Trái: Chấm trạng thái `6px` + Tên máy (ví dụ `PC-01`) + Tên học sinh rút gọn.
  * Phải: Tối đa 3 icon trạng thái siêu nhỏ `12px` (chỉ hiện khi kích hoạt: Khóa, Chặn mạng, Giơ tay, biểu tượng nút Relay).
* **Trạng thái chọn (Multi-Select):**
  * Hỗ trợ Click, `Ctrl+Click`, `Shift+Click`, và kéo chuột khoanh vùng (**Marquee Selection** với khung màu `rgba(59, 130, 246, 0.15)` và viền `1px solid #3B82F6`).
  * Ô đang chọn: viền `1.5px solid var(--accent)` + vòng sáng nhẹ `ring-2 ring-blue-500/20`.
  * Khi có >= 1 máy được chọn: trượt lên **Floating Action Bar** gọn ở cạnh dưới lưới (chứa: số máy đang chọn + Khóa / Mở khóa / Gửi file / Nhắn tin / Chặn mạng / Bỏ chọn).
* **Trạng thái Offline:** Không dùng màu đỏ chói; hiển thị nền tối dịu `--bg-surface`, icon màn hình tắt mờ (`opacity-40`) và nút hover `Bật máy (WoL)`.

---

## 6. Tương tác Desktop, Phím tắt & Chuyển động Vi mô
* **Menu chuột phải (Context Menu) chuẩn Desktop:** Click chuột phải lên 1 máy hoặc nhóm máy đang chọn phải mở ngay menu gồm: *Điều khiển từ xa (Double-click)*, *Xem phóng to*, *Khóa / Mở khóa*, *Gửi file riêng*, *Nhắn tin*, *Mở ứng dụng / URL*, *Bật / Khởi động lại / Tắt máy*.
* **Phím tắt bắt buộc (hiển thị badge phím tắt mờ bên phải menu/tooltip):**
  * `Ctrl + K`: Mở Command Palette (chạy nhanh mọi lệnh hoặc nhảy tới máy `PC-xx`).
  * `Ctrl + A`: Chọn tất cả máy đang hiển thị theo bộ lọc.
  * `Esc`: Bỏ chọn / Đóng Drawer / Đóng Modal.
  * `F5`: Bắt đầu / Dừng Trình chiếu màn hình.
  * `Ctrl + L`: Khóa / Mở khóa các máy đang chọn.
* **Chuyển động (Motion):**
  * Thời lượng ngắn và dứt khoát: `120ms` cho hover/click nút, `160ms` cho mở Drawer/Popover, dùng `cubic-bezier(0.2, 0, 0, 1)`.
  * Không dùng animation nảy (`bounce`), không nhấp nháy rối mắt ngoại trừ chấm `LIVE` đỏ nhỏ khi đang Broadcast hoặc biểu tượng học sinh giơ tay.
* **Xác nhận an toàn (Safe Guard):** Các lệnh tác động diện rộng (`Tắt 80 máy`, `Khởi động lại`, `Bật Chế độ Thi cử`) bắt buộc có Dialog xác nhận gọn, ghi rõ số lượng máy bị ảnh hưởng và đặt nút xác nhận màu đỏ (`Danger`).

---

## 7. Checklist Tự Kiểm Tra Trước Khi Hoàn Thành UI (Self-Audit)
Trước khi báo hoàn tất một màn hình/component, AI bắt buộc tự rà soát:
- [ ] Màn hình ở độ phân giải `1366×768` và `1920×1080` (DPI 100% và 125%) có bị tràn thanh cuộn ngoài hay đè chữ tiếng Việt không?
- [ ] Có đủ 4 trạng thái `default / hover / active / disabled` cho mọi nút bấm và tab không?
- [ ] Đã loại bỏ hoàn toàn emoji, gradient tím mặc định và `shadow-xl` dư thừa chưa?
- [ ] Toàn bộ số liệu telemetry và đếm máy đã gắn `tabular-nums` + font monospace chưa?
- [ ] Dữ liệu giả lập có tách sạch khỏi component UI qua `mockAdapter` đúng interface của Rust Core chưa?