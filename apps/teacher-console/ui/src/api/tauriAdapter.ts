import type { IClassGridBridge, Unsubscribe } from './bridge';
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

interface TauriInternals {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
}

interface TauriEventApi {
  listen<T>(event: string, cb: (ev: { payload: T }) => void): Promise<() => void>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
    __TAURI__?: {
      core?: TauriInternals;
      event?: TauriEventApi;
    };
  }
}

export function isTauriDesktopRuntime(): boolean {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__ || window.__TAURI__?.core);
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const api = window.__TAURI__?.core ?? window.__TAURI_INTERNALS__;
  if (!api) {
    throw new Error(`Tauri runtime unavailable when calling ${cmd}`);
  }
  return api.invoke<T>(cmd, args);
}

function tauriListen<T>(eventName: string, cb: (payload: T) => void): Unsubscribe {
  const evApi = window.__TAURI__?.event;
  if (!evApi) {
    return () => {};
  }
  let active = true;
  let unlistenFn: (() => void) | null = null;
  evApi
    .listen<T>(eventName, (ev) => {
      if (active) cb(ev.payload);
    })
    .then((fn) => {
      if (!active) fn();
      else unlistenFn = fn;
    })
    .catch(() => {});

  return () => {
    active = false;
    if (unlistenFn) unlistenFn();
  };
}

/**
 * Production Tauri v2 IPC Bridge connecting EduClean Pro directly to
 * `classgrid_teacher::TeacherController` inside `apps/teacher-console/src-tauri`.
 */
export class TauriClassGridAdapter implements IClassGridBridge {
  getInitialStudents = () => tauriInvoke<StudentNode[]>('get_initial_students');
  getMonitors = () => tauriInvoke<MonitorInfo[]>('get_monitors');
  getLicenseStatus = () => tauriInvoke<LicenseStatus>('get_license_status');
  getTelemetry = () => tauriInvoke<LanTelemetrySnapshot>('get_telemetry');
  getPolicyPresets = () => tauriInvoke<PolicyPreset[]>('get_policy_presets');
  getNetworkAdapters = () => tauriInvoke<NetworkAdapterItem[]>('get_network_adapters');
  getAttendance = () => tauriInvoke<AttendanceRecord[]>('get_attendance');
  getActivePoll = () => tauriInvoke<QuickPollState | null>('get_active_poll');
  getChatHistory = (channelId: string) => tauriInvoke<ChatMessageItem[]>('get_chat_history', { channelId });
  getOfflineUpdateInfo = () => tauriInvoke<OfflineUpdateInfo>('get_offline_update_info');

  subscribeThumbnails = (machineIds: string[]) => tauriInvoke<void>('subscribe_thumbnails', { machineIds });

  startBroadcast = (config: BroadcastConfig) => tauriInvoke<void>('start_broadcast', { config });
  stopBroadcast = () => tauriInvoke<void>('stop_broadcast');
  startStudentExhibit = (machineId: string, includeAudio: boolean) =>
    tauriInvoke<void>('start_student_exhibit', { machineId, includeAudio });
  stopStudentExhibit = () => tauriInvoke<void>('stop_student_exhibit');
  setAudioMute = (machineIds: string[], muted: boolean) =>
    tauriInvoke<void>('set_audio_mute', { machineIds, muted });
  toggleRecording = (active: boolean) => tauriInvoke<void>('toggle_recording', { active });

  setLockState = (machineIds: string[], locked: boolean, failSafeSec = 300) =>
    tauriInvoke<void>('set_lock_state', { machineIds, locked, failSafeSec });
  openRemoteControl = (machineId: string) => tauriInvoke<void>('open_remote_control', { machineId });
  sendCtrlAltDel = (machineId: string) => tauriInvoke<void>('send_ctrl_alt_del', { machineId });
  clearHandRaise = (machineIds: string[]) => tauriInvoke<void>('clear_hand_raise', { machineIds });

  applyAppPolicy = (machineIds: string[], policy: AppBlockPolicy) =>
    tauriInvoke<void>('apply_app_policy', { machineIds, policy });
  applyWebPolicy = (machineIds: string[], policy: WebBlockPolicy) =>
    tauriInvoke<void>('apply_web_policy', { machineIds, policy });
  setExamMode = (machineIds: string[], enabled: boolean) =>
    tauriInvoke<void>('set_exam_mode', { machineIds, enabled });
  applyPolicyPreset = (machineIds: string[], presetId: string) =>
    tauriInvoke<void>('apply_policy_preset', { machineIds, presetId });
  setExamHardware = (machineIds: string[], blockUsbStorage: boolean, clearClipboard: boolean) =>
    tauriInvoke<void>('set_exam_hardware', { machineIds, blockUsbStorage, clearClipboard });

