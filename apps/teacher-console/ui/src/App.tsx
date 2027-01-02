import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BarChart3,
  CheckCircle2,
  Circle,
  ClipboardCheck,
  Copy,
  ExternalLink,
  FolderDown,
  FolderOutput,
  Grid2x2,
  Hand,
  KeyRound,
  Languages,
  LayoutGrid,
  Lock,
  Map,
  MessageSquare,
  Minus,
  Monitor,
  Moon,
  PanelLeft,
  Play,
  Power,
  Radio,
  RotateCw,
  Search,
  Send,
  Settings,
  Shield,
  ShieldAlert,
  SlidersHorizontal,
  Sparkles,
  Square,
  Sun,
  Unlock,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  X,
} from 'lucide-react';
import {
  demoClassGridApi,
  isTauriDesktopRuntime,
  nativeTauriApi,
  type IClassGridBridge,
} from './api';
import type {
  AttendanceRecord,
  BroadcastConfig,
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
} from './api/types';
import { I18N_MESSAGES, type Locale } from './i18n';
import { CommandPalette } from './components/CommandPalette';
import { ContextMenu, type ContextMenuState } from './components/ContextMenu';
import { FirstRunSetupModal } from './components/FirstRunSetupModal';
import { InspectorDrawer } from './components/InspectorDrawer';
import {
  AttendanceModal,
  BroadcastConfigModal,
  QuickInputModal,
  QuickPollModal,
  RemoteControlModal,
  SafeConfirmModal,
  type ConfirmDialogState,
} from './components/SafeModals';
import { ThumbnailWall, type GridLayoutMode } from './components/ThumbnailWall';
import {
  DiagnosticsWorkspace,
  FilesWorkspace,
  PolicyWorkspace,
  SettingsWorkspace,
} from './components/Workspaces';

type WorkspaceTab = 'grid' | 'policy' | 'files' | 'diag' | 'settings';
type QuickFilter = 'all' | 'online' | 'locked' | 'hand' | 'alerts' | 'relay' | 'offline';

interface ToastItem {
  id: number;
  text: string;
  tone: 'info' | 'success' | 'warning' | 'danger';
}

/**
 * ClassGrid Teacher Console — Commercial EduClean Pro Production UI.
 *
 * - Native Windows 11 frameless window buttons (Minimize, Maximize/Restore, Close, Drag)
 *   always invoke `nativeTauriApi` directly.
 * - Supports seamless switching between Live LAN Mode (real Rust `TeacherController`)
 *   and 80-PC Simulation Demo Mode for instant evaluation on any single Windows PC.
 */
