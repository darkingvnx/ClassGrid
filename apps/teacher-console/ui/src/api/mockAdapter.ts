import type { IClassGridBridge, Unsubscribe } from './bridge';
import type {
  ActiveTransportMode,
  AppBlockPolicy,
  AttendanceRecord,
  BlockedEventLog,
  BroadcastConfig,
  ChatMessageItem,
  FileTransferJob,
  LanDiagnosticResult,
  LanTelemetrySnapshot,
  LicenseStatus,
  MonitorInfo,
  NetworkAdapterItem,
  OfflineUpdateInfo,
  PolicyPreset,
  QuickPollState,
  StudentNode,
  ThumbnailFrameEvent,
  WebBlockPolicy,
} from './types';

const SAMPLE_NAMES = [
  'Nguyễn Minh Anh', 'Trần Quốc Bảo', 'Lê Thị Khánh Chi', 'Phạm Gia Huy',
  'Hoàng Ngọc Lan', 'Vũ Đức Mạnh', 'Đặng Thảo Nhi', 'Bùi Tuấn Kiệt',
  'Đỗ Phương Linh', 'Ngô Hoàng Nam', 'Dương Mỹ Duyên', 'Lý Trung Hiếu',
];

const SAMPLE_WINDOWS = [
  'main.cpp — Visual Studio Code',
  'BaiTap_Tuan05.docx — Microsoft Word',
  'lms.school.edu.vn — Microsoft Edge',
  'Code::Blocks 20.03 — tim_kiem.c',
  'Slide_ThucHanh.pptx — PowerPoint',
  'Desktop — Windows 11 Pro',
];

const POLICY_PRESETS: PolicyPreset[] = [
  {
    id: 'normal_teaching',
    name: 'Dạy học bình thường',
    description: 'Mở Internet & ứng dụng học tập, chặn mạng xã hội giải trí.',
    blockAllInternet: false,
    webMode: 'blacklist',
    domains: ['*.tiktok.com', '*.facebook.com'],
    appMode: 'blacklist',
    blockUsbStorage: false,
    clearClipboard: false,
    blockAdminTools: false,
  },
  {
    id: 'exam_programming',
    name: 'Thi Lập trình (C++/Python)',
    description: 'Cắt Internet (giữ LAN), chỉ mở VS Code / Code::Blocks, khóa USBSTOR & xóa Clipboard.',
    blockAllInternet: true,
    webMode: 'blacklist',
    domains: [],
    appMode: 'exam_whitelist',
    blockUsbStorage: true,
    clearClipboard: true,
    blockAdminTools: true,
  },
  {
    id: 'exam_office_lms',
    name: 'Thi Trắc nghiệm LMS / VP',
    description: 'Whitelist duy nhất *.edu.vn, chặn công cụ hệ thống (cmd/powershell/taskmgr) & USB.',
    blockAllInternet: false,
    webMode: 'whitelist',
    domains: ['*.edu.vn', 'lms.local'],
    appMode: 'blacklist',
    blockUsbStorage: true,
    clearClipboard: true,
    blockAdminTools: true,
  },
];

