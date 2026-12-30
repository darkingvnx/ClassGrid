// ============================================================================
// 1. STUDENT & THUMBNAIL WALL (classgrid-proto::control & media)
// ============================================================================

export type StudentConnectionState = 'online' | 'offline' | 'reconnecting';
export type RelayRole = 'leaf' | 'relay_l1' | 'relay_l2' | 'direct';

export interface StudentTelemetry {
  cpuPercent: number;
  ramUsedMb: number;
  ramTotalMb: number;
  rttMs: number;
  packetLossPct: number;
  linkSpeedMbps: 100 | 1000;
  diskFreeGb: number;
  diskTotalGb: number;
}

export interface StudentFlags {
  isLocked: boolean;
  isInternetBlocked: boolean;
  isWebFiltered: boolean;
  isAppBlocked: boolean;
  isHandRaised: boolean;
  isExamMode: boolean;
  isAudioMuted: boolean;
  isUsbStorageBlocked: boolean;
}

export interface BlockedEventLog {
  id: string;
  timestamp: number;
  type: 'app_etw' | 'dns_domain' | 'url_path' | 'usb_block';
  target: string;          // VD: "notepad.exe (Original: chrome.exe)" hoặc "facebook.com"
  reason: string;          // VD: "PE OriginalFilename match" | "Blacklist"
}

export interface StudentNode {
  machineId: string;       // Hash ổn định từ SMBIOS
  seatIndex: number;       // 1..max_seats
  hostname: string;        // VD: "PC-01"
  studentName: string;     // VD: "Nguyễn Minh Anh"
  studentCode?: string;    // VD: "HS1101" (từ F5 Điểm danh)
  ip: string;
  mac: string;
  state: StudentConnectionState;
  relayRole: RelayRole;
  parentId?: string;       // MachineId của Relay Node cấp trên nếu chạy Mode B
  flags: StudentFlags;
  telemetry: StudentTelemetry;
  lastSeenAt: number;
  recentLogs: BlockedEventLog[];
  activeWindowTitle: string; // F11 Active Window Tracker
  helpTopic?: string;        // F7 Help Request Queue
  seatCoord: { row: number; col: number; x: number; y: number }; // F8 Custom Room Map
  groupTag?: 'De_A_Le' | 'De_B_Chan' | string;                   // F6 Groups
}

export interface ThumbnailFrameEvent {
  machineId: string;
  width: number;           // 320 hoặc 400
  height: number;          // 180 hoặc 225
  timestamp: number;
  /** Khi nối Rust Core: ArrayBuffer/Uint8Array WebP hoặc Blob URL; khi Mock: seed vẽ Canvas */
  payload: Uint8Array | string;
}

// ============================================================================
// 2. BROADCAST 1-TO-80, STUDENT EXHIBIT & LAN TELEMETRY (F1-F4, C2, C3)
// ============================================================================

export type TransportPreference = 'auto' | 'force_multicast' | 'force_relay_tree';
export type ActiveTransportMode = 'idle' | 'multicast_fec' | 'relay_tree';

export interface MonitorInfo {
  id: string;
  name: string;            // VD: "Monitor 1 (1920x1080 - Primary)"
  width: number;
  height: number;
  dpiScale: number;        // 1.0, 1.25, 1.5
  isPrimary: boolean;
}

export interface BroadcastConfig {
  monitorId: string;
  transport: TransportPreference;
  sharpTextMode: boolean;  // Hybrid Zstd/WebP Sharp-Text Overlay khi đứng hình
  lockStudentInput: boolean;
  fullScreenOnStudent: boolean; // false = F3 Windowed PiP mode
  maxBitrateMbps: number;  // Mặc định 5.0
  includeAudio?: boolean;  // F2 WASAPI Audio Broadcast (Opus 48kbps)
}

export interface LanTelemetrySnapshot {
  onlineCount: number;
  totalCount: number;
  activeMode: ActiveTransportMode;
  relayFanoutK: number;    // VD: 5
  nicTxMbps: number;       // VD: 4.6 (Multicast) hoặc 23.0 (Relay Tree)
  nicRxMbps: number;       // VD: 1.9 (80 Thumbnails)
  avgRttMs: number;
  fecRecoveredPackets: number;
  activeRelays: number;
  abrTierLabel: string;          // C3 ABR tier ("5.0M / 30fps")
  exhibitSourceId: string | null; // F1 Active Student Exhibit source
  isRecording: boolean;          // F4 Zero-CPU .cgrec Recorder
  audioBroadcastActive: boolean; // F2 Opus Audio active
}

