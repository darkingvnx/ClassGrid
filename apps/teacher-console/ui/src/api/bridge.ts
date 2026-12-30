import type {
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

export type Unsubscribe = () => void;

export interface IClassGridBridge {
  // --- Bootstrap & State ---
  getInitialStudents(): Promise<StudentNode[]>;
  getMonitors(): Promise<MonitorInfo[]>;
  getLicenseStatus(): Promise<LicenseStatus>;
  getTelemetry(): Promise<LanTelemetrySnapshot>;
  getPolicyPresets(): Promise<PolicyPreset[]>;
  getNetworkAdapters(): Promise<NetworkAdapterItem[]>;
  getAttendance(): Promise<AttendanceRecord[]>;
  getActivePoll(): Promise<QuickPollState | null>;
  getChatHistory(channelId: string): Promise<ChatMessageItem[]>;
  getOfflineUpdateInfo(): Promise<OfflineUpdateInfo>;

  // --- Viewport Virtualization (chỉ chụp các ô đang hiển thị) ---
  subscribeThumbnails(machineIds: string[]): Promise<void>;

  // --- Broadcast 1-to-80, Student Exhibit (F1), Audio/Mute (F2), Recording (F4) ---
  startBroadcast(config: BroadcastConfig): Promise<void>;
  stopBroadcast(): Promise<void>;
  startStudentExhibit(machineId: string, includeAudio: boolean): Promise<void>;
  stopStudentExhibit(): Promise<void>;
  setAudioMute(machineIds: string[], muted: boolean): Promise<void>;
  toggleRecording(active: boolean): Promise<void>;

  // --- Control & Lock ---
  setLockState(machineIds: string[], locked: boolean, failSafeSec?: number): Promise<void>;
  openRemoteControl(machineId: string): Promise<void>;
  sendCtrlAltDel(machineId: string): Promise<void>;
  clearHandRaise(machineIds: string[]): Promise<void>;

  // --- Blocking, Exam Mode & Presets (F10, C4, C5) ---
  applyAppPolicy(machineIds: string[], policy: AppBlockPolicy): Promise<void>;
  applyWebPolicy(machineIds: string[], policy: WebBlockPolicy): Promise<void>;
  setExamMode(machineIds: string[], enabled: boolean): Promise<void>;
  applyPolicyPreset(machineIds: string[], presetId: string): Promise<void>;
  setExamHardware(machineIds: string[], blockUsbStorage: boolean, clearClipboard: boolean): Promise<void>;

  // --- Classroom Engagement (F5 Attendance, F6 Groups, F7 Chat, F9 Quick Poll) ---
  startAttendanceSession(title: string, mandatory: boolean): Promise<AttendanceRecord[]>;
  splitEvenOddExamGroups(): Promise<{ oddIds: string[]; evenIds: string[] }>;
  launchQuickPoll(question: string, options: string[]): Promise<QuickPollState>;
  sendChatMessage(channelId: string, text: string): Promise<ChatMessageItem>;

  // --- File Distribute / Collect (P2P K=4 & 4-6 slot Collect) ---
  distributeFile(machineIds: string[], localPath: string, targetDir: string): Promise<FileTransferJob>;
  collectFiles(machineIds: string[], sourceDir: string, extensions: string[], saveRoot: string): Promise<FileTransferJob>;

  // --- System Tasks, Multi-NIC (C2), Diagnostics (F15) & Signed Auto-Update (F14) ---
  wakeOnLan(machineIds: string[]): Promise<void>;
  powerAction(machineIds: string[], action: 'shutdown' | 'restart' | 'logoff', force: boolean): Promise<void>;
  sendMessage(machineIds: string[], message: string): Promise<void>;
  launchRemote(machineIds: string[], target: string, mode: 'interactive' | 'silent_system'): Promise<void>;
  selectNetworkAdapter(adapterId: string): Promise<NetworkAdapterItem[]>;
  runLanDiagnostics(): Promise<LanDiagnosticResult>;
  pushSignedOfflineUpdate(machineIds: string[]): Promise<FileTransferJob>;

  // --- Native Desktop Window Controls & Commercial DPAPI Setup ---
  windowMinimize(): Promise<void>;
  windowToggleMaximize(): Promise<boolean>;
  windowClose(): Promise<void>;
  windowStartDragging(): Promise<void>;
  saveCommercialSetup(payload: {
    classroomId: string;
    classroomPassphrase: string;
    uninstallPassword: string;
    licenseToken: string;
  }): Promise<LicenseStatus>;
  getLocalHwid(): Promise<{ activationCode: string; requestCode: string; hostname: string }>;
  exportStudentDeployPackage(): Promise<{
    folderPath: string;
    configPath: string;
    teacherIp: string;
    classroomId: string;
  }>;

  // --- Real-time Event Streams (khớp Tauri listen()) ---
  onStudentsUpdated(cb: (students: StudentNode[]) => void): Unsubscribe;
  onThumbnailFrame(cb: (frame: ThumbnailFrameEvent) => void): Unsubscribe;
  onTelemetryTick(cb: (snapshot: LanTelemetrySnapshot) => void): Unsubscribe;
  onTransferProgress(cb: (job: FileTransferJob) => void): Unsubscribe;
  onSecurityAlert(cb: (machineId: string, log: BlockedEventLog) => void): Unsubscribe;
  onPollUpdated(cb: (poll: QuickPollState) => void): Unsubscribe;
}