function createMockStudents(count = 80): StudentNode[] {
  const now = Date.now();
  return Array.from({ length: count }, (_, idx) => {
    const num = idx + 1;
    const isOffline = num === 14 || num === 39 || num === 62 || num === 77;
    const isRelayL1 = !isOffline && num <= 5;
    const isRelayL2 = !isOffline && num > 5 && num <= 30;
    const isHandRaised = num === 7 || num === 23;
    const isLocked = num === 19 || num === 20;

    const logs: BlockedEventLog[] =
      num === 12 || num === 45
        ? [
            {
              id: `log-${num}-1`,
              timestamp: now - 45_000,
              type: 'app_etw',
              target: 'notepad.exe (OriginalFilename: chrome.exe)',
              reason: 'Phát hiện đổi tên file thực thi',
            },
            {
              id: `log-${num}-2`,
              timestamp: now - 120_000,
              type: 'dns_domain',
              target: 'www.facebook.com',
              reason: 'Chặn bởi Local DNS Filter',
            },
          ]
        : num === 61
          ? [
              {
                id: `log-${num}-1`,
                timestamp: now - 30_000,
                type: 'usb_block',
                target: 'E:\\portable_game.exe (DRIVE_REMOVABLE)',
                reason: 'Chặn thực thi từ ổ đĩa USB',
              },
            ]
          : [];

    const row = Math.floor(idx / 10);
    const col = idx % 10;
    const aisleGap = col >= 5 ? 0.06 : 0;

    return {
      machineId: `cg-node-${String(num).padStart(3, '0')}`,
      seatIndex: num,
      hostname: `PC-${String(num).padStart(2, '0')}`,
      studentName: SAMPLE_NAMES[idx % SAMPLE_NAMES.length],
      studentCode: `HS${String(1100 + num)}`,
      ip: `192.168.1.${100 + num}`,
      mac: `D8:BB:C1:42:10:${num.toString(16).padStart(2, '0').toUpperCase()}`,
      state: isOffline ? 'offline' : 'online',
      relayRole: isRelayL1 ? 'relay_l1' : isRelayL2 ? 'relay_l2' : 'leaf',
      parentId: isRelayL2 ? `cg-node-00${(num % 5) + 1}` : undefined,
      flags: {
        isLocked,
        isInternetBlocked: num % 9 === 0,
        isWebFiltered: true,
        isAppBlocked: true,
        isHandRaised,
        isExamMode: false,
        isAudioMuted: false,
        isUsbStorageBlocked: false,
      },
      telemetry: {
        cpuPercent: isOffline ? 0 : Math.round((8 + (num % 22)) * 10) / 10,
        ramUsedMb: isOffline ? 0 : 12 + (num % 9), // Student Agent siêu nhẹ 12-20MB
        ramTotalMb: 8192,
        rttMs: isOffline ? 0 : 1 + (num % 4),
        packetLossPct: isOffline ? 0 : num === 42 || num === 58 ? 3.1 : num % 17 === 0 ? 0.4 : 0,
        linkSpeedMbps: num % 3 === 0 ? 100 : 1000,
        diskFreeGb: num === 42 ? 2.4 : num === 68 ? 4.1 : 64 + (num % 80),
        diskTotalGb: 256,
      },
      lastSeenAt: isOffline ? now - 600_000 : now,
      recentLogs: logs,
      activeWindowTitle: isOffline ? 'Offline' : SAMPLE_WINDOWS[idx % SAMPLE_WINDOWS.length],
      helpTopic: num === 7 ? 'Em bị lỗi biên dịch dòng 42' : num === 23 ? 'Không thấy đề thi trong Desktop' : undefined,
      seatCoord: {
        row,
        col,
        x: 0.03 + (col / 10) * 0.88 + aisleGap,
        y: 0.06 + (row / 8) * 0.86,
      },
      groupTag: num % 2 === 1 ? 'De_A_Le' : 'De_B_Chan',
    };
  });
}

