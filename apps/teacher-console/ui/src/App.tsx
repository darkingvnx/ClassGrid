import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BarChart3,
  CheckCircle2,
  Circle,
  ClipboardCheck,
  ExternalLink,
  FolderDown,
  Grid2x2,
  Hand,
  Languages,
  LayoutGrid,
  Lock,
  Map,
  MessageSquare,
  Minus,
  Moon,
  PanelLeft,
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
  WifiOff,
  X,
} from 'lucide-react';
import { classGridApi } from './api/mockAdapter';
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

type ShowcaseVariant = 'A' | 'B' | 'C';
type WorkspaceTab = 'grid' | 'policy' | 'files' | 'diag' | 'settings';
type QuickFilter = 'all' | 'online' | 'locked' | 'hand' | 'alerts' | 'relay' | 'offline';

interface ToastItem {
  id: number;
  text: string;
  tone: 'info' | 'success' | 'warning' | 'danger';
}

export const App: React.FC = () => {
  // Showcase variant + theme + locale
  const [variant, setVariant] = useState<ShowcaseVariant>('A');
  const [theme, setTheme] = useState<'dark' | 'light'>('dark');
  const [locale, setLocale] = useState<Locale>('vi');
  const t = I18N_MESSAGES[locale];

  // Core data fetched strictly from classGridApi
  const [students, setStudents] = useState<StudentNode[]>([]);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [license, setLicense] = useState<LicenseStatus | null>(null);
  const [telemetry, setTelemetry] = useState<LanTelemetrySnapshot>({
    onlineCount: 0,
    totalCount: 80,
    activeMode: 'idle',
    relayFanoutK: 5,
    nicTxMbps: 0.3,
    nicRxMbps: 1.8,
    avgRttMs: 2,
    fecRecoveredPackets: 0,
    activeRelays: 0,
    abrTierLabel: 'Standby',
    exhibitSourceId: null,
    isRecording: false,
    audioBroadcastActive: false,
  });
  const [txHistory, setTxHistory] = useState<number[]>([0.3, 0.4, 0.3, 0.3, 0.4, 0.3, 0.3, 0.4, 0.3, 0.3, 0.4, 0.3]);
  const [presets, setPresets] = useState<PolicyPreset[]>([]);
  const [adapters, setAdapters] = useState<NetworkAdapterItem[]>([]);
  const [attendance, setAttendance] = useState<AttendanceRecord[]>([]);
  const [activePoll, setActivePoll] = useState<QuickPollState | null>(null);
  const [updateInfo, setUpdateInfo] = useState<OfflineUpdateInfo | null>(null);
  const [diagnostic, setDiagnostic] = useState<LanDiagnosticResult | null>(null);
  const [transferJobs, setTransferJobs] = useState<FileTransferJob[]>([]);

  // Workspace, selection & layout UI state
  const [workspace, setWorkspace] = useState<WorkspaceTab>('grid');
  const [sidebarExpanded, setSidebarExpanded] = useState<boolean>(false);
  const [filter, setFilter] = useState<QuickFilter>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [columns, setColumns] = useState<number>(8);
  const [layoutMode, setLayoutMode] = useState<GridLayoutMode>('grid');
  const [showExamGroups, setShowExamGroups] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [inspectedId, setInspectedId] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  // Broadcast config
  const [broadcastConfig, setBroadcastConfig] = useState<BroadcastConfig>({
    monitorId: 'mon-1',
    transport: 'auto',
    sharpTextMode: true,
    lockStudentInput: false,
    fullScreenOnStudent: true,
    maxBitrateMbps: 5.0,
    includeAudio: false,
  });

  // Modals, Palette, Context Menu, Toasts
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [broadcastModalOpen, setBroadcastModalOpen] = useState(false);
  const [attendanceOpen, setAttendanceOpen] = useState(false);
  const [pollOpen, setPollOpen] = useState(false);
  const [quickInput, setQuickInput] = useState<{ mode: 'launch' | 'message'; ids: string[] } | null>(null);
  const [remoteTarget, setRemoteTarget] = useState<StudentNode | null>(null);
  const [confirmDialog, setConfirmDialog] = useState<ConfirmDialogState | null>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const pushToast = useCallback((text: string, tone: ToastItem['tone'] = 'info') => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev.slice(-2), { id, text, tone }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 3200);
  }, []);

  // Bootstrap everything strictly from classGridApi
  useEffect(() => {
    Promise.all([
      classGridApi.getInitialStudents(),
      classGridApi.getMonitors(),
      classGridApi.getLicenseStatus(),
      classGridApi.getTelemetry(),
      classGridApi.getPolicyPresets(),
      classGridApi.getNetworkAdapters(),
      classGridApi.getAttendance(),
      classGridApi.getActivePoll(),
      classGridApi.getOfflineUpdateInfo(),
    ]).then(([st, mons, lic, tel, pre, nics, att, poll, upd]) => {
      setStudents(st);
      setMonitors(mons);
      setLicense(lic);
      setTelemetry(tel);
      setPresets(pre);
      setAdapters(nics);
      setAttendance(att);
      setActivePoll(poll);
      setUpdateInfo(upd);
    });

    const unsubStudents = classGridApi.onStudentsUpdated((next) => setStudents(next));
    const unsubTelemetry = classGridApi.onTelemetryTick((snap) => {
      setTelemetry(snap);
      setTxHistory((prev) => [...prev.slice(-17), snap.nicTxMbps]);
      setTick((v) => v + 1);
    });
    const unsubTransfer = classGridApi.onTransferProgress((job) => {
      setTransferJobs((prev) => {
        const exists = prev.some((j) => j.jobId === job.jobId);
        return exists ? prev.map((j) => (j.jobId === job.jobId ? job : j)) : [job, ...prev];
      });
    });
    const unsubPoll = classGridApi.onPollUpdated((poll) => setActivePoll(poll));

    return () => {
      unsubStudents();
      unsubTelemetry();
      unsubTransfer();
      unsubPoll();
    };
  }, []);

  // Switch Showcase Variant with smart defaults (Variant B defaults to clean Light, A/C default to Dark)
  const handleSwitchVariant = (next: ShowcaseVariant) => {
    setVariant(next);
    if (next === 'B') {
      setTheme('light');
      setSidebarExpanded(true);
      setColumns(6);
    } else if (next === 'A') {
      setTheme('dark');
      setSidebarExpanded(false);
      setColumns(8);
    } else {
      setTheme('dark');
      setSidebarExpanded(false);
      setColumns(10);
    }
  };

  // Derived counters & filtered students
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

  const getTargetIds = useCallback(() => Array.from(selectedIds), [selectedIds]);
  const getTargetCount = useCallback(
    () => (selectedIds.size > 0 ? selectedIds.size : counts.online),
    [selectedIds.size, counts.online]
  );

  // Actions wired to classGridApi
  const handleToggleBroadcast = useCallback(async () => {
    if (isBroadcasting || isExhibiting) {
      await classGridApi.stopBroadcast();
      pushToast('Đã dừng trình chiếu màn hình', 'info');
    } else {
      await classGridApi.startBroadcast(broadcastConfig);
      pushToast(
        `Đang trình chiếu 1→${counts.online} máy (${
          broadcastConfig.transport === 'force_relay_tree' ? 'Relay Tree K=5' : 'Multicast + FEC'
        })`,
        'success'
      );
    }
  }, [isBroadcasting, isExhibiting, broadcastConfig, counts.online, pushToast]);

  const handleToggleLockTarget = useCallback(
    async (ids: string[], locked: boolean) => {
      await classGridApi.setLockState(ids, locked, 300);
      pushToast(
        locked
          ? `Đã khóa màn hình ${ids.length > 0 ? ids.length : counts.online} máy`
          : `Đã mở khóa ${ids.length > 0 ? ids.length : counts.online} máy`,
        locked ? 'danger' : 'success'
      );
    },
    [counts.online, pushToast]
  );

  const handleExamModeConfirm = useCallback(() => {
    const enabling = counts.exam === 0;
    const ids = getTargetIds();
    const affected = getTargetCount();
    if (!enabling) {
      classGridApi.setExamMode(ids, false).then(() => {
        pushToast(`Đã tắt Chế độ Thi cử trên ${affected} máy`, 'success');
      });
      return;
    }
    setConfirmDialog({
      title: 'Kích hoạt Chế độ Thi cử?',
      description:
        'Hệ thống sẽ đồng thời cắt Internet ngoài LAN (WFP), chặn ứng dụng không có trong Whitelist (ETW), khóa USB Storage (F10) và xóa sạch Clipboard.',
      affectedCount: affected,
      confirmLabel: 'Bật Chế độ Thi cử',
      tone: 'warning',
      onConfirm: async () => {
        await classGridApi.setExamMode(ids, true);
        pushToast(`Đã bật Chế độ Thi cử cho ${affected} máy`, 'warning');
      },
    });
  }, [counts.exam, getTargetIds, getTargetCount, pushToast]);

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
        onConfirm: async () => {
          await classGridApi.powerAction(ids, action, false);
          pushToast(
            action === 'shutdown'
              ? `Đã gửi lệnh tắt máy tới ${affected} máy`
              : `Đã gửi lệnh khởi động lại tới ${affected} máy`,
            'danger'
          );
        },
      });
    },
    [counts.online, pushToast]
  );

  // Global Desktop Keyboard Shortcuts (per Section 6 of classgrid-linear-ui.md)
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
        if (paletteOpen) setPaletteOpen(false);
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
        handleToggleBroadcast();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && workspace === 'grid') {
        e.preventDefault();
        setSelectedIds(new Set(filteredStudents.map((s) => s.machineId)));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        const ids = getTargetIds();
        const anyLocked =
          ids.length > 0
            ? students.some((s) => selectedIds.has(s.machineId) && s.flags.isLocked)
            : counts.locked > 0;
        handleToggleLockTarget(ids, !anyLocked);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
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
    students,
    counts.locked,
    getTargetIds,
    handleToggleBroadcast,
    handleToggleLockTarget,
  ]);

  // Mini SVG sparkline points for Variant A Mission Control Telemetry strip
  const sparklinePoints = useMemo(() => {
    const maxVal = Math.max(25, ...txHistory);
    return txHistory
      .map((val, i) => {
        const x = (i / Math.max(1, txHistory.length - 1)) * 78;
        const y = 18 - (val / maxVal) * 16;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  }, [txHistory]);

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

  return (
    <div
      data-theme={theme}
      className="cg-shell h-screen w-screen overflow-hidden select-none flex flex-col"
    >
      {/* ====================================================================
       * 1. TOP TITLEBAR / COMMAND BAR (h-10 — 40px, Tauri drag region + Win11 controls)
       * ==================================================================== */}
      <header
        data-tauri-drag-region="true"
        className="h-10 shrink-0 px-2.5 flex items-center justify-between gap-2 border-b"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: 'var(--border-subtle)',
        }}
      >
        {/* Left: App Brand + Room ID + Showcase Variant Switcher (A / B / C) */}
        <div className="flex items-center gap-2 min-w-0">
          <div className="flex items-center gap-1.5 shrink-0">
            <div className="w-5 h-5 rounded-[5px] bg-[#3b82f6] flex items-center justify-center text-white">
              <Grid2x2 size={13} strokeWidth={2.2} />
            </div>
            <span className="text-[13px] font-semibold tracking-[-0.01em]">{t.appName}</span>
            <span
              className="hidden sm:inline-flex px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono border"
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

          {/* Quick Showcase Variant Switcher (A / B / C) */}
          <div
            className="flex items-center p-0.5 rounded-[6px] border"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
          >
            {(['A', 'B', 'C'] as ShowcaseVariant[]).map((v) => {
              const active = variant === v;
              const label = v === 'A' ? t.variantA : v === 'B' ? t.variantB : t.variantC;
              return (
                <button
                  key={v}
                  type="button"
                  onClick={() => handleSwitchVariant(v)}
                  className="px-2 h-6 rounded-[4px] text-[11.5px] font-medium cg-motion-fast whitespace-nowrap"
                  style={{
                    backgroundColor: active ? 'var(--bg-elevated)' : 'transparent',
                    color: active ? 'var(--text-primary)' : 'var(--text-secondary)',
                    border: active ? '1px solid var(--border-strong)' : '1px solid transparent',
                  }}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>

        {/* Center: Command Palette Trigger (Ctrl+K) */}
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="hidden md:flex items-center justify-between gap-2 h-7 w-[270px] lg:w-[320px] px-2.5 rounded-[6px] border text-[12px] cg-motion-fast hover:border-[var(--border-strong)]"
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

        {/* Right: Primary Broadcast CTA, Exam Mode, Theme/Lang & Win11 Window Controls */}
        <div className="flex items-center gap-1.5 shrink-0">
          {/* Broadcast 1-to-80 Prominent Action */}
          <div className="flex items-center">
            <button
              type="button"
              onClick={handleToggleBroadcast}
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
            className={counts.exam > 0 ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
          >
            <ShieldAlert size={14} strokeWidth={1.75} />
            <span className="hidden lg:inline">{t.examMode}</span>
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

          {/* Windows 11 Native Window Controls Cluster */}
          <div className="hidden sm:flex items-center ml-1 pl-1.5 border-l gap-0.5" style={{ borderColor: 'var(--border-subtle)' }}>
            <span className="w-7 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] cursor-default">
              <Minus size={13} strokeWidth={1.75} />
            </span>
            <span className="w-7 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] cursor-default">
              <Square size={11} strokeWidth={1.75} />
            </span>
            <span className="w-7 h-7 flex items-center justify-center rounded-[4px] text-[var(--text-secondary)] hover:bg-[#ef4444] hover:text-white cursor-default">
              <X size={13} strokeWidth={1.75} />
            </span>
          </div>
        </div>
      </header>

      {/* ====================================================================
       * 2. BODY: LEFT ICON RAIL + MAIN WORKSPACE + COLLAPSIBLE INSPECTOR DRAWER
       * ==================================================================== */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Left Icon Rail (w-12 collapsed / w-52 expanded, 1px border, zero shadow) */}
        <nav
          className={`${sidebarExpanded ? 'w-52' : 'w-12'} shrink-0 h-full border-r flex flex-col justify-between py-2 px-1.5 cg-motion-drawer`}
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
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
                        sidebarExpanded ? 'px-1.5 py-0.5 text-[10px]' : 'absolute top-0.5 right-0.5 w-3.5 h-3.5 text-[9px] flex items-center justify-center'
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

        {/* Main Workspace Container */}
        <main className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
          {workspace === 'grid' && (
            <>
              {/* ============================================================
               * VARIANT-SPECIFIC TOOLBAR ABOVE THE 80-THUMBNAIL WALL
               * ============================================================ */}

              {/* VARIANT A: Mission Control — Dense Telemetry Sparkline + Quick Actions */}
              {variant === 'A' && (
                <div
                  className="shrink-0 border-b px-3 py-1.5 flex flex-wrap items-center justify-between gap-2"
                  style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
                >
                  {/* Live LAN Telemetry Strip */}
                  <div className="flex items-center gap-3 text-[11.5px] font-mono cg-tabular">
                    <div className="flex items-center gap-1.5">
                      <span
                        className={`w-2 h-2 rounded-full ${isBroadcasting || isExhibiting ? 'cg-pulse-live' : ''}`}
                        style={{
                          backgroundColor:
                            telemetry.activeMode === 'idle' ? 'var(--text-muted)' : 'var(--success)',
                        }}
                      />
                      <span className="text-[var(--text-secondary)]">TX</span>
                      <span className="font-semibold text-[var(--text-primary)]">{telemetry.nicTxMbps} Mbps</span>
                      <svg width="78" height="20" className="hidden sm:block">
                        <polyline
                          fill="none"
                          stroke="#3b82f6"
                          strokeWidth="1.5"
                          points={sparklinePoints}
                        />
                      </svg>
                    </div>

                    <div className="h-3.5 w-px" style={{ backgroundColor: 'var(--border-subtle)' }} />
                    <span className="text-[var(--text-secondary)]">
                      ABR: <strong className="text-[var(--text-primary)]">{telemetry.abrTierLabel}</strong>
                    </span>
                    <span className="hidden lg:inline text-[var(--text-secondary)]">
                      FEC Fix: <strong className="text-[#10b981]">{telemetry.fecRecoveredPackets}</strong>
                    </span>
                    {counts.alerts > 0 && (
                      <button
                        type="button"
                        onClick={() => setFilter(filter === 'alerts' ? 'all' : 'alerts')}
                        className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[4px] bg-[#ef4444]/15 text-[#ef4444] font-semibold"
                      >
                        <AlertTriangle size={11} strokeWidth={2} />
                        <span>{counts.alerts} ETW/DNS</span>
                      </button>
                    )}
                  </div>

                  {/* Quick Mission Controls */}
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      className={counts.locked > 0 ? 'cg-btn cg-btn-danger-soft' : 'cg-btn'}
                      onClick={() => handleToggleLockTarget(getTargetIds(), counts.locked === 0)}
                    >
                      {counts.locked > 0 ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
                      <span>{counts.locked > 0 ? t.unlock : t.lock}</span>
                    </button>
                    <button
                      type="button"
                      className={counts.muted > 0 ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
                      onClick={async () => {
                        const next = counts.muted === 0;
                        await classGridApi.setAudioMute(getTargetIds(), next);
                        pushToast(next ? 'Đã tắt tiếng loa toàn lớp' : 'Đã bật lại âm thanh', 'info');
                      }}
                    >
                      {counts.muted > 0 ? <Volume2 size={13} strokeWidth={1.75} /> : <VolumeX size={13} strokeWidth={1.75} />}
                      <span>{counts.muted > 0 ? t.unmuteAudio : t.muteAudio}</span>
                    </button>
                    <button
                      type="button"
                      className={telemetry.isRecording ? 'cg-btn cg-btn-danger-soft' : 'cg-btn'}
                      onClick={async () => {
                        const next = !telemetry.isRecording;
                        await classGridApi.toggleRecording(next);
                        pushToast(next ? 'Đang ghi bài giảng .cgrec (Zero-CPU)' : 'Đã lưu tệp ghi hình .cgrec', 'info');
                      }}
                    >
                      <Circle size={11} strokeWidth={2.5} className={telemetry.isRecording ? 'fill-[#ef4444] text-[#ef4444] cg-pulse-live' : ''} />
                      <span>{telemetry.isRecording ? t.stopRecord : t.record}</span>
                    </button>
                    <button
                      type="button"
                      className={showExamGroups ? 'cg-btn cg-btn-primary' : 'cg-btn'}
                      onClick={async () => {
                        await classGridApi.splitEvenOddExamGroups();
                        setShowExamGroups((v) => !v);
                        pushToast('Đã phân nhóm Đề A (máy lẻ) / Đề B (máy chẵn)', 'info');
                      }}
                    >
                      <Sparkles size={13} strokeWidth={1.75} />
                      <span>{t.splitExam}</span>
                    </button>
                    <button type="button" className="cg-btn" onClick={() => setAttendanceOpen(true)}>
                      <ClipboardCheck size={13} strokeWidth={1.75} />
                      <span>{t.attendance}</span>
                    </button>
                    <button type="button" className="cg-btn" onClick={() => setPollOpen(true)}>
                      <BarChart3 size={13} strokeWidth={1.75} />
                      <span>{t.quickPoll}</span>
                    </button>
                  </div>
                </div>
              )}

              {/* VARIANT B: EduClean Pro — 5-Group Professional Teaching Ribbon */}
              {variant === 'B' && (
                <div
                  className="shrink-0 border-b px-3 py-2 flex items-stretch gap-3 overflow-x-auto cg-scroll"
                  style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
                >
                  {/* Group 1: Broadcast & Recording */}
                  <div className="flex flex-col gap-1 pr-3 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                    <span className="text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                      {t.grpBroadcast}
                    </span>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        className={isBroadcasting ? 'cg-btn cg-btn-danger' : 'cg-btn cg-btn-primary'}
                        onClick={handleToggleBroadcast}
                      >
                        <Radio size={13} strokeWidth={1.75} />
                        <span>{isBroadcasting ? t.broadcastStop : t.broadcast}</span>
                      </button>
                      <button
                        type="button"
                        className={telemetry.isRecording ? 'cg-btn cg-btn-danger-soft' : 'cg-btn'}
                        onClick={() => classGridApi.toggleRecording(!telemetry.isRecording)}
                      >
                        <Circle size={10} strokeWidth={2.5} className={telemetry.isRecording ? 'fill-[#ef4444] text-[#ef4444]' : ''} />
                        <span>{t.record}</span>
                      </button>
                    </div>
                  </div>

                  {/* Group 2: Classroom Engagement */}
                  <div className="flex flex-col gap-1 pr-3 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                    <span className="text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                      {t.grpMonitor}
                    </span>
                    <div className="flex items-center gap-1">
                      <button type="button" className="cg-btn" onClick={() => setAttendanceOpen(true)}>
                        <ClipboardCheck size={13} strokeWidth={1.75} />
                        <span>{t.attendance}</span>
                      </button>
                      <button type="button" className="cg-btn" onClick={() => setPollOpen(true)}>
                        <BarChart3 size={13} strokeWidth={1.75} />
                        <span>{t.quickPoll}</span>
                      </button>
                      <button
                        type="button"
                        className="cg-btn"
                        onClick={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
                      >
                        <ExternalLink size={13} strokeWidth={1.75} />
                        <span>{t.launchApp}</span>
                      </button>
                    </div>
                  </div>

                  {/* Group 3: Lock & Block */}
                  <div className="flex flex-col gap-1 pr-3 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                    <span className="text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                      {t.grpControl}
                    </span>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        className={counts.locked > 0 ? 'cg-btn cg-btn-danger-soft' : 'cg-btn'}
                        onClick={() => handleToggleLockTarget(getTargetIds(), counts.locked === 0)}
                      >
                        {counts.locked > 0 ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
                        <span>{counts.locked > 0 ? t.unlock : t.lock}</span>
                      </button>
                      <button
                        type="button"
                        className="cg-btn cg-btn-warning-soft"
                        onClick={async () => {
                          await classGridApi.applyWebPolicy(getTargetIds(), {
                            blockAllInternet: true,
                            mode: 'blacklist',
                            domains: [],
                            allowedUrlPaths: [],
                          });
                          pushToast(`Đã chặn Internet (giữ LAN) trên ${getTargetCount()} máy`, 'warning');
                        }}
                      >
                        <WifiOff size={13} strokeWidth={1.75} />
                        <span>{t.blockNet}</span>
                      </button>
                      <button
                        type="button"
                        className="cg-btn"
                        onClick={async () => {
                          await classGridApi.setAudioMute(getTargetIds(), counts.muted === 0);
                          pushToast(counts.muted === 0 ? 'Đã tắt tiếng toàn phòng' : 'Đã mở tiếng', 'info');
                        }}
                      >
                        <VolumeX size={13} strokeWidth={1.75} />
                        <span>{t.muteAudio}</span>
                      </button>
                    </div>
                  </div>

                  {/* Group 4: Files */}
                  <div className="flex flex-col gap-1 pr-3 border-r shrink-0" style={{ borderColor: 'var(--border-subtle)' }}>
                    <span className="text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                      {t.grpFiles}
                    </span>
                    <div className="flex items-center gap-1">
                      <button type="button" className="cg-btn" onClick={() => setWorkspace('files')}>
                        <Send size={13} strokeWidth={1.75} />
                        <span>{t.distribute}</span>
                      </button>
                      <button type="button" className="cg-btn" onClick={() => setWorkspace('files')}>
                        <FolderDown size={13} strokeWidth={1.75} />
                        <span>{t.collect}</span>
                      </button>
                      <button
                        type="button"
                        className={showExamGroups ? 'cg-btn cg-btn-primary' : 'cg-btn'}
                        onClick={async () => {
                          await classGridApi.splitEvenOddExamGroups();
                          setShowExamGroups((v) => !v);
                        }}
                      >
                        <Sparkles size={13} strokeWidth={1.75} />
                        <span>{t.splitExam}</span>
                      </button>
                    </div>
                  </div>

                  {/* Group 5: System */}
                  <div className="flex flex-col gap-1 shrink-0">
                    <span className="text-[10.5px] font-medium uppercase tracking-wide text-[var(--text-muted)]">
                      {t.grpSystem}
                    </span>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        className="cg-btn cg-btn-success-soft"
                        onClick={async () => {
                          await classGridApi.wakeOnLan([]);
                          pushToast('Đã gửi Magic Packet Wake-on-LAN tới các máy Offline', 'success');
                        }}
                      >
                        <Power size={13} strokeWidth={1.75} />
                        <span>WoL</span>
                      </button>
                      <button
                        type="button"
                        className="cg-btn cg-btn-danger-soft"
                        onClick={() => handlePowerConfirm(getTargetIds(), 'restart')}
                        title={t.restart}
                      >
                        <RotateCw size={13} strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="cg-btn cg-btn-danger-soft"
                        onClick={() => handlePowerConfirm(getTargetIds(), 'shutdown')}
                        title={t.shutdown}
                      >
                        <Power size={13} strokeWidth={1.75} />
                        <span>{t.shutdown}</span>
                      </button>
                      <button
                        type="button"
                        className="cg-btn"
                        onClick={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
                      >
                        <MessageSquare size={13} strokeWidth={1.75} />
                      </button>
                    </div>
                  </div>
                </div>
              )}

              {/* Compact Unified Filter + Density + Map Bar (All variants; in Variant C this is the ONLY bar above the grid!) */}
              <div
                className="h-9 shrink-0 px-3 flex items-center justify-between gap-2 border-b overflow-x-auto cg-scroll"
                style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
              >
                {/* Left: Filter pills + Search (compact in C) */}
                <div className="flex items-center gap-1 shrink-0">
                  {filterPills.map((fp) => {
                    const active = filter === fp.id;
                    return (
                      <button
                        key={fp.id}
                        type="button"
                        onClick={() => setFilter(fp.id)}
                        className="h-6 px-2 rounded-[4px] text-[11.5px] font-medium inline-flex items-center gap-1.5 cg-motion-fast"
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

                  <div className="hidden xl:flex items-center ml-1.5">
                    <input
                      type="text"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      placeholder="Lọc nhanh..."
                      className="cg-input h-6 w-36 text-[11.5px] select-text"
                    />
                  </div>
                </div>

                {/* Right: View switcher (Grid vs F8 Room Map) + Density Presets + Zoom Slider + Select All */}
                <div className="flex items-center gap-2 shrink-0">
                  {/* Grid vs Room Map F8 */}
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

                  {/* Density Presets (4x3, 6x4, 8x5, 10x8) & Zoom Slider */}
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
                        className="hidden sm:block w-16 accent-[#3b82f6] cursor-pointer"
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

              {/* Main 80-Thumbnail Wall */}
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
                onSelectChange={(next, inspect) => {
                  setSelectedIds(next);
                  if (inspect !== undefined) setInspectedId(inspect);
                }}
                onDoubleClickStudent={(s) => {
                  classGridApi.openRemoteControl(s.machineId);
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
                onWakeStudent={async (id) => {
                  await classGridApi.wakeOnLan([id]);
                  pushToast('Đã gửi Magic Packet WoL', 'success');
                }}
                onBulkLock={(locked) => handleToggleLockTarget(getTargetIds(), locked)}
                onBulkBlockNet={async (blocked) => {
                  const ids = getTargetIds();
                  await classGridApi.applyWebPolicy(ids, {
                    blockAllInternet: blocked,
                    mode: 'blacklist',
                    domains: [],
                    allowedUrlPaths: [],
                  });
                  pushToast(
                    blocked ? `Đã chặn Internet ${ids.length} máy` : `Đã mở lại Internet ${ids.length} máy`,
                    blocked ? 'warning' : 'success'
                  );
                }}
                onBulkMute={async (muted) => {
                  const ids = getTargetIds();
                  await classGridApi.setAudioMute(ids, muted);
                  pushToast(muted ? `Đã tắt tiếng ${ids.length} máy` : `Đã bật tiếng ${ids.length} máy`, 'info');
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
              onApplyPreset={async (presetId) => {
                await classGridApi.applyPolicyPreset(getTargetIds(), presetId);
                pushToast(`Đã áp dụng Preset chính sách (${presetId})`, 'success');
              }}
              onApplyAppPolicy={async (policy) => {
                await classGridApi.applyAppPolicy(getTargetIds(), policy);
                pushToast('Đã cập nhật chính sách chặn Ứng dụng (ETW)', 'success');
              }}
              onApplyWebPolicy={async (policy) => {
                await classGridApi.applyWebPolicy(getTargetIds(), policy);
                pushToast('Đã cập nhật luật lọc Web (WFP / DNS)', 'success');
              }}
              onToggleExamHardware={async (usb, clip) => {
                await classGridApi.setExamHardware(getTargetIds(), usb, clip);
                pushToast('Đã khóa USB Storage & xóa sạch Clipboard học sinh', 'warning');
              }}
            />
          )}

          {workspace === 'files' && (
            <FilesWorkspace
              jobs={transferJobs}
              selectedIds={getTargetIds()}
              onlineCount={counts.online}
              onDistribute={async (filePath, dir) => {
                const job = await classGridApi.distributeFile(getTargetIds(), filePath, dir);
                setTransferJobs((prev) => [job, ...prev]);
                pushToast(`Bắt đầu gửi P2P: ${job.title}`, 'info');
              }}
              onDistributeSplitExam={async (examA, examB) => {
                const { oddIds, evenIds } = await classGridApi.splitEvenOddExamGroups();
                setShowExamGroups(true);
                const jA = await classGridApi.distributeFile(oddIds, examA, '%USERPROFILE%\\Desktop\\DeThi');
                const jB = await classGridApi.distributeFile(evenIds, examB, '%USERPROFILE%\\Desktop\\DeThi');
                setTransferJobs((prev) => [jB, jA, ...prev]);
                pushToast(`Đang phát Đề A (${oddIds.length} máy lẻ) & Đề B (${evenIds.length} máy chẵn)`, 'success');
              }}
              onCollect={async (sourceDir, exts, saveRoot) => {
                const job = await classGridApi.collectFiles(getTargetIds(), sourceDir, exts, saveRoot);
                setTransferJobs((prev) => [job, ...prev]);
                pushToast(`Đang thu bài (${job.totalMachines} máy, 4 luồng song song)`, 'info');
              }}
            />
          )}

          {workspace === 'diag' && (
            <DiagnosticsWorkspace
              students={students}
              adapters={adapters}
              diagnostic={diagnostic}
              onSelectAdapter={async (id) => {
                const next = await classGridApi.selectNetworkAdapter(id);
                setAdapters(next);
                pushToast('Đã chuyển Card mạng phát Multicast (IP_MULTICAST_IF)', 'success');
              }}
              onRunDiagnostic={async () => {
                const res = await classGridApi.runLanDiagnostics();
                setDiagnostic(res);
                pushToast(`Hoàn tất chẩn đoán: ${res.gigabitCount} GbE, ${res.flakyMachines.length} cáp lỏng`, 'info');
              }}
            />
          )}

          {workspace === 'settings' && (
            <SettingsWorkspace
              license={license}
              updateInfo={updateInfo}
              onPushOfflineUpdate={async () => {
                const job = await classGridApi.pushSignedOfflineUpdate([]);
                setTransferJobs((prev) => [job, ...prev]);
                setWorkspace('files');
                pushToast('Đang đẩy bản cập nhật MSI đã ký số Ed25519 qua P2P', 'success');
              }}
            />
          )}
        </main>

        {/* Collapsible Right Inspector Drawer (320px, hidden until selecting a PC) */}
        {workspace === 'grid' && inspectedStudent && (
          <InspectorDrawer
            student={inspectedStudent}
            telemetry={telemetry}
            tick={tick}
            fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
            t={t}
            onClose={() => setInspectedId(null)}
            onRemoteControl={(s) => {
              classGridApi.openRemoteControl(s.machineId);
              setRemoteTarget(s);
            }}
            onToggleExhibit={async (s) => {
              if (telemetry.exhibitSourceId === s.machineId) {
                await classGridApi.stopStudentExhibit();
                pushToast(`Đã dừng trình chiếu máy ${s.hostname}`, 'info');
              } else {
                await classGridApi.startStudentExhibit(s.machineId, false);
                pushToast(`Đang chiếu màn hình ${s.hostname} (${s.studentName}) tới cả lớp`, 'success');
              }
            }}
            onToggleLock={(s) => handleToggleLockTarget([s.machineId], !s.flags.isLocked)}
            onToggleNet={async (s) => {
              await classGridApi.applyWebPolicy([s.machineId], {
                blockAllInternet: !s.flags.isInternetBlocked,
                mode: 'blacklist',
                domains: [],
                allowedUrlPaths: [],
              });
              pushToast(
                !s.flags.isInternetBlocked ? `Đã chặn Internet ${s.hostname}` : `Đã mở Internet ${s.hostname}`,
                'info'
              );
            }}
            onToggleUsb={async (s) => {
              await classGridApi.setExamHardware([s.machineId], !s.flags.isUsbStorageBlocked, false);
              pushToast(!s.flags.isUsbStorageBlocked ? `Đã khóa USB ${s.hostname}` : `Đã mở USB ${s.hostname}`, 'info');
            }}
            onToggleMute={async (s) => {
              await classGridApi.setAudioMute([s.machineId], !s.flags.isAudioMuted);
            }}
            onLowerHand={async (s) => {
              await classGridApi.clearHandRaise([s.machineId]);
              pushToast(`Đã xác nhận hỗ trợ ${s.hostname}`, 'success');
            }}
            onOpenLaunch={(s) => setQuickInput({ mode: 'launch', ids: [s.machineId] })}
            onWake={async (s) => {
              await classGridApi.wakeOnLan([s.machineId]);
              pushToast(`Đã gửi WoL tới ${s.hostname}`, 'success');
            }}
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
            NIC TX: <strong className="text-[var(--text-primary)]">{telemetry.nicTxMbps} Mbps</strong> • RX:{' '}
            {telemetry.nicRxMbps} Mbps • RTT: {telemetry.avgRttMs}ms
          </span>

          {telemetry.audioBroadcastActive && (
            <span className="px-1.5 py-0.2 rounded-[4px] bg-[#3b82f6]/15 text-[#3b82f6]">OPUS AUDIO</span>
          )}
          {telemetry.isRecording && (
            <span className="px-1.5 py-0.2 rounded-[4px] bg-[#ef4444]/15 text-[#ef4444] cg-pulse-live">REC .CGREC</span>
          )}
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
          <span className="text-[var(--text-primary)]">
            {t.statusLicense}: {license?.edition ?? 'PRO'} ({license?.activeSeats ?? telemetry.onlineCount}/
            {license?.maxSeats ?? 80} {t.statusSeats})
          </span>
        </div>
      </footer>

      {/* ====================================================================
       * 4. OVERLAYS: COMMAND PALETTE, CONTEXT MENU, MODALS & TOASTS
       * ==================================================================== */}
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
        onToggleBroadcast={handleToggleBroadcast}
        onLockAll={() => handleToggleLockTarget(getTargetIds(), true)}
        onUnlockAll={() => handleToggleLockTarget([], false)}
        onOpenExamConfirm={handleExamModeConfirm}
        onOpenAttendance={() => setAttendanceOpen(true)}
        onOpenPoll={() => setPollOpen(true)}
        onSplitExamGroups={async () => {
          await classGridApi.splitEvenOddExamGroups();
          setShowExamGroups(true);
          setWorkspace('grid');
          pushToast('Đã chia nhóm Đề A (lẻ) / Đề B (chẵn)', 'success');
        }}
        onOpenFiles={() => setWorkspace('files')}
        onOpenLaunch={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
        onMuteAll={async () => {
          await classGridApi.setAudioMute([], true);
          pushToast('Đã tắt tiếng loa toàn phòng máy', 'info');
        }}
        onWakeAll={async () => {
          await classGridApi.wakeOnLan([]);
          pushToast('Đã gửi WoL tới các máy Offline', 'success');
        }}
      />

      <ContextMenu
        menu={contextMenu}
        onClose={() => setContextMenu(null)}
        onRemoteControl={(s) => {
          classGridApi.openRemoteControl(s.machineId);
          setRemoteTarget(s);
        }}
        onInspect={(s) => setInspectedId(s.machineId)}
        onExhibit={async (s) => {
          await classGridApi.startStudentExhibit(s.machineId, false);
          pushToast(`Đang chiếu màn hình ${s.hostname} tới toàn lớp`, 'success');
        }}
        onToggleLock={(ids, locked) => handleToggleLockTarget(ids, locked)}
        onToggleNet={async (ids, blocked) => {
          await classGridApi.applyWebPolicy(ids, {
            blockAllInternet: blocked,
            mode: 'blacklist',
            domains: [],
            allowedUrlPaths: [],
          });
          pushToast(blocked ? `Đã chặn Internet ${ids.length} máy` : `Đã mở Internet ${ids.length} máy`, 'info');
        }}
        onToggleMute={async (ids, muted) => {
          await classGridApi.setAudioMute(ids, muted);
        }}
        onSendFile={() => setWorkspace('files')}
        onSendMessage={(ids) => setQuickInput({ mode: 'message', ids })}
        onLaunchApp={(ids) => setQuickInput({ mode: 'launch', ids })}
        onWake={async (ids) => {
          await classGridApi.wakeOnLan(ids);
          pushToast(`Đã gửi WoL tới ${ids.length} máy`, 'success');
        }}
        onRestart={(ids) => handlePowerConfirm(ids, 'restart')}
        onShutdown={(ids) => handlePowerConfirm(ids, 'shutdown')}
      />

      <BroadcastConfigModal
        open={broadcastModalOpen}
        monitors={monitors}
        config={broadcastConfig}
        isBroadcasting={isBroadcasting}
        onChange={setBroadcastConfig}
        onStart={async () => {
          await classGridApi.startBroadcast(broadcastConfig);
          pushToast('Đã bắt đầu trình chiếu màn hình', 'success');
        }}
        onStop={async () => {
          await classGridApi.stopBroadcast();
          pushToast('Đã dừng trình chiếu', 'info');
        }}
        onClose={() => setBroadcastModalOpen(false)}
      />

      <AttendanceModal
        open={attendanceOpen}
        records={attendance}
        totalCount={students.length}
        onStartSession={async (title) => {
          const recs = await classGridApi.startAttendanceSession(title, true);
          setAttendance(recs);
          pushToast(`Đã mở phiên điểm danh (${recs.length}/${students.length} máy đã ký tên)`, 'success');
        }}
        onClose={() => setAttendanceOpen(false)}
      />

      <QuickPollModal
        open={pollOpen}
        poll={activePoll}
        onLaunch={async (q, opts) => {
          await classGridApi.launchQuickPoll(q, opts);
          pushToast('Đã phát câu hỏi khảo sát tới 76 máy học sinh', 'info');
        }}
        onClose={() => setPollOpen(false)}
      />

      <QuickInputModal
        mode={quickInput?.mode ?? null}
        targetCount={quickInput && quickInput.ids.length > 0 ? quickInput.ids.length : counts.online}
        onSubmit={async (val, extra) => {
          if (!quickInput) return;
          if (quickInput.mode === 'launch') {
            await classGridApi.launchRemote(quickInput.ids, val, extra ?? 'interactive');
            pushToast(`Đã mở "${val}" trên ${quickInput.ids.length || counts.online} máy`, 'success');
          } else {
            await classGridApi.sendMessage(quickInput.ids, val);
            pushToast(`Đã gửi thông báo tới ${quickInput.ids.length || counts.online} máy`, 'success');
          }
        }}
        onClose={() => setQuickInput(null)}
      />

      <RemoteControlModal
        student={remoteTarget}
        telemetry={telemetry}
        tick={tick}
        onSendCtrlAltDel={async (id) => {
          await classGridApi.sendCtrlAltDel(id);
          pushToast('Đã gửi tổ hợp phím SAS (Ctrl+Alt+Del) qua Service Session 0', 'info');
        }}
        onClose={() => setRemoteTarget(null)}
      />

      <SafeConfirmModal dialog={confirmDialog} onClose={() => setConfirmDialog(null)} />

      {/* Crisp Desktop Toast Notifications */}
      {toasts.length > 0 && (
        <div className="fixed top-12 right-3 z-50 flex flex-col gap-1.5 pointer-events-none">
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
              <CheckCircle2
                size={13}
                strokeWidth={1.75}
                style={{
                  color:
                    toast.tone === 'danger'
                      ? 'var(--danger)'
                      : toast.tone === 'warning'
                        ? 'var(--warning)'
                        : toast.tone === 'success'
                          ? 'var(--success)'
                          : 'var(--accent)',
                }}
              />
              <span>{toast.text}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

export default App;
