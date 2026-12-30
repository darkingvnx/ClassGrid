import type {
  BroadcastMode,
  ClassroomTelemetry,
  IClassroomAdapter,
  MockAppScreen,
  StudentNode,
} from './tauriInterface';

const LAST_NAMES = ['Nguyễn', 'Trần', 'Lê', 'Phạm', 'Hoàng', 'Huỳnh', 'Phan', 'Vũ', 'Võ', 'Đặng', 'Bùi', 'Đỗ'];
const MIDDLE_NAMES = ['Minh', 'Quốc', 'Thị', 'Đức', 'Gia', 'Ngọc', 'Thanh', 'Tuấn', 'Khánh', 'Hải', 'Bảo', 'Phương'];
const FIRST_NAMES = ['Anh', 'Bảo', 'Hương', 'Khang', 'Linh', 'Nam', 'Vy', 'Long', 'Trang', 'Dũng', 'Nhi', 'Huy', 'Khoa', 'Thảo', 'Phúc', 'Quân'];
const APPS: MockAppScreen[] = ['vscode', 'browser', 'word', 'slides', 'vscode', 'desktop', 'paint'];

export class MockClassroomAdapter implements IClassroomAdapter {
  private students: StudentNode[] = [];
  private telemetry: ClassroomTelemetry;
  private listeners = new Set<(s: StudentNode[], t: ClassroomTelemetry) => void>();
  private transferTimer: ReturnType<typeof setInterval> | null = null;
  private nextJobId = 1001;

  constructor() {
    this.students = this.generate80Students();
    this.telemetry = {
      onlineCount: this.students.filter((s) => s.status === 'online').length,
      totalCount: 80,
      licenseMaxSeats: 80,
      licenseOrg: 'THPT Nguyễn Trãi — Phòng Lab 01',
      licensePerpetual: true,
      broadcastActive: false,
      broadcastMonitor: 1,
      broadcastModeSetting: 'auto',
      effectiveTransport: 'Multicast + FEC',
      nicBandwidthMbps: 1.9,
      fecRecoveredFrames: 128,
      packetLossPct: 0.2,
      examModeActive: false,
      activeTransfer: null,
    };
  }

  private generate80Students(): StudentNode[] {
    const offlineSet = new Set([19, 44, 63, 78]);
    const handSet = new Set([7, 23, 52]);
    const violationMap = new Map<number, StudentNode['violations']>([
      [12, [{ id: 'v1', timestamp: '08:14:22', kind: 'app_blocked', detail: 'Chặn chrome.exe (đổi tên thành notepad.exe)', detector: 'ETW PE OriginalFilename' }]],
      [34, [{ id: 'v2', timestamp: '08:16:05', kind: 'domain_blocked', detail: 'Chặn truy cập www.youtube.com', detector: 'Local DNS NXDOMAIN' }]],
      [61, [{ id: 'v3', timestamp: '08:17:41', kind: 'usb_blocked', detail: 'Chặn thực thi E:\\portable_game.exe (USB)', detector: 'ETW Removable Drive' }]],
    ]);

    return Array.from({ length: 80 }, (_, idx) => {
      const n = idx + 1;
      const code = String(n).padStart(2, '0');
      const isOffline = offlineSet.has(n);
      const name = `${LAST_NAMES[idx % LAST_NAMES.length]} ${MIDDLE_NAMES[(idx * 3) % MIDDLE_NAMES.length]} ${FIRST_NAMES[(idx * 5) % FIRST_NAMES.length]}`;
      return {
        machineId: `LAB01-PC${code}`,
        computerName: `PC-${code}`,
        studentName: name,
        ip: `192.168.1.${100 + n}`,
        mac: `02:00:43:47:01:${n.toString(16).padStart(2, '0').toUpperCase()}`,
        status: isOffline ? 'offline' : 'online',
        nicSpeedMbps: n <= 16 ? 1000 : 100,
        cpuPct: isOffline ? 0 : 8 + ((idx * 17) % 45),
        ramUsedMb: isOffline ? 0 : 2100 + ((idx * 131) % 3400),
        ramTotalMb: n <= 20 ? 16384 : 8192,
        agentRamMb: isOffline ? 0 : 13 + (idx % 5),
        relayTier: n <= 5 ? 1 : n <= 25 ? 2 : 3,
        locked: n === 15 || n === 16,
        internetBlocked: n === 34 || n === 35,
        appBlocked: n === 12 || n === 61,
        handRaised: handSet.has(n),
        activeApp: APPS[idx % APPS.length],
        violations: violationMap.get(n) ?? [],
      };
    });
  }

  private emit() {
    const online = this.students.filter((s) => s.status === 'online').length;
    this.telemetry.onlineCount = online;
    const baseThumb = online * 0.025;
    const bcastAdd = this.telemetry.broadcastActive
      ? this.telemetry.effectiveTransport === 'Multicast + FEC'
        ? 4.6
        : 23.0
      : 0;
    this.telemetry.nicBandwidthMbps = Number((baseThumb + bcastAdd).toFixed(1));
    const snapS = this.students.map((s) => ({ ...s, violations: [...s.violations] }));
    const snapT = { ...this.telemetry };
    this.listeners.forEach((cb) => cb(snapS, snapT));
  }