export class MockClassGridAdapter implements IClassGridBridge {
  private students: StudentNode[] = createMockStudents(80);
  private broadcastMode: ActiveTransportMode = 'idle';
  private exhibitSourceId: string | null = null;
  private isRecording = false;
  private audioBroadcastActive = false;
  private activePoll: QuickPollState | null = null;
  private attendance: AttendanceRecord[] = [];
  private chatLogs: ChatMessageItem[] = [
    {
      id: 'chat-init-1',
      channelId: 'cg-node-007',
      senderName: 'Đặng Thảo Nhi (PC-07)',
      text: 'Thầy ơi em bị lỗi biên dịch dòng 42 bài tìm kiếm nhị phân ạ.',
      timestamp: Date.now() - 90_000,
    },
  ];
  private adapters: NetworkAdapterItem[] = [
    {
      id: 'nic-eth0',
      name: 'Ethernet (Realtek PCIe GbE)',
      description: 'Card mạng LAN vật lý — Đã gắn IP_MULTICAST_IF',
      ipv4: '192.168.1.10',
      isPhysicalEthernet: true,
      isVirtual: false,
      selected: true,
    },
    {
      id: 'nic-wifi',
      name: 'Wi-Fi (Intel AX211)',
      description: 'Mạng không dây dự phòng',
      ipv4: '192.168.10.44',
      isPhysicalEthernet: false,
      isVirtual: false,
      selected: false,
    },
    {
      id: 'nic-vmnet8',
      name: 'VMware Network Adapter VMnet8',
      description: 'Card ảo (Tự động loại trừ bởi C2 NicSelector)',
      ipv4: '192.168.232.1',
      isPhysicalEthernet: false,
      isVirtual: true,
      selected: false,
    },
  ];

  private studentListeners = new Set<(s: StudentNode[]) => void>();
  private telemetryListeners = new Set<(t: LanTelemetrySnapshot) => void>();
  private transferListeners = new Set<(j: FileTransferJob) => void>();
  private alertListeners = new Set<(id: string, log: BlockedEventLog) => void>();
  private thumbListeners = new Set<(f: ThumbnailFrameEvent) => void>();
  private pollListeners = new Set<(p: QuickPollState) => void>();
  private timerId: number | null = null;

  constructor() {
    this.attendance = this.students
      .filter((s) => s.state === 'online')
      .map((s) => ({
        machineId: s.machineId,
        hostname: s.hostname,
        studentName: s.studentName,
        studentCode: s.studentCode ?? 'HS0000',
        className: '11A1',
        signedInAt: Date.now() - 300_000,
      }));
    this.startTelemetryLoop();
  }

  private emitStudents() {
    const snapshot = this.students.map((s) => ({
      ...s,
      flags: { ...s.flags },
      telemetry: { ...s.telemetry },
      recentLogs: [...s.recentLogs],
    }));
    this.studentListeners.forEach((cb) => cb(snapshot));
  }

  private emitTelemetry() {
    const snap = this.buildTelemetry();
    this.telemetryListeners.forEach((cb) => cb(snap));
  }

  private buildTelemetry(): LanTelemetrySnapshot {
    const onlineCount = this.students.filter((s) => s.state === 'online').length;
    const tx =
      this.broadcastMode === 'multicast_fec'
        ? 4.6
        : this.broadcastMode === 'relay_tree'
          ? 23.0
          : 0.3;
    const audioTx = this.audioBroadcastActive ? 0.1 : 0;

    return {
      onlineCount,
      totalCount: this.students.length,
      activeMode: this.broadcastMode,
      relayFanoutK: 5,
      nicTxMbps: Number((tx + audioTx + (Math.random() * 0.3 - 0.15)).toFixed(1)),
      nicRxMbps: Number(((this.exhibitSourceId ? 4.8 : 1.8) + Math.random() * 0.25).toFixed(1)),
      avgRttMs: this.broadcastMode === 'relay_tree' ? 3 : 2,
      fecRecoveredPackets: this.broadcastMode === 'idle' ? 0 : Math.floor(Math.random() * 14),
      activeRelays: this.broadcastMode === 'relay_tree' ? 5 : 0,
      abrTierLabel: this.broadcastMode === 'idle' ? 'Standby' : '5.0M / 30fps (UltraSharp)',
      exhibitSourceId: this.exhibitSourceId,
      isRecording: this.isRecording,
      audioBroadcastActive: this.audioBroadcastActive,
    };
  }

  private startTelemetryLoop() {
    if (typeof window === 'undefined') return;
    this.timerId = window.setInterval(() => {
      this.emitTelemetry();
    }, 1000);
  }

  destroy() {
    if (this.timerId !== null) window.clearInterval(this.timerId);
  }