  startAttendanceSession = (title: string, mandatory: boolean) =>
    tauriInvoke<AttendanceRecord[]>('start_attendance_session', { title, mandatory });
  splitEvenOddExamGroups = () =>
    tauriInvoke<{ oddIds: string[]; evenIds: string[] }>('split_even_odd_exam_groups');
  launchQuickPoll = (question: string, options: string[]) =>
    tauriInvoke<QuickPollState>('launch_quick_poll', { question, options });
  sendChatMessage = (channelId: string, text: string) =>
    tauriInvoke<ChatMessageItem>('send_chat_message', { channelId, text });

  distributeFile = (machineIds: string[], localPath: string, targetDir: string) =>
    tauriInvoke<FileTransferJob>('distribute_file', { machineIds, localPath, targetDir });
  collectFiles = (machineIds: string[], sourceDir: string, extensions: string[], saveRoot: string) =>
    tauriInvoke<FileTransferJob>('collect_files', { machineIds, sourceDir, extensions, saveRoot });

  wakeOnLan = (machineIds: string[]) => tauriInvoke<void>('wake_on_lan', { machineIds });
  powerAction = (machineIds: string[], action: 'shutdown' | 'restart' | 'logoff', force: boolean) =>
    tauriInvoke<void>('power_action', { machineIds, action, force });
  sendMessage = (machineIds: string[], message: string) =>
    tauriInvoke<void>('send_message', { machineIds, message });
  launchRemote = (machineIds: string[], target: string, mode: 'interactive' | 'silent_system') =>
    tauriInvoke<void>('launch_remote', { machineIds, target, mode });
  selectNetworkAdapter = (adapterId: string) =>
    tauriInvoke<NetworkAdapterItem[]>('select_network_adapter', { adapterId });
  runLanDiagnostics = () => tauriInvoke<LanDiagnosticResult>('run_lan_diagnostics');
  pushSignedOfflineUpdate = (machineIds: string[]) =>
    tauriInvoke<FileTransferJob>('push_signed_offline_update', { machineIds });

  windowMinimize = () => tauriInvoke<void>('window_minimize');
  windowToggleMaximize = () => tauriInvoke<boolean>('window_toggle_maximize');
  windowClose = () => tauriInvoke<void>('window_close');
  windowStartDragging = () => tauriInvoke<void>('window_start_dragging');
  saveCommercialSetup = (payload: {
    classroomId: string;
    classroomPassphrase: string;
    uninstallPassword: string;
    licenseToken: string;
  }) => tauriInvoke<LicenseStatus>('save_commercial_setup', { payload });
  getLocalHwid = () =>
    tauriInvoke<{ activationCode: string; requestCode: string; hostname: string }>('get_local_hwid');
  exportStudentDeployPackage = () =>
    tauriInvoke<{
      folderPath: string;
      configPath: string;
      teacherIp: string;
      classroomId: string;
    }>('export_student_deploy_package');

  onStudentsUpdated = (cb: (s: StudentNode[]) => void) =>
    tauriListen<StudentNode[]>('classgrid://students-updated', cb);
  onThumbnailFrame = (cb: (f: ThumbnailFrameEvent) => void) =>
    tauriListen<ThumbnailFrameEvent>('classgrid://thumbnail-frame', cb);
  onTelemetryTick = (cb: (t: LanTelemetrySnapshot) => void) =>
    tauriListen<LanTelemetrySnapshot>('classgrid://telemetry', cb);
  onTransferProgress = (cb: (j: FileTransferJob) => void) =>
    tauriListen<FileTransferJob>('classgrid://transfer-progress', cb);
  onSecurityAlert = (cb: (id: string, log: BlockedEventLog) => void) =>
    tauriListen<{ machineId: string; log: BlockedEventLog }>('classgrid://security-alert', (p) =>
      cb(p.machineId, p.log)
    );
  onPollUpdated = (cb: (p: QuickPollState) => void) =>
    tauriListen<QuickPollState>('classgrid://poll-updated', cb);
}
