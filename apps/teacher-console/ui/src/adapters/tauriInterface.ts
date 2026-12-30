/**
 * Decoupled IPC contract between Teacher Console UI and Rust Core (Tauri v2).
 * During UI design review, `MockClassroomAdapter` implements this interface with 80 simulated students.
 * Once design is approved, swap to `TauriClassroomAdapter` (`invoke()` + `listen()`) without changing UI components.
 */

export type StudentStatus = 'online' | 'offline';
export type RelayTier = 1 | 2 | 3;
export type BroadcastMode = 'auto' | 'multicast_fec' | 'relay_tree';
export type MockAppScreen = 'vscode' | 'browser' | 'word' | 'slides' | 'paint' | 'desktop';

export interface PolicyViolationLog {
  id: string;
  timestamp: string;
  kind: 'app_blocked' | 'domain_blocked' | 'usb_blocked';
  detail: string;
  detector: string;
}

export interface StudentNode {
  machineId: string;
  computerName: string;
  studentName: string;
  ip: string;
  mac: string;
  status: StudentStatus;
  nicSpeedMbps: 100 | 1000;
  cpuPct: number;
  ramUsedMb: number;
  ramTotalMb: number;
  agentRamMb: number;
  relayTier: RelayTier;
  locked: boolean;
  internetBlocked: boolean;
  appBlocked: boolean;
  handRaised: boolean;
  activeApp: MockAppScreen;
  violations: PolicyViolationLog[];
}

export interface TransferJobProgress {
  jobId: number;
  kind: 'distribute_p2p' | 'collect_submissions';
  title: string;
  completedCount: number;
  totalCount: number;
  percent: number;
  detail: string;
  active: boolean;
}

export interface ClassroomTelemetry {
  onlineCount: number;
  totalCount: number;
  licenseMaxSeats: number;
  licenseOrg: string;
  licensePerpetual: boolean;
  broadcastActive: boolean;
  broadcastMonitor: 1 | 2;
  broadcastModeSetting: BroadcastMode;
  effectiveTransport: 'Multicast + FEC' | 'Relay Tree K=5';
  nicBandwidthMbps: number;
  fecRecoveredFrames: number;
  packetLossPct: number;
  examModeActive: boolean;
  activeTransfer: TransferJobProgress | null;
}

export interface IClassroomAdapter {
  getStudents(): Promise<StudentNode[]>;
  getTelemetry(): Promise<ClassroomTelemetry>;
  subscribe(listener: (students: StudentNode[], telemetry: ClassroomTelemetry) => void): () => void;

  setBroadcast(active: boolean, monitor: 1 | 2, mode: BroadcastMode): Promise<void>;
  setLockScreen(machineIds: string[], locked: boolean, message?: string): Promise<void>;
  setInternetBlock(machineIds: string[], blocked: boolean): Promise<void>;
  setAppBlock(machineIds: string[], blocked: boolean): Promise<void>;
  setExamMode(enabled: boolean): Promise<void>;
  clearHandRaise(machineId: string): Promise<void>;

  startDistributeFile(machineIds: string[], fileName: string, destDir: string): Promise<void>;
  startCollectFiles(machineIds: string[], sessionName: string, extensions: string[]): Promise<void>;

  wakeOnLan(machineIds: string[]): Promise<void>;
  powerAction(machineIds: string[], action: 'shutdown' | 'restart'): Promise<void>;
  sendMessage(machineIds: string[], message: string): Promise<void>;
}