  async getInitialStudents() {
    return this.students.map((s) => ({ ...s, flags: { ...s.flags }, telemetry: { ...s.telemetry } }));
  }

  async getMonitors(): Promise<MonitorInfo[]> {
    return [
      { id: 'mon-1', name: 'Màn hình chính (1920×1080)', width: 1920, height: 1080, dpiScale: 1.0, isPrimary: true },
      { id: 'mon-2', name: 'Máy chiếu / Màn phụ (1920×1080)', width: 1920, height: 1080, dpiScale: 1.25, isPrimary: false },
    ];
  }

  async getLicenseStatus(): Promise<LicenseStatus> {
    const online = this.students.filter((s) => s.state === 'online').length;
    return {
      valid: true,
      licId: 'CG-2026-001042',
      org: 'Phòng Máy Tin Học 01 — ClassGrid Demo',
      edition: 'PRO',
      maxSeats: 80,
      activeSeats: online,
      expiresAt: 0,
      hwidMatchScore: '3/3',
      features: ['broadcast', 'student_exhibit', 'audio_opus', 'remote_ctrl', 'web_filter', 'app_block', 'file_p2p', 'offline_updater'],
      classroomId: 'LAB-01',
      rollbackSafeActive: true,
    };
  }

  async getTelemetry() {
    return this.buildTelemetry();
  }

  async getPolicyPresets() {
    return POLICY_PRESETS;
  }

  async getNetworkAdapters() {
    return this.adapters.map((a) => ({ ...a }));
  }

  async getAttendance() {
    return [...this.attendance];
  }

  async getActivePoll() {
    return this.activePoll;
  }

  async getChatHistory(channelId: string) {
    return this.chatLogs.filter((c) => c.channelId === channelId || channelId === 'ALL');
  }

  async getOfflineUpdateInfo(): Promise<OfflineUpdateInfo> {
    return {
      currentVersion: '0.2.0',
      availableVersion: '0.2.1',
      packageName: 'ClassGridStudent_0.2.1_x64.msi',
      ed25519Signed: true,
      sha256Short: '8f4c12a9e3b07d21',
    };
  }

  async subscribeThumbnails(machineIds: string[]) {
    const now = Date.now();
    machineIds.forEach((machineId) => {
      this.thumbListeners.forEach((cb) =>
        cb({ machineId, width: 320, height: 180, timestamp: now, payload: `mock-frame:${machineId}` })
      );
    });
  }

  async startBroadcast(config: BroadcastConfig) {
    this.exhibitSourceId = null;
    this.broadcastMode =
      config.transport === 'force_relay_tree' ? 'relay_tree' : 'multicast_fec';
    this.audioBroadcastActive = Boolean(config.includeAudio);
    this.emitTelemetry();
  }

  async stopBroadcast() {
    this.broadcastMode = 'idle';
    this.exhibitSourceId = null;
    this.audioBroadcastActive = false;
    this.emitTelemetry();
  }

  async startStudentExhibit(machineId: string, includeAudio: boolean) {
    this.exhibitSourceId = machineId;
    this.broadcastMode = 'relay_tree';
    this.audioBroadcastActive = includeAudio;
    this.emitTelemetry();
  }

  async stopStudentExhibit() {
    this.exhibitSourceId = null;
    this.broadcastMode = 'idle';
    this.audioBroadcastActive = false;
    this.emitTelemetry();
  }