export const App: React.FC = () => {
  const isNativeDesktop = isTauriDesktopRuntime();
  const [demoMode, setDemoMode] = useState<boolean>(!isNativeDesktop);
  const classGridApi: IClassGridBridge = useMemo(
    () => (demoMode || !nativeTauriApi ? demoClassGridApi : nativeTauriApi),
    [demoMode]
  );

  const [theme, setTheme] = useState<'dark' | 'light'>('light');
  const [locale, setLocale] = useState<Locale>('vi');
  const [isMaximized, setIsMaximized] = useState(false);
  const t = I18N_MESSAGES[locale];

  // Core data from bridge (zero scattered mock data)
  const [students, setStudents] = useState<StudentNode[]>([]);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [license, setLicense] = useState<LicenseStatus | null>(null);
  const [telemetry, setTelemetry] = useState<LanTelemetrySnapshot>({
    onlineCount: 0,
    totalCount: 80,
    activeMode: 'idle',
    relayFanoutK: 5,
    nicTxMbps: 0.0,
    nicRxMbps: 0.0,
    avgRttMs: 0,
    fecRecoveredPackets: 0,
    activeRelays: 0,
    abrTierLabel: 'Standby',
    exhibitSourceId: null,
    isRecording: false,
    audioBroadcastActive: false,
  });
  const [presets, setPresets] = useState<PolicyPreset[]>([]);
  const [adapters, setAdapters] = useState<NetworkAdapterItem[]>([]);
  const [attendance, setAttendance] = useState<AttendanceRecord[]>([]);
  const [activePoll, setActivePoll] = useState<QuickPollState | null>(null);
  const [updateInfo, setUpdateInfo] = useState<OfflineUpdateInfo | null>(null);
  const [diagnostic, setDiagnostic] = useState<LanDiagnosticResult | null>(null);
  const [transferJobs, setTransferJobs] = useState<FileTransferJob[]>([]);

  // Workspace, selection & layout UI state
  const [workspace, setWorkspace] = useState<WorkspaceTab>('grid');
  const [sidebarExpanded, setSidebarExpanded] = useState<boolean>(true);
  const [filter, setFilter] = useState<QuickFilter>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [columns, setColumns] = useState<number>(6);
  const [layoutMode, setLayoutMode] = useState<GridLayoutMode>('grid');
  const [showExamGroups, setShowExamGroups] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [inspectedId, setInspectedId] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  const [broadcastConfig, setBroadcastConfig] = useState<BroadcastConfig>({
    monitorId: 'mon-1',
    transport: 'auto',
    sharpTextMode: true,
    lockStudentInput: false,
    fullScreenOnStudent: true,
    maxBitrateMbps: 5.0,
    includeAudio: false,
  });

  // Modals, Palette, Context Menu, Setup Wizard & Toasts
  const [setupOpen, setSetupOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [broadcastModalOpen, setBroadcastModalOpen] = useState(false);
  const [attendanceOpen, setAttendanceOpen] = useState(false);
  const [pollOpen, setPollOpen] = useState(false);
  const [quickInput, setQuickInput] = useState<{ mode: 'launch' | 'message'; ids: string[] } | null>(null);
  const [remoteTarget, setRemoteTarget] = useState<StudentNode | null>(null);
  const [confirmDialog, setConfirmDialog] = useState<ConfirmDialogState | null>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [localHwid, setLocalHwid] = useState<string>('');

  const pushToast = useCallback((text: string, tone: ToastItem['tone'] = 'info') => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev.slice(-2), { id, text, tone }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 3800);
  }, []);

  // Safe async executor catching all backend/IPC errors cleanly into a visible Danger toast
  const runAction = useCallback(
    async <T,>(fn: () => Promise<T>, successMsg?: string, tone: ToastItem['tone'] = 'success'): Promise<T | undefined> => {
      try {
        const res = await fn();
        if (successMsg) pushToast(successMsg, tone);
        return res;
      } catch (err) {
        const msg = typeof err === 'string' ? err : err instanceof Error ? err.message : 'Thao tác thất bại';
        pushToast(msg, 'danger');
        return undefined;
      }
    },
    [pushToast]
  );

  // Load local Teacher PC HWID once for 1-click Copy inside Activation Modal
  useEffect(() => {
    const targetApi = nativeTauriApi ?? classGridApi;
    targetApi
      .getLocalHwid()
      .then((info) => setLocalHwid(info.activationCode))
      .catch(() => {});
  }, [classGridApi]);

  const handleExportStudentDeploy = useCallback(async () => {
    const targetApi = nativeTauriApi ?? classGridApi;
    const res = await targetApi.exportStudentDeployPackage();
    pushToast(`Đã xuất file cấu hình tại ${res.folderPath} (chỉ cần đặt cạnh MSI & nhấp đúp cài!)`, 'success');
  }, [classGridApi, pushToast]);

  // Native Windows 11 frameless window handlers (ALWAYS target nativeTauriApi)
  const handleWindowMinimize = useCallback(() => {
    nativeTauriApi?.windowMinimize().catch(() => {});
  }, []);

  const handleWindowToggleMaximize = useCallback(() => {
    nativeTauriApi
      ?.windowToggleMaximize()
      .then((max) => setIsMaximized(max))
      .catch(() => {});
  }, []);

  const handleWindowClose = useCallback(() => {
    nativeTauriApi?.windowClose().catch(() => {});
  }, []);

  const handleTitlebarMouseDown = useCallback((e: React.MouseEvent) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button, input, select, a, [data-no-drag]')) return;
    nativeTauriApi?.windowStartDragging().catch(() => {});
  }, []);

  // Bootstrap & subscribe whenever bridge switches (Live LAN <-> Demo 80 PCs)
  useEffect(() => {
    let active = true;
    setSelectedIds(new Set());
    setInspectedId(null);

    Promise.all([
      classGridApi.getInitialStudents().catch(() => []),
      classGridApi.getMonitors().catch(() => []),
      classGridApi.getLicenseStatus().catch(() => null),
      classGridApi.getTelemetry().catch(() => null),
      classGridApi.getPolicyPresets().catch(() => []),
      classGridApi.getNetworkAdapters().catch(() => []),
      classGridApi.getAttendance().catch(() => []),
      classGridApi.getActivePoll().catch(() => null),
      classGridApi.getOfflineUpdateInfo().catch(() => null),
    ]).then(([st, mons, lic, tel, pre, nics, att, poll, upd]) => {
      if (!active) return;
      setStudents(st);
      setMonitors(mons);
      setLicense(lic);
      if (tel) setTelemetry(tel);
      setPresets(pre);
      setAdapters(nics);
      setAttendance(att);
      setActivePoll(poll);
      setUpdateInfo(upd);
    });

    const unsubStudents = classGridApi.onStudentsUpdated((next) => {
      if (active) setStudents(next);
    });
    const unsubTelemetry = classGridApi.onTelemetryTick((snap) => {
      if (active) {
        setTelemetry(snap);
        setTick((v) => v + 1);
      }
    });
    const unsubTransfer = classGridApi.onTransferProgress((job) => {
      if (!active) return;
      setTransferJobs((prev) =>
        prev.some((j) => j.jobId === job.jobId) ? prev.map((j) => (j.jobId === job.jobId ? job : j)) : [job, ...prev]
      );
    });
    const unsubPoll = classGridApi.onPollUpdated((poll) => {
      if (active) setActivePoll(poll);
    });

    return () => {
      active = false;
      unsubStudents();
      unsubTelemetry();
      unsubTransfer();
      unsubPoll();
    };
  }, [classGridApi]);

  const counts = useMemo(() => {
    let online = 0;
    let locked = 0;
    let hand = 0;
    let alerts = 0;
    let relay = 0;
    let offline = 0;
    let exam = 0;
    let muted = 0;
    for (const s of students) {
      if (s.state === 'online') online++;
      else offline++;
      if (s.flags.isLocked) locked++;
      if (s.flags.isHandRaised) hand++;
      if (s.recentLogs.length > 0) alerts++;
      if (s.relayRole === 'relay_l1' || s.relayRole === 'relay_l2') relay++;
      if (s.flags.isExamMode) exam++;
      if (s.flags.isAudioMuted) muted++;
    }
    return { online, locked, hand, alerts, relay, offline, exam, muted };
  }, [students]);

  const filteredStudents = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return students.filter((s) => {
      if (filter === 'online' && s.state !== 'online') return false;
      if (filter === 'offline' && s.state !== 'offline') return false;
      if (filter === 'locked' && !s.flags.isLocked) return false;
      if (filter === 'hand' && !s.flags.isHandRaised) return false;
      if (filter === 'alerts' && s.recentLogs.length === 0) return false;
      if (filter === 'relay' && s.relayRole !== 'relay_l1' && s.relayRole !== 'relay_l2') return false;
      if (q) {
        return (
          s.hostname.toLowerCase().includes(q) ||
          s.studentName.toLowerCase().includes(q) ||
          s.ip.includes(q) ||
          s.activeWindowTitle.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [students, filter, searchQuery]);

  const scopedOnlineStudents = useMemo(() => {
    if (selectedIds.size > 0) {
      return students.filter((s) => selectedIds.has(s.machineId) && s.state === 'online');
    }
    return students.filter((s) => s.state === 'online');
  }, [students, selectedIds]);

  const scopeAnyLocked = useMemo(
    () => scopedOnlineStudents.some((s) => s.flags.isLocked),
    [scopedOnlineStudents]
  );
  const scopeAnyNetBlocked = useMemo(
    () => scopedOnlineStudents.some((s) => s.flags.isInternetBlocked),
    [scopedOnlineStudents]
  );
  const scopeAnyMuted = useMemo(
    () => scopedOnlineStudents.some((s) => s.flags.isAudioMuted),
    [scopedOnlineStudents]
  );
  const scopeAnyExam = useMemo(
    () => scopedOnlineStudents.some((s) => s.flags.isExamMode),
    [scopedOnlineStudents]
  );

  const inspectedStudent = useMemo(
    () => (inspectedId ? students.find((s) => s.machineId === inspectedId) ?? null : null),
    [students, inspectedId]
  );

  const isBroadcasting = telemetry.activeMode !== 'idle' && !telemetry.exhibitSourceId;
  const isExhibiting = Boolean(telemetry.exhibitSourceId);
  const exhibitStudent = useMemo(
    () => (telemetry.exhibitSourceId ? students.find((s) => s.machineId === telemetry.exhibitSourceId) ?? null : null),
    [students, telemetry.exhibitSourceId]
  );

  const primaryLanIp = useMemo(
    () => adapters.find((a) => a.selected)?.ipv4 ?? adapters[0]?.ipv4 ?? '192.168.1.10',
    [adapters]
  );

  const getTargetIds = useCallback(() => Array.from(selectedIds), [selectedIds]);
  const getTargetCount = useCallback(
    () => (selectedIds.size > 0 ? selectedIds.size : counts.online),
    [selectedIds.size, counts.online]
  );

  const handleToggleBroadcast = useCallback(async () => {
    if (isBroadcasting || isExhibiting) {
      await runAction(() => classGridApi.stopBroadcast(), 'Đã dừng trình chiếu màn hình', 'info');
    } else {
      await runAction(
        () => classGridApi.startBroadcast(broadcastConfig),
        `Đang trình chiếu 1→${counts.online} máy (${
          broadcastConfig.transport === 'force_relay_tree' ? 'Relay Tree K=5' : 'Multicast + FEC'
        })`,
        'success'
      );
    }
  }, [isBroadcasting, isExhibiting, broadcastConfig, counts.online, classGridApi, runAction]);

  const handleToggleLockTarget = useCallback(
    async (ids: string[], locked: boolean) => {
      const affected = ids.length > 0 ? ids.length : counts.online;
      await runAction(
        () => classGridApi.setLockState(ids, locked, 300),
        locked ? `Đã khóa màn hình ${affected} máy` : `Đã mở khóa ${affected} máy`,
        locked ? 'danger' : 'success'
      );
    },
    [counts.online, classGridApi, runAction]
  );

  const handleToggleNetTarget = useCallback(
    async (ids: string[], blocked: boolean) => {
      const affected = ids.length > 0 ? ids.length : counts.online;
      await runAction(
        () =>
          classGridApi.applyWebPolicy(ids, {
            blockAllInternet: blocked,
            mode: 'blacklist',
            domains: [],
            allowedUrlPaths: [],
          }),
        blocked
          ? `Đã chặn Internet (giữ nguyên LAN) trên ${affected} máy`
          : `Đã mở lại Internet trên ${affected} máy`,
        blocked ? 'warning' : 'success'
      );
    },
    [counts.online, classGridApi, runAction]
  );

  const handleExamModeConfirm = useCallback(() => {
    const ids = getTargetIds();
    const affected = getTargetCount();
    if (scopeAnyExam) {
      void runAction(
        () => classGridApi.setExamMode(ids, false),
        `Đã tắt Chế độ Thi cử trên ${affected} máy`,
        'success'
      );
      return;
    }
    setConfirmDialog({
      title: 'Kích hoạt Chế độ Thi cử?',
      description:
        'Hệ thống sẽ đồng thời cắt Internet ngoài LAN (WFP), chặn ứng dụng không thuộc Whitelist (ETW), khóa USB Storage (F10) và xóa sạch Clipboard.',
      affectedCount: affected,
      confirmLabel: `Bật Chế độ Thi (${affected} máy)`,
      tone: 'warning',
      onConfirm: () => {
        void runAction(
          () => classGridApi.setExamMode(ids, true),
          `Đã bật Chế độ Thi cử cho ${affected} máy`,
          'warning'
        );
      },
    });
  }, [scopeAnyExam, getTargetIds, getTargetCount, classGridApi, runAction]);

  const handlePowerConfirm = useCallback(
    (ids: string[], action: 'shutdown' | 'restart') => {
      const affected = ids.length > 0 ? ids.length : counts.online;
      setConfirmDialog({
        title: action === 'shutdown' ? 'Xác nhận Tắt máy hàng loạt?' : 'Xác nhận Khởi động lại?',
        description:
          action === 'shutdown'
            ? 'Toàn bộ máy học sinh trong phạm vi chọn sẽ tắt nguồn ngay lập tức. Hãy đảm bảo học sinh đã lưu bài.'
            : 'Các máy học sinh trong phạm vi chọn sẽ khởi động lại (Windows Restart).',
        affectedCount: affected,
        confirmLabel: action === 'shutdown' ? `Tắt ${affected} máy` : `Khởi động lại ${affected} máy`,
        tone: 'danger',
        onConfirm: () => {
          void runAction(
            () => classGridApi.powerAction(ids, action, false),
            action === 'shutdown'
              ? `Đã gửi lệnh tắt máy tới ${affected} máy`
              : `Đã gửi lệnh khởi động lại tới ${affected} máy`,
            'danger'
          );
        },
      });
    },
    [counts.online, classGridApi, runAction]
  );

  // Desktop keyboard shortcuts (Ctrl+K, Ctrl+A, Esc, F5, Ctrl+L)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      const inInput = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((v) => !v);
        return;
      }
      if (e.key === 'Escape') {
        if (setupOpen) setSetupOpen(false);
        else if (paletteOpen) setPaletteOpen(false);
        else if (contextMenu) setContextMenu(null);
        else if (confirmDialog) setConfirmDialog(null);
        else if (remoteTarget) setRemoteTarget(null);
        else if (broadcastModalOpen) setBroadcastModalOpen(false);
        else if (attendanceOpen) setAttendanceOpen(false);
        else if (pollOpen) setPollOpen(false);
        else if (quickInput) setQuickInput(null);
        else if (inspectedId) setInspectedId(null);
        else if (selectedIds.size > 0) setSelectedIds(new Set());
        return;
      }
      if (inInput) return;

      if (e.key === 'F5') {
        e.preventDefault();
        void handleToggleBroadcast();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && workspace === 'grid') {
        e.preventDefault();
        setSelectedIds(new Set(filteredStudents.map((s) => s.machineId)));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        void handleToggleLockTarget(getTargetIds(), !scopeAnyLocked);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    setupOpen,
    paletteOpen,
    contextMenu,
    confirmDialog,
    remoteTarget,
    broadcastModalOpen,
    attendanceOpen,
    pollOpen,
    quickInput,
    inspectedId,
    selectedIds,
    workspace,
    filteredStudents,
    scopeAnyLocked,
    getTargetIds,
    handleToggleBroadcast,
    handleToggleLockTarget,
  ]);

  const navItems: { id: WorkspaceTab; label: string; icon: React.ReactNode; badge?: number }[] = [
    { id: 'grid', label: t.navGrid, icon: <LayoutGrid size={16} strokeWidth={1.75} /> },
    { id: 'policy', label: t.navPolicy, icon: <Shield size={16} strokeWidth={1.75} />, badge: counts.exam > 0 ? counts.exam : undefined },
    {
      id: 'files',
      label: t.navFiles,
      icon: <FolderDown size={16} strokeWidth={1.75} />,
      badge: transferJobs.filter((j) => j.state === 'running').length || undefined,
    },
    { id: 'diag', label: t.navDiag, icon: <Activity size={16} strokeWidth={1.75} />, badge: counts.alerts || undefined },
    { id: 'settings', label: t.navSettings, icon: <Settings size={16} strokeWidth={1.75} /> },
  ];

  const filterPills: { id: QuickFilter; label: string; count: number; accent?: string }[] = [
    { id: 'all', label: t.filterAll, count: students.length },
    { id: 'online', label: t.filterOnline, count: counts.online, accent: 'var(--success)' },
    { id: 'locked', label: t.filterLocked, count: counts.locked, accent: 'var(--danger)' },
    { id: 'hand', label: t.filterHand, count: counts.hand, accent: 'var(--warning)' },
    { id: 'alerts', label: t.filterAlerts, count: counts.alerts, accent: 'var(--danger)' },
    { id: 'relay', label: t.filterRelay, count: counts.relay, accent: 'var(--accent)' },
  ];

  const isSeatLimitReached = Boolean(license && license.valid && telemetry.onlineCount >= license.maxSeats);
  const installCmd = `msiexec /i ClassGridStudent_1.0.0_x64.msi TEACHER_IP="${primaryLanIp}:49200" CLASSROOM_ID="${license?.classroomId ?? 'LAB-01'}" /qn`;

  return (
    <div
      data-theme={theme}
      className="cg-shell h-screen w-screen overflow-hidden select-none flex flex-col"
    >
      {/* ====================================================================
       * 1. NATIVE WINDOWS 11 TITLEBAR (Real Drag + Working Min/Max/Close!)
       * ==================================================================== */}
      <header
        onMouseDown={handleTitlebarMouseDown}
        onDoubleClick={(e) => {
          if ((e.target as HTMLElement).closest('button, input, select, a, [data-no-drag]')) return;
          handleWindowToggleMaximize();
        }}
        className="h-10 shrink-0 pl-3 pr-1 flex items-center justify-between gap-2 border-b"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
      >
        {/* Left: Brand + ClassroomID + Scope Indicator */}
        <div className="flex items-center gap-2 min-w-0">
          <div className="flex items-center gap-1.5 shrink-0">
            <div className="w-5 h-5 rounded-[5px] bg-[#2563eb] flex items-center justify-center text-white">
              <Grid2x2 size={13} strokeWidth={2.2} />
            </div>
            <span className="text-[13px] font-semibold tracking-[-0.01em]">{t.appName}</span>
            <span
              className="px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono border"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              {license?.classroomId ?? 'LAB-01'}
            </span>
          </div>

          <div className="w-px h-4" style={{ backgroundColor: 'var(--border-subtle)' }} />

          {selectedIds.size > 0 ? (
            <div
              data-no-drag="true"
              className="h-6 px-2 rounded-[5px] text-[11.5px] font-medium inline-flex items-center gap-1.5 border"
              style={{
                backgroundColor: 'var(--accent-soft)',
                borderColor: 'var(--accent)',
                color: 'var(--accent)',
              }}
            >
              <span>
                Phạm vi: <strong className="font-mono cg-tabular">{selectedIds.size} máy đang chọn</strong>
              </span>
              <button
                type="button"
                onClick={() => setSelectedIds(new Set())}
                className="hover:opacity-75"
                title="Quay lại phạm vi toàn lớp (Esc)"
              >
                <X size={12} strokeWidth={2} />
              </button>
            </div>
          ) : (
            <div
              className="h-6 px-2 rounded-[5px] text-[11.5px] font-medium inline-flex items-center gap-1.5 border"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              <span>
                Phạm vi: <strong className="font-mono cg-tabular text-[var(--text-primary)]">Toàn lớp ({counts.online} máy)</strong>
              </span>
            </div>
          )}

          {isNativeDesktop && (
            <button
              type="button"
              onClick={() => {
                setDemoMode((v) => !v);
                pushToast(
                  !demoMode ? 'Đã bật Chế độ Demo 80 máy để trải nghiệm giao diện' : 'Đã quay lại Chế độ Phòng máy LAN thật',
                  'info'
                );
              }}
              className={demoMode ? 'cg-btn cg-btn-warning-soft h-6 px-2 text-[11px]' : 'cg-btn h-6 px-2 text-[11px]'}
              title="Chuyển nhanh giữa Phòng máy LAN thật và Giả lập 80 máy"
            >
              <Play size={11} strokeWidth={2} />
              <span>{demoMode ? 'Đang chạy Demo 80 máy' : 'Chạy Demo 80 máy'}</span>
            </button>
          )}
        </div>

        {/* Center: Command Palette (Ctrl+K) */}
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="hidden md:flex items-center justify-between gap-2 h-7 w-[250px] lg:w-[300px] px-2.5 rounded-[6px] border text-[12px] cg-motion-fast hover:border-[var(--border-strong)]"
          style={{
            backgroundColor: 'var(--bg-base)',
            borderColor: 'var(--border-subtle)',
            color: 'var(--text-muted)',
          }}
        >
          <span className="flex items-center gap-1.5 truncate">
            <Search size={13} strokeWidth={1.75} />
            <span className="truncate">{t.searchPlaceholder}</span>
          </span>
          <kbd
            className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-mono border shrink-0"
            style={{
              backgroundColor: 'var(--bg-surface)',
              borderColor: 'var(--border-subtle)',
              color: 'var(--text-secondary)',
            }}
          >
            Ctrl+K
          </kbd>
        </button>

        {/* Right: Primary Controls + REAL WORKING Windows 11 Minimize/Maximize/Close Buttons */}
        <div className="flex items-center gap-1.5 shrink-0">
          <div className="flex items-center">
            <button
              type="button"
              onClick={() => void handleToggleBroadcast()}
              className={
                isBroadcasting || isExhibiting
                  ? 'cg-btn cg-btn-danger rounded-r-none border-r-0'
                  : 'cg-btn cg-btn-primary rounded-r-none border-r-0'
              }
              title="F5"
            >
              <Radio size={14} strokeWidth={1.75} className={isBroadcasting || isExhibiting ? 'cg-pulse-live' : ''} />
              <span>
                {isExhibiting
                  ? `${t.stopExhibit} (${exhibitStudent?.hostname ?? ''})`
                  : isBroadcasting
                    ? t.broadcastStop
                    : t.broadcast}
              </span>
            </button>
            <button
              type="button"
              onClick={() => setBroadcastModalOpen(true)}
              className={
                isBroadcasting || isExhibiting
                  ? 'cg-btn cg-btn-danger rounded-l-none px-1.5'
                  : 'cg-btn cg-btn-primary rounded-l-none px-1.5'
              }
              title="Cấu hình Trình chiếu (Monitor / Mode / Audio / PiP)"
            >
              <SlidersHorizontal size={12} strokeWidth={2} />
            </button>
          </div>

          <button
            type="button"
            onClick={handleExamModeConfirm}
            className={scopeAnyExam ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
          >
            <ShieldAlert size={14} strokeWidth={1.75} />
            <span className="hidden lg:inline">{t.examMode}</span>
          </button>

          <button
            type="button"
            className="cg-btn cg-btn-ghost w-7 px-0"
            onClick={() => setSetupOpen(true)}
            title="Thiết lập Bảo mật DPAPI & Bản quyền Offline"
          >
            <KeyRound size={14} strokeWidth={1.75} />
          </button>

          <button
            type="button"
            className="cg-btn cg-btn-ghost w-7 px-0"
            onClick={() => setLocale((l) => (l === 'vi' ? 'en' : 'vi'))}
            title="Chuyển ngôn ngữ VI / EN"
          >
            <Languages size={14} strokeWidth={1.75} />
          </button>

          <button
            type="button"
            className="cg-btn cg-btn-ghost w-7 px-0"
            onClick={() => setTheme((m) => (m === 'dark' ? 'light' : 'dark'))}
            title="Chuyển Light / Dark Mode"
          >
            {theme === 'dark' ? <Sun size={14} strokeWidth={1.75} /> : <Moon size={14} strokeWidth={1.75} />}
          </button>

          {/* REAL Windows 11 Minimize / Maximize / Close Buttons */}
          <div className="flex items-center ml-1 pl-1.5 border-l gap-0.5" style={{ borderColor: 'var(--border-subtle)' }}>
            <button
              type="button"
              onClick={handleWindowMinimize}
              title="Thu nhỏ"
              aria-label="Minimize"
              className="w-8 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cg-motion-fast"
            >
              <Minus size={14} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              onClick={handleWindowToggleMaximize}
              title={isMaximized ? 'Khôi phục cửa sổ' : 'Phóng to'}
              aria-label="Maximize"
              className="w-8 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cg-motion-fast"
            >
              {isMaximized ? <Copy size={12} strokeWidth={1.75} /> : <Square size={11} strokeWidth={1.75} />}
            </button>
            <button
              type="button"
              onClick={handleWindowClose}
              title="Đóng ứng dụng"
              aria-label="Close"
              className="w-8 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[#ef4444] hover:text-white cg-motion-fast"
            >
              <X size={14} strokeWidth={1.75} />
            </button>
          </div>
        </div>
      </header>

      {/* Unactivated License Banner (Live LAN mode only) */}
      {isNativeDesktop && !demoMode && license && !license.valid && (
        <div
          className="h-8 px-3 shrink-0 flex items-center justify-between text-[12px] border-b"
          style={{ backgroundColor: 'var(--warning-soft)', borderColor: 'rgba(245,158,11,0.35)', color: 'var(--warning)' }}
        >
          <span className="flex items-center gap-1.5 font-medium truncate">
            <AlertTriangle size={13} strokeWidth={2} className="shrink-0" />
            <span>
              Máy giáo viên chưa kích hoạt bản quyền Offline (.cglic) — Hãy nhập Key để mở cổng LAN 49200 hoặc bật Demo 80 máy để trải nghiệm.
            </span>
          </span>
          <div className="flex items-center gap-2 shrink-0">
            <button type="button" className="cg-btn h-6 px-2 text-[11px]" onClick={() => setDemoMode(true)}>
              Bật Demo 80 máy
            </button>
            <button type="button" className="cg-btn cg-btn-primary h-6 px-2 text-[11px]" onClick={() => setSetupOpen(true)}>
              Kích hoạt ngay
            </button>
          </div>
        </div>
      )}

      {/* Seat-Limit Warning Banner */}
      {isSeatLimitReached && (
        <div
          className="h-7 px-3 shrink-0 flex items-center justify-between text-[11.5px] border-b"
          style={{ backgroundColor: 'var(--warning-soft)', borderColor: 'rgba(245,158,11,0.3)', color: 'var(--warning)' }}
        >
          <span>
            Đã sử dụng tối đa số ghế bản quyền ({telemetry.onlineCount}/{license?.maxSeats} seats). Máy kết nối vượt giới hạn sẽ bị từ chối bởi cơ chế Dual-Side Ed25519.
          </span>
          <button type="button" className="underline font-medium" onClick={() => setSetupOpen(true)}>
            Nâng cấp Key
          </button>
        </div>
      )}

      {/* ====================================================================
       * 2. BODY: LEFT SIDEBAR + EDUCLEAN PRO WORKSPACE + RIGHT INSPECTOR
       * ==================================================================== */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <nav
          className={`${sidebarExpanded ? 'w-52' : 'w-12'} shrink-0 h-full border-r flex flex-col justify-between py-2 px-1.5 cg-motion-drawer`}
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex flex-col gap-1">
            {navItems.map((item) => {
              const active = workspace === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setWorkspace(item.id)}
                  title={item.label}
                  className={`relative h-8 rounded-[6px] flex items-center ${
                    sidebarExpanded ? 'px-2.5 justify-between' : 'justify-center'
                  } cg-motion-fast`}
                  style={{
                    backgroundColor: active ? 'var(--accent-soft)' : 'transparent',
                    color: active ? 'var(--accent)' : 'var(--text-secondary)',
                  }}
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <span className="shrink-0">{item.icon}</span>
                    {sidebarExpanded && (
                      <span className="text-[12.5px] font-medium truncate">{item.label}</span>
                    )}
                  </span>
                  {item.badge !== undefined && (
                    <span
                      className={`${
                        sidebarExpanded
                          ? 'px-1.5 py-0.5 text-[10px]'
                          : 'absolute top-0.5 right-0.5 w-3.5 h-3.5 text-[9px] flex items-center justify-center'
                      } rounded-[4px] font-mono cg-tabular font-semibold bg-[#ef4444] text-white`}
                    >
                      {item.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => setSidebarExpanded((v) => !v)}
            title={sidebarExpanded ? 'Thu gọn thanh bên' : 'Mở rộng thanh bên'}
            className={`h-8 rounded-[6px] flex items-center ${
              sidebarExpanded ? 'px-2.5 gap-2' : 'justify-center'
            } text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cg-motion-fast`}
          >
            <PanelLeft size={15} strokeWidth={1.75} />
            {sidebarExpanded && <span className="text-[12px]">Thu gọn</span>}
          </button>
        </nav>

        <main className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
          {workspace === 'grid' && (
            <>
              {/* EDUCLEAN PRO 5-GROUP TEACHING RIBBON (Zero-clip responsive at 1366x768) */}
              <div
                className="shrink-0 border-b px-2.5 py-1.5 flex flex-wrap items-stretch gap-x-2 gap-y-1.5"
                style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
              >
                {/* Group 1: Broadcast & Recording */}
                <div className="flex flex-col gap-1 pr-2 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                  <span className="text-[10px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                    {t.grpBroadcast}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      className={isBroadcasting || isExhibiting ? 'cg-btn cg-btn-danger px-2 text-[12px]' : 'cg-btn cg-btn-primary px-2 text-[12px]'}
                      onClick={() => void handleToggleBroadcast()}
                    >
                      <Radio size={13} strokeWidth={1.75} />
                      <span>{isBroadcasting || isExhibiting ? t.broadcastStop : t.broadcast}</span>
                    </button>
                    <button
                      type="button"
                      className={telemetry.isRecording ? 'cg-btn cg-btn-danger-soft px-2 text-[12px]' : 'cg-btn px-2 text-[12px]'}
                      onClick={() => {
                        const next = !telemetry.isRecording;
                        void runAction(
                          () => classGridApi.toggleRecording(next),
                          next ? 'Đang ghi bài giảng .cgrec (Zero-CPU)' : 'Đã lưu tệp .cgrec',
                          'info'
                        );
                      }}
                    >
                      <Circle size={10} strokeWidth={2.5} className={telemetry.isRecording ? 'fill-[#ef4444] text-[#ef4444] cg-pulse-live' : ''} />
                      <span>{telemetry.isRecording ? t.stopRecord : t.record}</span>
                    </button>
                  </div>
                </div>

                {/* Group 2: Classroom Engagement */}
                <div className="flex flex-col gap-1 pr-2 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                  <span className="text-[10px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                    {t.grpMonitor}
                  </span>
                  <div className="flex items-center gap-1">
                    <button type="button" className="cg-btn px-2 text-[12px]" onClick={() => setAttendanceOpen(true)}>
                      <ClipboardCheck size={13} strokeWidth={1.75} />
                      <span>{t.attendance}</span>
                    </button>
                    <button type="button" className="cg-btn px-2 text-[12px]" onClick={() => setPollOpen(true)}>
                      <BarChart3 size={13} strokeWidth={1.75} />
                      <span>{t.quickPoll}</span>
                    </button>
                    <button
                      type="button"
                      className="cg-btn px-2 text-[12px]"
                      onClick={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
                    >
                      <ExternalLink size={13} strokeWidth={1.75} />
                      <span>{t.launchApp}</span>
                    </button>
                  </div>
                </div>

                {/* Group 3: Lock & Block (2-Way Toggles) */}
                <div className="flex flex-col gap-1 pr-2 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                  <span className="text-[10px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                    {t.grpControl}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      className={scopeAnyLocked ? 'cg-btn cg-btn-danger-soft px-2 text-[12px]' : 'cg-btn px-2 text-[12px]'}
                      onClick={() => void handleToggleLockTarget(getTargetIds(), !scopeAnyLocked)}
                    >
                      {scopeAnyLocked ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
                      <span>{scopeAnyLocked ? t.unlock : t.lock}</span>
                    </button>
                    <button
                      type="button"
                      className={scopeAnyNetBlocked ? 'cg-btn cg-btn-warning-soft px-2 text-[12px]' : 'cg-btn px-2 text-[12px]'}
                      onClick={() => void handleToggleNetTarget(getTargetIds(), !scopeAnyNetBlocked)}
                    >
                      {scopeAnyNetBlocked ? <Wifi size={13} strokeWidth={1.75} /> : <WifiOff size={13} strokeWidth={1.75} />}
                      <span>{scopeAnyNetBlocked ? t.unblockNet : t.blockNet}</span>
                    </button>
                    <button
                      type="button"
                      className={scopeAnyMuted ? 'cg-btn cg-btn-warning-soft px-2 text-[12px]' : 'cg-btn px-2 text-[12px]'}
                      onClick={() =>
                        void runAction(
                          () => classGridApi.setAudioMute(getTargetIds(), !scopeAnyMuted),
                          !scopeAnyMuted ? 'Đã tắt tiếng loa' : 'Đã bật lại tiếng loa',
                          'info'
                        )
                      }
                    >
                      {scopeAnyMuted ? <Volume2 size={13} strokeWidth={1.75} /> : <VolumeX size={13} strokeWidth={1.75} />}
                      <span>{scopeAnyMuted ? t.unmuteAudio : t.muteAudio}</span>
                    </button>
                  </div>
                </div>

                {/* Group 4: Files */}
                <div className="flex flex-col gap-1 pr-2 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                  <span className="text-[10px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                    {t.grpFiles}
                  </span>
                  <div className="flex items-center gap-1">
                    <button type="button" className="cg-btn px-2 text-[12px]" onClick={() => setWorkspace('files')}>
                      <Send size={13} strokeWidth={1.75} />
                      <span>{t.distribute}</span>
                    </button>
                    <button type="button" className="cg-btn px-2 text-[12px]" onClick={() => setWorkspace('files')}>
                      <FolderDown size={13} strokeWidth={1.75} />
                      <span>{t.collect}</span>
                    </button>
                    <button
                      type="button"
                      className={showExamGroups ? 'cg-btn cg-btn-primary px-2 text-[12px]' : 'cg-btn px-2 text-[12px]'}
                      onClick={async () => {
                        const res = await runAction(
                          () => classGridApi.splitEvenOddExamGroups(),
                          'Đã phân nhóm Đề A (lẻ) / Đề B (chẵn)',
                          'info'
                        );
                        if (res) setShowExamGroups((v) => !v);
                      }}
                    >
                      <Sparkles size={13} strokeWidth={1.75} />
                      <span>{t.splitExam}</span>
                    </button>
                  </div>
                </div>

                {/* Group 5: System */}
                <div className="flex flex-col gap-1 shrink-0">
                  <span className="text-[10px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                    {t.grpSystem}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      className="cg-btn cg-btn-success-soft px-2 text-[12px]"
                      onClick={() =>
                        void runAction(
                          () => classGridApi.wakeOnLan(getTargetIds()),
                          'Đã gửi Magic Packet Wake-on-LAN',
                          'success'
                        )
                      }
                    >
                      <Power size={13} strokeWidth={1.75} />
                      <span>WoL</span>
                    </button>
                    <button
                      type="button"
                      className="cg-btn cg-btn-danger-soft px-2 text-[12px]"
                      onClick={() => handlePowerConfirm(getTargetIds(), 'restart')}
                      title={t.restart}
                    >
                      <RotateCw size={13} strokeWidth={1.75} />
                    </button>
                    <button
                      type="button"
                      className="cg-btn cg-btn-danger-soft px-2 text-[12px]"
                      onClick={() => handlePowerConfirm(getTargetIds(), 'shutdown')}
                      title={t.shutdown}
                    >
                      <Power size={13} strokeWidth={1.75} />
                      <span>{t.shutdown}</span>
                    </button>
                    <button
                      type="button"
                      className="cg-btn px-2 text-[12px]"
                      onClick={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
                      title={t.sendMessage}
                    >
                      <MessageSquare size={13} strokeWidth={1.75} />
                    </button>
                  </div>
                </div>
              </div>

              {/* Filter + Grid/Room Map + Density Bar (Zero-clip responsive at 1366x768) */}
              <div
                className="min-h-9 shrink-0 px-2.5 py-1 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 border-b"
                style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
              >
                <div className="flex flex-wrap items-center gap-1 shrink-0">
                  {filterPills.map((fp) => {
                    const active = filter === fp.id;
                    return (
                      <button
                        key={fp.id}
                        type="button"
                        onClick={() => setFilter(fp.id)}
                        className="h-6 px-1.5 rounded-[4px] text-[11.5px] font-medium inline-flex items-center gap-1 cg-motion-fast"
                        style={{
                          backgroundColor: active ? 'var(--accent-soft)' : 'transparent',
                          color: active ? 'var(--accent)' : 'var(--text-secondary)',
                          border: active ? '1px solid var(--accent)' : '1px solid transparent',
                        }}
                      >
                        {fp.accent && (
                          <span className="w-1.5 h-1.5 rounded-full" style={{ backgroundColor: fp.accent }} />
                        )}
                        <span>{fp.label}</span>
                        <span className="font-mono text-[10.5px] cg-tabular opacity-75">{fp.count}</span>
                      </button>
                    );
                  })}

                  <div className="hidden 2xl:flex items-center ml-1">
                    <input
                      type="text"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      placeholder="Lọc nhanh..."
                      className="cg-input h-6 w-28 text-[11.5px] select-text"
                    />
                  </div>
                </div>

                <div className="flex items-center gap-1.5 shrink-0">
                  <div
                    className="flex items-center p-0.5 rounded-[5px] border"
                    style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
                  >
                    <button
                      type="button"
                      onClick={() => setLayoutMode('grid')}
                      className="h-5 px-2 rounded-[3px] text-[11px] font-medium inline-flex items-center gap-1"
                      style={{
                        backgroundColor: layoutMode === 'grid' ? 'var(--bg-elevated)' : 'transparent',
                        color: layoutMode === 'grid' ? 'var(--text-primary)' : 'var(--text-secondary)',
                      }}
                    >
                      <LayoutGrid size={11} strokeWidth={1.75} />
                      <span>{t.viewGrid}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setLayoutMode('map')}
                      className="h-5 px-2 rounded-[3px] text-[11px] font-medium inline-flex items-center gap-1"
                      style={{
                        backgroundColor: layoutMode === 'map' ? 'var(--bg-elevated)' : 'transparent',
                        color: layoutMode === 'map' ? 'var(--text-primary)' : 'var(--text-secondary)',
                      }}
                    >
                      <Map size={11} strokeWidth={1.75} />
                      <span>{t.viewMap}</span>
                    </button>
                  </div>

                  {layoutMode === 'grid' && (
                    <div className="flex items-center gap-1">
                      {[
                        { label: '4×3', cols: 4 },
                        { label: '6×4', cols: 6 },
                        { label: '8×5', cols: 8 },
                        { label: '10×8', cols: 10 },
                      ].map((p) => (
                        <button
                          key={p.label}
                          type="button"
                          onClick={() => setColumns(p.cols)}
                          className="h-6 px-1.5 rounded-[4px] text-[11px] font-mono cg-tabular cg-motion-fast"
                          style={{
                            backgroundColor: columns === p.cols ? 'var(--bg-elevated)' : 'transparent',
                            color: columns === p.cols ? 'var(--text-primary)' : 'var(--text-muted)',
                            border: columns === p.cols ? '1px solid var(--border-strong)' : '1px solid transparent',
                          }}
                        >
                          {p.label}
                        </button>
                      ))}
                      <input
                        type="range"
                        min={3}
                        max={10}
                        value={columns}
                        onChange={(e) => setColumns(Number(e.target.value))}
                        className="hidden sm:block w-14 accent-[#2563eb] cursor-pointer"
                        title={`Mật độ: ${columns} cột`}
                      />
                    </div>
                  )}

                  <button
                    type="button"
                    className="cg-btn h-6 px-2 text-[11px]"
                    onClick={() => {
                      if (selectedIds.size === filteredStudents.length && filteredStudents.length > 0) {
                        setSelectedIds(new Set());
                      } else {
                        setSelectedIds(new Set(filteredStudents.map((s) => s.machineId)));
                      }
                    }}
                  >
                    {selectedIds.size === filteredStudents.length && filteredStudents.length > 0
                      ? t.clearSelection
                      : t.selectAll}
                  </button>
                </div>
              </div>

              <ThumbnailWall
                students={filteredStudents}
                telemetry={telemetry}
                selectedIds={selectedIds}
                inspectedId={inspectedId}
                columns={columns}
                layoutMode={layoutMode}
                showExamGroups={showExamGroups}
                fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
                tick={tick}
                t={t}
                emptyState={
                  students.length === 0 ? (
                    <div className="h-full flex items-center justify-center p-6">
                      <div
                        className="w-[540px] max-w-full p-5 rounded-[10px] border flex flex-col gap-3"
                        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-strong)' }}
                      >
                        <div className="flex items-center gap-2.5">
                          <div className="w-9 h-9 rounded-[8px] bg-[#2563eb]/15 text-[#2563eb] flex items-center justify-center shrink-0">
                            <Monitor size={18} strokeWidth={1.75} />
                          </div>
                          <div>
                            <h3 className="text-[14px] font-semibold">
                              Đang chờ máy học sinh kết nối vào phòng {license?.classroomId ?? 'LAB-01'}
                            </h3>
                            <p className="text-[12px] text-[var(--text-secondary)]">
                              Địa chỉ Máy Giáo viên: <span className="font-mono select-text text-[var(--text-primary)]">{primaryLanIp}:49200</span>
                            </p>
                          </div>
                        </div>

                        <div
                          className="p-3 rounded-[6px] border text-[12px] flex flex-col gap-1.5"
                          style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }}
                        >
                          <div className="font-semibold text-[var(--text-primary)]">
                            Cài nhanh Máy Học sinh (0% dòng lệnh):
                          </div>
                          <div>1. Bấm <strong>Thiết lập &amp; Kích hoạt</strong> (nhập Mã phòng, Khóa LAN &amp; file Key <code>.cglic</code>).</div>
                          <div>2. Bấm <strong>Xuất file cấu hình Học sinh</strong> → đặt file <code>classgrid-deploy.cfg</code> cạnh <code>ClassGridStudent_1.0.0_x64.msi</code> và nhấp đúp cài trên máy học sinh!</div>
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                          <div className="flex items-center gap-2">
                            <button
                              type="button"
                              className="cg-btn"
                              onClick={() => void runAction(() => handleExportStudentDeploy())}
                            >
                              <FolderOutput size={13} strokeWidth={1.75} />
                              <span>Xuất file cài Học sinh</span>
                            </button>
                            <button
                              type="button"
                              className="cg-btn cg-btn-ghost text-[11.5px]"
                              title="Dành cho kỹ thuật viên triển khai GPO hàng loạt"
                              onClick={() => {
                                navigator.clipboard?.writeText(installCmd).catch(() => {});
                                pushToast('Đã sao chép lệnh cài MSI (GPO)', 'info');
                              }}
                            >
                              <Copy size={12} strokeWidth={1.75} />
                              <span>Chép lệnh GPO</span>
                            </button>
                          </div>
                          <div className="flex items-center gap-2">
                            <button type="button" className="cg-btn" onClick={() => setDemoMode(true)}>
                              <Play size={13} strokeWidth={1.75} />
                              <span>Bật Demo 80 máy</span>
                            </button>
                            <button type="button" className="cg-btn cg-btn-primary" onClick={() => setSetupOpen(true)}>
                              <KeyRound size={13} strokeWidth={1.75} />
                              <span>Thiết lập & Kích hoạt</span>
                            </button>
                          </div>
                        </div>
                      </div>
                    </div>
                  ) : undefined
                }
                onSelectChange={(next, inspect) => {
                  setSelectedIds(next);
                  if (inspect !== undefined) setInspectedId(inspect);
                }}
                onDoubleClickStudent={(s) => {
                  void runAction(() => classGridApi.openRemoteControl(s.machineId));
                  setRemoteTarget(s);
                }}
                onContextMenuStudent={(e, student) => {
                  const ids = selectedIds.has(student.machineId)
                    ? Array.from(selectedIds)
                    : [student.machineId];
                  if (!selectedIds.has(student.machineId)) {
                    setSelectedIds(new Set([student.machineId]));
                  }
                  setContextMenu({ x: e.clientX, y: e.clientY, targetStudent: student, targetIds: ids });
                }}
                onWakeStudent={(id) =>
                  void runAction(() => classGridApi.wakeOnLan([id]), 'Đã gửi Magic Packet WoL', 'success')
                }
                onBulkLock={(locked) => void handleToggleLockTarget(getTargetIds(), locked)}
                onBulkBlockNet={(blocked) => void handleToggleNetTarget(getTargetIds(), blocked)}
                onBulkMute={(muted) => {
                  const ids = getTargetIds();
                  void runAction(
                    () => classGridApi.setAudioMute(ids, muted),
                    muted ? `Đã tắt tiếng ${ids.length} máy` : `Đã bật tiếng ${ids.length} máy`,
                    'info'
                  );
                }}
                onBulkSendFile={() => setWorkspace('files')}
                onBulkMessage={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
              />
            </>
          )}

          {workspace === 'policy' && (
            <PolicyWorkspace
              presets={presets}
              selectedIds={getTargetIds()}
              onlineCount={counts.online}
              onApplyPreset={(presetId) =>
                void runAction(
                  () => classGridApi.applyPolicyPreset(getTargetIds(), presetId),
                  `Đã áp dụng Preset (${presetId})`,
                  'success'
                )
              }
              onApplyAppPolicy={(policy) =>
                void runAction(
                  () => classGridApi.applyAppPolicy(getTargetIds(), policy),
                  'Đã cập nhật chính sách chặn Ứng dụng (ETW)',
                  'success'
                )
              }
              onApplyWebPolicy={(policy) =>
                void runAction(
                  () => classGridApi.applyWebPolicy(getTargetIds(), policy),
                  'Đã cập nhật luật lọc Web (WFP / DNS)',
                  'success'
                )
              }
              onToggleExamHardware={(usb, clip) =>
                void runAction(
                  () => classGridApi.setExamHardware(getTargetIds(), usb, clip),
                  'Đã khóa USB Storage & xóa sạch Clipboard',
                  'warning'
                )
              }
            />
          )}

          {workspace === 'files' && (
            <FilesWorkspace
              jobs={transferJobs}
              selectedIds={getTargetIds()}
              onlineCount={counts.online}
              onDistribute={async (filePath, dir) => {
                const job = await runAction(() => classGridApi.distributeFile(getTargetIds(), filePath, dir));
                if (job) {
                  setTransferJobs((prev) => [job, ...prev]);
                  pushToast(`Bắt đầu gửi P2P: ${job.title}`, 'info');
                }
              }}
              onDistributeSplitExam={async (examA, examB) => {
                const split = await runAction(() => classGridApi.splitEvenOddExamGroups());
                if (!split) return;
                setShowExamGroups(true);
                const jA = await runAction(() =>
                  classGridApi.distributeFile(split.oddIds, examA, '%USERPROFILE%\\Desktop\\DeThi')
                );
                const jB = await runAction(() =>
                  classGridApi.distributeFile(split.evenIds, examB, '%USERPROFILE%\\Desktop\\DeThi')
                );
                if (jA && jB) {
                  setTransferJobs((prev) => [jB, jA, ...prev]);
                  pushToast(`Đang phát Đề A (${split.oddIds.length} máy lẻ) & Đề B (${split.evenIds.length} máy chẵn)`, 'success');
                }
              }}
              onCollect={async (sourceDir, exts, saveRoot) => {
                const job = await runAction(() =>
                  classGridApi.collectFiles(getTargetIds(), sourceDir, exts, saveRoot)
                );
                if (job) {
                  setTransferJobs((prev) => [job, ...prev]);
                  pushToast(`Đang thu bài (${job.totalMachines} máy, 4 luồng song song)`, 'info');
                }
              }}
            />
          )}

          {workspace === 'diag' && (
            <DiagnosticsWorkspace
              students={students}
              adapters={adapters}
              diagnostic={diagnostic}
              onSelectAdapter={async (id) => {
                const next = await runAction(
                  () => classGridApi.selectNetworkAdapter(id),
                  'Đã chuyển Card mạng phát Multicast (IP_MULTICAST_IF)',
                  'success'
                );
                if (next) setAdapters(next);
              }}
              onRunDiagnostic={async () => {
                const res = await runAction(() => classGridApi.runLanDiagnostics());
                if (res) {
                  setDiagnostic(res);
                  pushToast(`Hoàn tất chẩn đoán: ${res.gigabitCount} GbE, ${res.flakyMachines.length} cáp lỏng`, 'info');
                }
              }}
            />
          )}

          {workspace === 'settings' && (
            <SettingsWorkspace
              license={license}
              updateInfo={updateInfo}
              onPushOfflineUpdate={async () => {
                const job = await runAction(() => classGridApi.pushSignedOfflineUpdate([]));
                if (job) {
                  setTransferJobs((prev) => [job, ...prev]);
                  setWorkspace('files');
                  pushToast('Đang đẩy bản cập nhật MSI ký số Ed25519 qua P2P', 'success');
                }
              }}
            />
          )}
        </main>

        {workspace === 'grid' && inspectedStudent && (
          <InspectorDrawer
            api={classGridApi}
            student={inspectedStudent}
            telemetry={telemetry}
            tick={tick}
            fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
            t={t}
            onClose={() => setInspectedId(null)}
            onRemoteControl={(s) => {
              void runAction(() => classGridApi.openRemoteControl(s.machineId));
              setRemoteTarget(s);
            }}
            onToggleExhibit={async (s) => {
              if (telemetry.exhibitSourceId === s.machineId) {
                await runAction(() => classGridApi.stopStudentExhibit(), `Đã dừng trình chiếu máy ${s.hostname}`, 'info');
              } else {
                await runAction(
                  () => classGridApi.startStudentExhibit(s.machineId, false),
                  `Đang chiếu màn hình ${s.hostname} (${s.studentName}) tới cả lớp`,
                  'success'
                );
              }
            }}
            onToggleLock={(s) => void handleToggleLockTarget([s.machineId], !s.flags.isLocked)}
            onToggleNet={(s) => void handleToggleNetTarget([s.machineId], !s.flags.isInternetBlocked)}
            onToggleUsb={(s) =>
              void runAction(
                () => classGridApi.setExamHardware([s.machineId], !s.flags.isUsbStorageBlocked, false),
                !s.flags.isUsbStorageBlocked ? `Đã khóa USB ${s.hostname}` : `Đã mở USB ${s.hostname}`,
                'info'
              )
            }
            onToggleMute={(s) =>
              void runAction(() => classGridApi.setAudioMute([s.machineId], !s.flags.isAudioMuted))
            }
            onLowerHand={(s) =>
              void runAction(() => classGridApi.clearHandRaise([s.machineId]), `Đã xác nhận hỗ trợ ${s.hostname}`, 'success')
            }
            onOpenLaunch={(s) => setQuickInput({ mode: 'launch', ids: [s.machineId] })}
            onWake={(s) =>
              void runAction(() => classGridApi.wakeOnLan([s.machineId]), `Đã gửi WoL tới ${s.hostname}`, 'success')
            }
          />
        )}
      </div>

      {/* ====================================================================
       * 3. BOTTOM TELEMETRY STATUS BAR (h-7 — 28px, 11px mono tabular-nums)
       * ==================================================================== */}
      <footer
        className="h-7 shrink-0 px-3 flex items-center justify-between gap-4 border-t text-[11px] font-mono cg-tabular"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: 'var(--border-subtle)',
          color: 'var(--text-secondary)',
        }}
      >
        <div className="flex items-center gap-3 min-w-0 truncate">
          <span className="inline-flex items-center gap-1.5 text-[var(--text-primary)]">
            <span className="w-1.5 h-1.5 rounded-full bg-[#10b981]" />
            {t.statusOnline}: {telemetry.onlineCount}/{telemetry.totalCount}
          </span>
          <span className="opacity-30">|</span>
          <span>
            {t.statusMode}:{' '}
            <strong className="text-[var(--text-primary)]">
              {telemetry.activeMode === 'multicast_fec'
                ? 'Multicast + FEC'
                : telemetry.activeMode === 'relay_tree'
                  ? `Relay Tree (K=${telemetry.relayFanoutK})`
                  : 'Standby (Auto)'}
            </strong>
          </span>
          <span className="opacity-30 hidden sm:inline">|</span>
          <span className="hidden sm:inline">
            NIC TX: <strong className="text-[var(--text-primary)]">{telemetry.nicTxMbps} Mbps</strong> • RTT:{' '}
            {telemetry.avgRttMs}ms
          </span>
          <span className="opacity-30 hidden md:inline">|</span>
          <span className="hidden md:inline text-[var(--text-muted)]">
            {demoMode ? 'Demo 80 máy (Giả lập)' : 'Tauri v2 Native (LAN + DPAPI)'}
          </span>
        </div>

        <div className="flex items-center gap-3 shrink-0">
          {counts.hand > 0 && (
            <button
              type="button"
              onClick={() => {
                setWorkspace('grid');
                setFilter('hand');
              }}
              className="inline-flex items-center gap-1 text-[#f59e0b] hover:underline"
            >
              <Hand size={11} strokeWidth={2} />
              <span>{counts.hand} giơ tay</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => setSetupOpen(true)}
            className="text-[var(--text-primary)] hover:underline"
          >
            {t.statusLicense}: {license?.edition ?? 'PRO'} ({license?.activeSeats ?? telemetry.onlineCount}/
            {license?.maxSeats ?? 80} {t.statusSeats})
          </button>
        </div>
      </footer>

      {/* ====================================================================
       * 4. MODALS, PALETTE, CONTEXT MENU & FIRST-RUN SETUP
       * ==================================================================== */}
      <FirstRunSetupModal
        open={setupOpen}
        license={license}
        hwidCode={localHwid}
        onCopyHwid={() => {
          if (!localHwid) return;
          navigator.clipboard?.writeText(localHwid).catch(() => {});
          pushToast('Đã sao chép Mã phần cứng (HWID) máy Giáo viên', 'info');
        }}
        onExportStudentDeploy={handleExportStudentDeploy}
        onSave={async (payload) => {
          const targetApi = nativeTauriApi ?? classGridApi;
          const updated = await targetApi.saveCommercialSetup(payload);
          setLicense(updated);
          if (updated.valid) setDemoMode(false);
          pushToast(`Đã lưu cấu hình phòng ${updated.classroomId} (mã hóa Windows DPAPI)`, 'success');
        }}
        onClose={() => setSetupOpen(false)}
      />

      <CommandPalette
        open={paletteOpen}
        students={students}
        isBroadcasting={isBroadcasting || isExhibiting}
        onClose={() => setPaletteOpen(false)}
        onSelectStudent={(s) => {
          setWorkspace('grid');
          setSelectedIds(new Set([s.machineId]));
          setInspectedId(s.machineId);
        }}
        onToggleBroadcast={() => void handleToggleBroadcast()}
        onLockAll={() => void handleToggleLockTarget(getTargetIds(), true)}
        onUnlockAll={() => void handleToggleLockTarget([], false)}
        onOpenExamConfirm={handleExamModeConfirm}
        onOpenAttendance={() => setAttendanceOpen(true)}
        onOpenPoll={() => setPollOpen(true)}
        onSplitExamGroups={async () => {
          const res = await runAction(() => classGridApi.splitEvenOddExamGroups(), 'Đã chia nhóm Đề A (lẻ) / Đề B (chẵn)', 'success');
          if (res) {
            setShowExamGroups(true);
            setWorkspace('grid');
          }
        }}
        onOpenFiles={() => setWorkspace('files')}
        onOpenLaunch={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
        onMuteAll={() => void runAction(() => classGridApi.setAudioMute([], true), 'Đã tắt tiếng loa toàn phòng máy', 'info')}
        onWakeAll={() => void runAction(() => classGridApi.wakeOnLan([]), 'Đã gửi WoL tới các máy Offline', 'success')}
      />

      <ContextMenu
        menu={contextMenu}
        onClose={() => setContextMenu(null)}
        onRemoteControl={(s) => {
          void runAction(() => classGridApi.openRemoteControl(s.machineId));
          setRemoteTarget(s);
        }}
        onInspect={(s) => setInspectedId(s.machineId)}
        onExhibit={(s) =>
          void runAction(
            () => classGridApi.startStudentExhibit(s.machineId, false),
            `Đang chiếu màn hình ${s.hostname} tới toàn lớp`,
            'success'
          )
        }
        onToggleLock={(ids, locked) => void handleToggleLockTarget(ids, locked)}
        onToggleNet={(ids, blocked) => void handleToggleNetTarget(ids, blocked)}
        onToggleMute={(ids, muted) => void runAction(() => classGridApi.setAudioMute(ids, muted))}
        onSendFile={() => setWorkspace('files')}
        onSendMessage={(ids) => setQuickInput({ mode: 'message', ids })}
        onLaunchApp={(ids) => setQuickInput({ mode: 'launch', ids })}
        onWake={(ids) => void runAction(() => classGridApi.wakeOnLan(ids), `Đã gửi WoL tới ${ids.length} máy`, 'success')}
        onRestart={(ids) => handlePowerConfirm(ids, 'restart')}
        onShutdown={(ids) => handlePowerConfirm(ids, 'shutdown')}
      />

      <BroadcastConfigModal
        open={broadcastModalOpen}
        monitors={monitors}
        config={broadcastConfig}
        isBroadcasting={isBroadcasting}
        onChange={setBroadcastConfig}
        onStart={() => void runAction(() => classGridApi.startBroadcast(broadcastConfig), 'Đã bắt đầu trình chiếu màn hình', 'success')}
        onStop={() => void runAction(() => classGridApi.stopBroadcast(), 'Đã dừng trình chiếu', 'info')}
        onClose={() => setBroadcastModalOpen(false)}
      />

      <AttendanceModal
        open={attendanceOpen}
        records={attendance}
        totalCount={students.length}
        onStartSession={async (title) => {
          const recs = await runAction(() => classGridApi.startAttendanceSession(title, true));
          if (recs) {
            setAttendance(recs);
            pushToast(`Đã mở phiên điểm danh (${recs.length}/${students.length} máy)`, 'success');
          }
        }}
        onClose={() => setAttendanceOpen(false)}
      />

      <QuickPollModal
        open={pollOpen}
        poll={activePoll}
        onLaunch={async (q, opts) => {
          const poll = await runAction(() => classGridApi.launchQuickPoll(q, opts), 'Đã phát câu hỏi khảo sát tới lớp', 'info');
          if (poll) setActivePoll(poll);
        }}
        onClose={() => setPollOpen(false)}
      />

      <QuickInputModal
        mode={quickInput?.mode ?? null}
        targetCount={quickInput && quickInput.ids.length > 0 ? quickInput.ids.length : counts.online}
        onSubmit={async (val, extra) => {
          if (!quickInput) return;
          if (quickInput.mode === 'launch') {
            await runAction(
              () => classGridApi.launchRemote(quickInput.ids, val, extra ?? 'interactive'),
              `Đã mở "${val}" trên ${quickInput.ids.length || counts.online} máy`,
              'success'
            );
          } else {
            await runAction(
              () => classGridApi.sendMessage(quickInput.ids, val),
              `Đã gửi thông báo tới ${quickInput.ids.length || counts.online} máy`,
              'success'
            );
          }
        }}
        onClose={() => setQuickInput(null)}
      />

      <RemoteControlModal
        student={remoteTarget}
        telemetry={telemetry}
        tick={tick}
        onSendCtrlAltDel={(id) =>
          void runAction(
            () => classGridApi.sendCtrlAltDel(id),
            'Đã gửi tổ hợp phím SAS (Ctrl+Alt+Del) qua Service Session 0',
            'info'
          )
        }
        onClose={() => setRemoteTarget(null)}
      />

      <SafeConfirmModal dialog={confirmDialog} onClose={() => setConfirmDialog(null)} />

      {toasts.length > 0 && (
        <div className="fixed top-12 right-3 z-50 flex flex-col gap-1.5 pointer-events-none max-w-[420px]">
          {toasts.map((toast) => (
            <div
              key={toast.id}
              className="px-3 py-2 rounded-[6px] border flex items-center gap-2 text-[12px] font-medium"
              style={{
                backgroundColor: 'var(--bg-elevated)',
                borderColor:
                  toast.tone === 'danger'
                    ? 'var(--danger)'
                    : toast.tone === 'warning'
                      ? 'var(--warning)'
                      : toast.tone === 'success'
                        ? 'var(--success)'
                        : 'var(--border-strong)',
              }}
            >
              {toast.tone === 'danger' || toast.tone === 'warning' ? (
                <AlertTriangle
                  size={13}
                  strokeWidth={1.75}
                  className="shrink-0"
                  style={{ color: toast.tone === 'danger' ? 'var(--danger)' : 'var(--warning)' }}
                />
              ) : (
                <CheckCircle2
                  size={13}
                  strokeWidth={1.75}
                  className="shrink-0"
                  style={{ color: toast.tone === 'success' ? 'var(--success)' : 'var(--accent)' }}
                />
              )}
              <span>{toast.text}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

export default App;