// ============================================================================
// 3. BLOCKING RULES & POLICY PRESETS (classgrid-sys, F10, C4, C5)
// ============================================================================

export interface AppBlockPolicy {
  mode: 'blacklist' | 'exam_whitelist';
  blockedNames: string[];        // Khớp PE OriginalFilename / InternalName
  blockedSigners: string[];      // VD: "Riot Games, Inc.", "Garena"
  blockRemovableUsb: boolean;
  blockTempAndDownloads: boolean;
  blockAdminTools?: boolean;     // C5 cmd/powershell/regedit/taskmgr
}

export interface WebBlockPolicy {
  blockAllInternet: boolean;     // WFP Dynamic Layer (giữ LAN)
  mode: 'blacklist' | 'whitelist';
  domains: string[];             // VD: "*.youtube.com", "*.facebook.com"
  allowedUrlPaths: string[];     // Qua Browser Policy Extension
}

export interface PolicyPreset {
  id: string;
  name: string;
  description: string;
  blockAllInternet: boolean;
  webMode: 'blacklist' | 'whitelist';
  domains: string[];
  appMode: 'blacklist' | 'exam_whitelist';
  blockUsbStorage: boolean;
  clearClipboard: boolean;
  blockAdminTools: boolean;
}

// ============================================================================
// 4. FILE DISTRIBUTE & COLLECT (classgrid-net::file_p2p)
// ============================================================================

export type TransferDirection = 'distribute' | 'collect';
export type TransferJobState = 'queued' | 'running' | 'verifying_sha256' | 'completed' | 'partial_error';

export interface FileTransferJob {
  jobId: string;
  direction: TransferDirection;
  title: string;                 // Tên file hoặc tên đợt thu bài
  totalBytes: number;
  completedMachines: number;
  totalMachines: number;
  activeSlots: number;           // Collect: tối đa 4-6 máy song song
  speedMbps: number;
  sha256VerifiedCount: number;
  state: TransferJobState;
  destinationPath?: string;
}

// ============================================================================
// 5. CLASSROOM ENGAGEMENT, MULTI-NIC, DIAGNOSTICS & LICENSE (F5-F15, C1-C4)
// ============================================================================

export interface AttendanceRecord {
  machineId: string;
  hostname: string;
  studentName: string;
  studentCode: string;
  className: string;
  signedInAt: number;
}

export interface QuickPollState {
  pollId: number;
  question: string;
  options: { label: string; votes: number; percent: number }[];
  totalResponses: number;
  active: boolean;
}

export interface ChatMessageItem {
  id: string;
  channelId: string; // "ALL" or machineId
  senderName: string;
  text: string;
  timestamp: number;
}

export interface NetworkAdapterItem {
  id: string;
  name: string;
  description: string;
  ipv4: string;
  isPhysicalEthernet: boolean;
  isVirtual: boolean;
  selected: boolean;
}

export interface LanDiagnosticResult {
  checkedAt: number;
  gigabitCount: number;
  fastEthernetCount: number;
  multicastDeliveryPct: number;
  avgRttMs: number;
  recommendedMode: 'multicast_fec' | 'relay_tree';
  flakyMachines: { hostname: string; lossPct: number }[];
  lowDiskMachines: { hostname: string; diskFreeGb: number }[];
}

export interface OfflineUpdateInfo {
  currentVersion: string;
  availableVersion: string;
  packageName: string;
  ed25519Signed: boolean;
  sha256Short: string;
}

export interface LicenseStatus {
  valid: boolean;
  licId: string;
  org: string;
  edition: 'STANDARD' | 'PRO' | 'ENTERPRISE';
  maxSeats: number;
  activeSeats: number;
  expiresAt: number;             // 0 = Vĩnh viễn
  hwidMatchScore: '3/3' | '2/3' | 'mismatch';
  features: string[];
  classroomId: string;           // F13 Multi-room isolation
  rollbackSafeActive: boolean;   // C1 Rollback Journal + Dead-Man's Switch
}