  async setAudioMute(machineIds: string[], muted: boolean) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'online') {
        s.flags.isAudioMuted = muted;
      }
    });
    this.emitStudents();
  }

  async toggleRecording(active: boolean) {
    this.isRecording = active;
    this.emitTelemetry();
  }

  async setLockState(machineIds: string[], locked: boolean) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'online') {
        s.flags.isLocked = locked;
      }
    });
    this.emitStudents();
  }

  async openRemoteControl(_machineId: string) {}
  async sendCtrlAltDel(_machineId: string) {}

  async clearHandRaise(machineIds: string[]) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if (target.size === 0 || target.has(s.machineId)) {
        s.flags.isHandRaised = false;
        s.helpTopic = undefined;
      }
    });
    this.emitStudents();
  }

  async applyAppPolicy(machineIds: string[], policy: AppBlockPolicy) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if (target.size === 0 || target.has(s.machineId)) {
        s.flags.isAppBlocked = policy.blockedNames.length > 0 || policy.mode === 'exam_whitelist';
        s.flags.isUsbStorageBlocked = policy.blockRemovableUsb;
      }
    });
    this.emitStudents();
  }

  async applyWebPolicy(machineIds: string[], policy: WebBlockPolicy) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if (target.size === 0 || target.has(s.machineId)) {
        s.flags.isInternetBlocked = policy.blockAllInternet;
        s.flags.isWebFiltered = policy.domains.length > 0;
      }
    });
    this.emitStudents();
  }

  async setExamMode(machineIds: string[], enabled: boolean) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'online') {
        s.flags.isExamMode = enabled;
        s.flags.isInternetBlocked = enabled;
        s.flags.isAppBlocked = enabled;
        s.flags.isUsbStorageBlocked = enabled;
      }
    });
    this.emitStudents();
  }

  async applyPolicyPreset(machineIds: string[], presetId: string) {
    const preset = POLICY_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'online') {
        s.flags.isInternetBlocked = preset.blockAllInternet;
        s.flags.isWebFiltered = preset.domains.length > 0;
        s.flags.isAppBlocked = preset.appMode === 'exam_whitelist' || preset.blockAdminTools;
        s.flags.isUsbStorageBlocked = preset.blockUsbStorage;
        s.flags.isExamMode = preset.id !== 'normal_teaching';
      }
    });
    this.emitStudents();
  }

  async setExamHardware(machineIds: string[], blockUsbStorage: boolean, _clearClipboard: boolean) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'online') {
        s.flags.isUsbStorageBlocked = blockUsbStorage;
      }
    });
    this.emitStudents();
  }

  async startAttendanceSession(_title: string, _mandatory: boolean): Promise<AttendanceRecord[]> {
    const now = Date.now();
    this.attendance = this.students
      .filter((s) => s.state === 'online')
      .map((s) => ({
        machineId: s.machineId,
        hostname: s.hostname,
        studentName: s.studentName,
        studentCode: s.studentCode ?? 'HS0000',
        className: '11A1',
        signedInAt: now,
      }));
    return [...this.attendance];
  }

  async splitEvenOddExamGroups() {
    const oddIds: string[] = [];
    const evenIds: string[] = [];
    this.students.forEach((s, i) => {
      if (i % 2 === 0) {
        s.groupTag = 'De_A_Le';
        oddIds.push(s.machineId);
      } else {
        s.groupTag = 'De_B_Chan';
        evenIds.push(s.machineId);
      }
    });
    this.emitStudents();
    return { oddIds, evenIds };
  }

  async launchQuickPoll(question: string, options: string[]): Promise<QuickPollState> {
    const poll: QuickPollState = {
      pollId: Date.now(),
      question,
      options: options.map((label) => ({ label, votes: 0, percent: 0 })),
      totalResponses: 0,
      active: true,
    };
    this.activePoll = poll;
    this.pollListeners.forEach((cb) => cb({ ...poll }));

    // Simulate real-time 76-student votes arriving over Noise Control Channel
    const online = this.students.filter((s) => s.state === 'online').length;
    let remaining = online;
    const iv = window.setInterval(() => {
      const batch = Math.min(remaining, 12);
      remaining -= batch;
      for (let i = 0; i < batch; i++) {
        const pick = Math.random() < 0.62 ? 1 % poll.options.length : Math.floor(Math.random() * poll.options.length);
        poll.options[pick].votes += 1;
        poll.totalResponses += 1;
      }
      poll.options.forEach((o) => {
        o.percent = poll.totalResponses > 0 ? Math.round((o.votes * 100) / poll.totalResponses) : 0;
      });
      this.pollListeners.forEach((cb) => cb({ ...poll, options: poll.options.map((o) => ({ ...o })) }));
      if (remaining <= 0) window.clearInterval(iv);
    }, 320);

    return poll;
  }

  async sendChatMessage(channelId: string, text: string): Promise<ChatMessageItem> {
    const item: ChatMessageItem = {
      id: `chat-${Date.now()}`,
      channelId,
      senderName: 'Giáo viên',
      text,
      timestamp: Date.now(),
    };
    this.chatLogs.push(item);
    return item;
  }

  async distributeFile(machineIds: string[], localPath: string, targetDir: string): Promise<FileTransferJob> {
    const count = machineIds.length > 0 ? machineIds.length : this.students.filter((s) => s.state === 'online').length;
    return this.simulateTransfer('distribute', localPath.split(/[\\/]/).pop() || 'BaiGiang.zip', count, targetDir);
  }

  async collectFiles(machineIds: string[], _sourceDir: string, _ext: string[], saveRoot: string): Promise<FileTransferJob> {
    const count = machineIds.length > 0 ? machineIds.length : this.students.filter((s) => s.state === 'online').length;
    return this.simulateTransfer('collect', 'ThuBai_ThucHanh', count, saveRoot);
  }

  async pushSignedOfflineUpdate(machineIds: string[]): Promise<FileTransferJob> {
    const count = machineIds.length > 0 ? machineIds.length : this.students.filter((s) => s.state === 'online').length;
    return this.simulateTransfer('distribute', 'ClassGridStudent_0.2.1_x64.msi (Ed25519 Verified)', count, 'C:\\Program Files\\ClassGrid');
  }

  private simulateTransfer(
    direction: 'distribute' | 'collect',
    title: string,
    totalMachines: number,
    destinationPath: string
  ): FileTransferJob {
    const job: FileTransferJob = {
      jobId: `job-${Date.now()}`,
      direction,
      title,
      totalBytes: 52_428_800,
      completedMachines: 0,
      totalMachines,
      activeSlots: direction === 'collect' ? 4 : 4,
      speedMbps: direction === 'collect' ? 48.5 : 86.4,
      sha256VerifiedCount: 0,
      state: 'running',
      destinationPath,
    };

    const step = window.setInterval(() => {
      job.completedMachines = Math.min(job.totalMachines, job.completedMachines + (direction === 'distribute' ? 10 : 6));
      job.sha256VerifiedCount = job.completedMachines;
      if (job.completedMachines >= job.totalMachines) {
        job.state = 'completed';
        job.activeSlots = 0;
        window.clearInterval(step);
      }
      this.transferListeners.forEach((cb) => cb({ ...job }));
    }, 340);

    return job;
  }

  async wakeOnLan(machineIds: string[]) {
    const target = new Set(machineIds);
    this.students.forEach((s) => {
      if ((target.size === 0 || target.has(s.machineId)) && s.state === 'offline') {
        s.state = 'online';
        s.telemetry.cpuPercent = 12;
        s.telemetry.ramUsedMb = 14;
        s.telemetry.rttMs = 2;
        s.activeWindowTitle = 'Desktop — Windows 11 Pro';
      }
    });
    this.emitStudents();
    this.emitTelemetry();
  }

  async powerAction(machineIds: string[], action: 'shutdown' | 'restart' | 'logoff') {
    if (action === 'shutdown') {
      const target = new Set(machineIds);
      this.students.forEach((s) => {
        if (target.size === 0 || target.has(s.machineId)) {
          s.state = 'offline';
          s.flags.isLocked = false;
          s.flags.isHandRaised = false;
          s.telemetry.cpuPercent = 0;
          s.telemetry.ramUsedMb = 0;
          s.activeWindowTitle = 'Offline';
        }
      });
      this.emitStudents();
      this.emitTelemetry();
    }
  }

  async sendMessage(_machineIds: string[], _message: string) {}
  async launchRemote(_machineIds: string[], _target: string, _mode: 'interactive' | 'silent_system') {}

  async selectNetworkAdapter(adapterId: string) {
    this.adapters = this.adapters.map((a) => ({ ...a, selected: a.id === adapterId }));
    return this.adapters.map((a) => ({ ...a }));
  }

  async runLanDiagnostics(): Promise<LanDiagnosticResult> {
    const online = this.students.filter((s) => s.state === 'online');
    const gigabitCount = online.filter((s) => s.telemetry.linkSpeedMbps === 1000).length;
    const flakyMachines = online
      .filter((s) => s.telemetry.packetLossPct > 2.0)
      .map((s) => ({ hostname: s.hostname, lossPct: s.telemetry.packetLossPct }));
    const lowDiskMachines = online
      .filter((s) => s.telemetry.diskFreeGb < 5.0)
      .map((s) => ({ hostname: s.hostname, diskFreeGb: s.telemetry.diskFreeGb }));

    return {
      checkedAt: Date.now(),
      gigabitCount,
      fastEthernetCount: online.length - gigabitCount,
      multicastDeliveryPct: 96.4,
      avgRttMs: 2.1,
      recommendedMode: 'multicast_fec',
      flakyMachines,
      lowDiskMachines,
    };
  }

  async windowMinimize() {}
  async windowToggleMaximize() {
    return false;
  }
  async windowClose() {}
  async windowStartDragging() {}
  async saveCommercialSetup(payload: {
    classroomId: string;
    classroomPassphrase: string;
    uninstallPassword: string;
    licenseToken: string;
  }): Promise<LicenseStatus> {
    const lic = await this.getLicenseStatus();
    return {
      ...lic,
      classroomId: payload.classroomId || lic.classroomId,
    };
  }
  async getLocalHwid() {
    return {
      activationCode: 'CGHW1.DEMO-PREVIEW-MODE-RUN-WINDOWS-APP-TO-GET-REAL-HWID',
      requestCode: 'REQ1.DEMO0001.DEMO0002.DEMO0003',
      hostname: 'TEACHER-DEMO-PC',
    };
  }
  async exportStudentDeployPackage() {
    return {
      folderPath: 'C:\\Users\\Teacher\\Documents\\ClassGrid_Student_Deploy',
      configPath: 'C:\\Users\\Teacher\\Documents\\ClassGrid_Student_Deploy\\classgrid-deploy.cfg',
      teacherIp: '192.168.1.10:49200',
      classroomId: 'LAB-01',
    };
  }

  onStudentsUpdated(cb: (s: StudentNode[]) => void): Unsubscribe {
    this.studentListeners.add(cb);
    return () => this.studentListeners.delete(cb);
  }
  onThumbnailFrame(cb: (f: ThumbnailFrameEvent) => void): Unsubscribe {
    this.thumbListeners.add(cb);
    return () => this.thumbListeners.delete(cb);
  }
  onTelemetryTick(cb: (t: LanTelemetrySnapshot) => void): Unsubscribe {
    this.telemetryListeners.add(cb);
    return () => this.telemetryListeners.delete(cb);
  }
  onTransferProgress(cb: (j: FileTransferJob) => void): Unsubscribe {
    this.transferListeners.add(cb);
    return () => this.transferListeners.delete(cb);
  }
  onSecurityAlert(cb: (id: string, log: BlockedEventLog) => void): Unsubscribe {
    this.alertListeners.add(cb);
    return () => this.alertListeners.delete(cb);
  }
  onPollUpdated(cb: (p: QuickPollState) => void): Unsubscribe {
    this.pollListeners.add(cb);
    return () => this.pollListeners.delete(cb);
  }
}

export const classGridApi: IClassGridBridge = new MockClassGridAdapter();