  async getStudents() {
    return this.students;
  }

  async getTelemetry() {
    return this.telemetry;
  }

  subscribe(listener: (students: StudentNode[], telemetry: ClassroomTelemetry) => void) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async setBroadcast(active: boolean, monitor: 1 | 2, mode: BroadcastMode) {
    this.telemetry.broadcastActive = active;
    this.telemetry.broadcastMonitor = monitor;
    this.telemetry.broadcastModeSetting = mode;
    this.telemetry.effectiveTransport =
      mode === 'relay_tree' ? 'Relay Tree K=5' : 'Multicast + FEC';
    this.emit();
  }

  async setLockScreen(machineIds: string[], locked: boolean) {
    const set = new Set(machineIds);
    this.students.forEach((s) => {
      if (s.status === 'online' && (set.size === 0 || set.has(s.machineId))) {
        s.locked = locked;
      }
    });
    this.emit();
  }

  async setInternetBlock(machineIds: string[], blocked: boolean) {
    const set = new Set(machineIds);
    this.students.forEach((s) => {
      if (s.status === 'online' && (set.size === 0 || set.has(s.machineId))) {
        s.internetBlocked = blocked;
      }
    });
    this.emit();
  }

  async setAppBlock(machineIds: string[], blocked: boolean) {
    const set = new Set(machineIds);
    this.students.forEach((s) => {
      if (s.status === 'online' && (set.size === 0 || set.has(s.machineId))) {
        s.appBlocked = blocked;
      }
    });
    this.emit();
  }

  async setExamMode(enabled: boolean) {
    this.telemetry.examModeActive = enabled;
    this.students.forEach((s) => {
      if (s.status === 'online') {
        s.internetBlocked = enabled;
        s.appBlocked = enabled;
      }
    });
    this.emit();
  }

  async clearHandRaise(machineId: string) {
    const target = this.students.find((s) => s.machineId === machineId);
    if (target) target.handRaised = false;
    this.emit();
  }

  async startDistributeFile(machineIds: string[], fileName: string, destDir: string) {
    const targets = this.students.filter(
      (s) => s.status === 'online' && (machineIds.length === 0 || machineIds.includes(s.machineId)),
    );
    this.runMockTransfer('distribute_p2p', `Gửi "${fileName}" → ${destDir}`, targets.length, 'Cây P2P K=4 • Noise_XXpsk3 • SHA-256');
  }

  async startCollectFiles(machineIds: string[], sessionName: string) {
    const targets = this.students.filter(
      (s) => s.status === 'online' && (machineIds.length === 0 || machineIds.includes(s.machineId)),
    );
    this.runMockTransfer('collect_submissions', `Thu bài "${sessionName}"`, targets.length, 'Giới hạn 4 luồng ghi • Tự phân thư mục');
  }

  private runMockTransfer(
    kind: 'distribute_p2p' | 'collect_submissions',
    title: string,
    totalCount: number,
    detail: string,
  ) {
    if (this.transferTimer) clearInterval(this.transferTimer);
    let done = 0;
    const jobId = this.nextJobId++;
    this.telemetry.activeTransfer = {
      jobId,
      kind,
      title,
      completedCount: 0,
      totalCount,
      percent: 0,
      detail,
      active: true,
    };
    this.emit();

    this.transferTimer = setInterval(() => {
      done = Math.min(totalCount, done + (kind === 'distribute_p2p' ? 8 : 4));
      this.telemetry.activeTransfer = {
        jobId,
        kind,
        title,
        completedCount: done,
        totalCount,
        percent: totalCount > 0 ? Math.round((done / totalCount) * 100) : 100,
        detail,
        active: done < totalCount,
      };
      this.emit();
      if (done >= totalCount && this.transferTimer) {
        clearInterval(this.transferTimer);
        this.transferTimer = null;
      }
    }, 280);
  }

  async wakeOnLan(machineIds: string[]) {
    const set = new Set(machineIds);
    this.students.forEach((s) => {
      if (s.status === 'offline' && (set.size === 0 || set.has(s.machineId))) {
        s.status = 'online';
        s.cpuPct = 14;
        s.ramUsedMb = 2400;
        s.agentRamMb = 14;
      }
    });
    this.emit();
  }

  async powerAction(machineIds: string[], action: 'shutdown' | 'restart') {
    const set = new Set(machineIds);
    this.students.forEach((s) => {
      if (s.status === 'online' && (set.size === 0 || set.has(s.machineId))) {
        if (action === 'shutdown') {
          s.status = 'offline';
          s.locked = false;
          s.cpuPct = 0;
          s.ramUsedMb = 0;
          s.agentRamMb = 0;
        }
      }
    });
    this.emit();
  }

  async sendMessage(_machineIds: string[], _message: string) {
    this.emit();
  }
}
