import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  CheckCircle2,
  Grid2x2,
  Minus,
  Moon,
  Square,
  Sun,
  X,
} from 'lucide-react';
import { classGridApi } from '../api/mockAdapter';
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
} from '../api/types';
import { I18N_MESSAGES } from '../i18n';
import { CommandPalette } from '../components/CommandPalette';
import { ContextMenu, type ContextMenuState } from '../components/ContextMenu';
import { InspectorDrawer } from '../components/InspectorDrawer';
import {
  AttendanceModal,
  BroadcastConfigModal,
  QuickInputModal,
  QuickPollModal,
  RemoteControlModal,
  SafeConfirmModal,
  type ConfirmDialogState,
} from '../components/SafeModals';
import { ClassroomDockView } from './ClassroomDockView';
import { FeatureSheet, type SheetTab } from './FeatureSheet';
import { RosterStageView } from './RosterStageView';
import { ZenCanvasView } from './ZenCanvasView';

type CalmVariant = 'D' | 'E' | 'F';

interface ToastItem {
  id: number;
  text: string;
  tone: 'info' | 'success' | 'warning' | 'danger';
}

export const ShowcaseV3App: React.FC = () => {
  const [variant, setVariant] = useState<CalmVariant>('E');
  const [theme, setTheme] = useState<'dark' | 'light'>('light');
  const t = I18N_MESSAGES.vi;

  // Strictly loaded from classGridApi (zero scattered mock data)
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
  const [presets, setPresets] = useState<PolicyPreset[]>([]);
  const [adapters, setAdapters] = useState<NetworkAdapterItem[]>([]);
  const [attendance, setAttendance] = useState<AttendanceRecord[]>([]);
  const [activePoll, setActivePoll] = useState<QuickPollState | null>(null);
  const [updateInfo, setUpdateInfo] = useState<OfflineUpdateInfo | null>(null);
  const [diagnostic, setDiagnostic] = useState<LanDiagnosticResult | null>(null);
  const [transferJobs, setTransferJobs] = useState<FileTransferJob[]>([]);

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

  // Slide-over Sheet & Modals
  const [sheetTab, setSheetTab] = useState<SheetTab | null>(null);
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
    }, 3000);
  }, []);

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

    const u1 = classGridApi.onStudentsUpdated(setStudents);
    const u2 = classGridApi.onTelemetryTick((snap) => {
      setTelemetry(snap);
      setTick((v) => v + 1);
    });
    const u3 = classGridApi.onTransferProgress((job) => {
      setTransferJobs((prev) =>
        prev.some((j) => j.jobId === job.jobId) ? prev.map((j) => (j.jobId === job.jobId ? job : j)) : [job, ...prev]
      );
    });
    const u4 = classGridApi.onPollUpdated(setActivePoll);
    return () => {
      u1();
      u2();
      u3();
      u4();
    };
  }, []);

  const handleSwitchVariant = (next: CalmVariant) => {
    setVariant(next);
    setInspectedId(null);
    if (next === 'D') setTheme('dark');
    else setTheme('light');
  };

  const onlineCount = useMemo(() => students.filter((s) => s.state === 'online').length, [students]);
  const lockedCount = useMemo(() => students.filter((s) => s.flags.isLocked).length, [students]);
  const examCount = useMemo(() => students.filter((s) => s.flags.isExamMode).length, [students]);
  const mutedCount = useMemo(() => students.filter((s) => s.flags.isAudioMuted).length, [students]);
  const isBroadcasting = telemetry.activeMode !== 'idle' && !telemetry.exhibitSourceId;
  const isExhibiting = Boolean(telemetry.exhibitSourceId);

  const inspectedStudent = useMemo(
    () => (inspectedId ? students.find((s) => s.machineId === inspectedId) ?? null : null),
    [students, inspectedId]
  );

  const getTargetIds = useCallback(() => Array.from(selectedIds), [selectedIds]);
  const getTargetCount = useCallback(
    () => (selectedIds.size > 0 ? selectedIds.size : onlineCount),
    [selectedIds.size, onlineCount]
  );

  const handleToggleBroadcast = useCallback(async () => {
    if (isBroadcasting || isExhibiting) {
      await classGridApi.stopBroadcast();
      pushToast('Đã dừng trình chiếu', 'info');
    } else {
      await classGridApi.startBroadcast(broadcastConfig);
      pushToast(`Đang trình chiếu xuống ${onlineCount} máy`, 'success');
    }
  }, [isBroadcasting, isExhibiting, broadcastConfig, onlineCount, pushToast]);

  const handleLock = useCallback(
    async (ids: string[], locked: boolean) => {
      await classGridApi.setLockState(ids, locked, 300);
      pushToast(locked ? 'Đã khóa màn hình' : 'Đã mở khóa màn hình', locked ? 'danger' : 'success');
    },
    [pushToast]
  );

  const handleToggleExam = useCallback(() => {
    const ids = getTargetIds();
    const affected = getTargetCount();
    if (examCount > 0) {
      classGridApi.setExamMode(ids, false).then(() => pushToast('Đã tắt Chế độ Thi cử', 'success'));
      return;
    }
    setConfirmDialog({
      title: 'Bật Chế độ Thi cử?',
      description: 'Cắt Internet ngoài LAN (WFP), khóa USB Storage (F10), xóa Clipboard và chỉ cho phép ứng dụng thi.',
      affectedCount: affected,
      confirmLabel: 'Bật Chế độ Thi cử',
      tone: 'warning',
      onConfirm: async () => {
        await classGridApi.setExamMode(ids, true);
        pushToast(`Đã bật Chế độ Thi cử (${affected} máy)`, 'warning');
      },
    });
  }, [examCount, getTargetIds, getTargetCount, pushToast]);

  const handlePowerConfirm = useCallback(
    (ids: string[], action: 'shutdown' | 'restart') => {
      const affected = ids.length > 0 ? ids.length : onlineCount;
      setConfirmDialog({
        title: action === 'shutdown' ? 'Xác nhận Tắt máy?' : 'Xác nhận Khởi động lại?',
        description:
          action === 'shutdown'
            ? 'Các máy học sinh trong phạm vi chọn sẽ tắt nguồn ngay.'
            : 'Các máy học sinh trong phạm vi chọn sẽ khởi động lại.',
        affectedCount: affected,
        confirmLabel: action === 'shutdown' ? `Tắt ${affected} máy` : `Khởi động lại ${affected} máy`,
        tone: 'danger',
        onConfirm: async () => {
          await classGridApi.powerAction(ids, action, false);
          pushToast(action === 'shutdown' ? `Đã tắt ${affected} máy` : `Đang khởi động lại ${affected} máy`, 'danger');
        },
      });
    },
    [onlineCount, pushToast]
  );

  // Desktop keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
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
        else if (sheetTab) setSheetTab(null);
        else if (inspectedId) setInspectedId(null);
        else if (selectedIds.size > 0) setSelectedIds(new Set());
        return;
      }
      if (inInput) return;
      if (e.key === 'F5') {
        e.preventDefault();
        handleToggleBroadcast();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        handleLock(getTargetIds(), lockedCount === 0);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [
    paletteOpen,
    contextMenu,
    confirmDialog,
    remoteTarget,
    sheetTab,
    inspectedId,
    selectedIds,
    lockedCount,
    getTargetIds,
    handleToggleBroadcast,
    handleLock,
  ]);

  return (
    <div data-theme={theme} className="cg-shell h-screen w-screen overflow-hidden select-none flex flex-col">
      {/* RAZOR-CLEAN WINDOW TITLEBAR (h-9 — 36px): ONLY Brand + Calm Variant Switcher + Theme + Win11 controls */}
      <div
        data-tauri-drag-region="true"
        className="h-9 shrink-0 px-3 flex items-center justify-between gap-2 border-b"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
      >
        {/* Left: Calm Brand + Simple Online Dot */}
        <div className="flex items-center gap-2">
          <div className="w-4 h-4 rounded-[4px] bg-[#3b82f6] flex items-center justify-center text-white">
            <Grid2x2 size={11} strokeWidth={2.2} />
          </div>
          <span className="text-[12.5px] font-semibold tracking-[-0.01em]">ClassGrid</span>
          <span className="text-[11.5px] font-mono cg-tabular text-[var(--text-secondary)] flex items-center gap-1.5 ml-1">
            <span className="w-1.5 h-1.5 rounded-full bg-[#10b981]" />
            {telemetry.onlineCount}/{telemetry.totalCount}
          </span>
        </div>

        {/* Center: 3 Ultra-Calm Showcase Variants (D / E / F) */}
        <div
          className="flex items-center p-0.5 rounded-[6px] border"
          style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
        >
          {(
            [
              { id: 'E', label: 'E • Danh sách & Sân khấu lớn' },
              { id: 'D', label: 'D • Zen Canvas (Siêu thoáng)' },
              { id: 'F', label: 'F • Classroom Dock (macOS)' },
            ] as const
          ).map((item) => {
            const active = variant === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => handleSwitchVariant(item.id)}
                className="px-2.5 h-6 rounded-[4px] text-[11.5px] font-medium cg-motion-fast whitespace-nowrap"
                style={{
                  backgroundColor: active ? 'var(--bg-surface)' : 'transparent',
                  color: active ? 'var(--text-primary)' : 'var(--text-secondary)',
                  border: active ? '1px solid var(--border-strong)' : '1px solid transparent',
                }}
              >
                {item.label}
              </button>
            );
          })}
        </div>

        {/* Right: Light/Dark + Win11 controls */}
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setTheme((m) => (m === 'dark' ? 'light' : 'dark'))}
            className="cg-btn cg-btn-ghost w-7 h-7 p-0"
            title="Chuyển Sáng / Tối"
          >
            {theme === 'dark' ? <Sun size={13} strokeWidth={1.75} /> : <Moon size={13} strokeWidth={1.75} />}
          </button>
          <div className="hidden sm:flex items-center ml-1 pl-1.5 border-l gap-0.5" style={{ borderColor: 'var(--border-subtle)' }}>
            <span className="w-6 h-6 flex items-center justify-center rounded-[4px] text-[var(--text-muted)]">
              <Minus size={12} />
            </span>
            <span className="w-6 h-6 flex items-center justify-center rounded-[4px] text-[var(--text-muted)]">
              <Square size={10} />
            </span>
            <span className="w-6 h-6 flex items-center justify-center rounded-[4px] text-[var(--text-muted)]">
              <X size={12} />
            </span>
          </div>
        </div>
      </div>

      {/* MAIN AREA + OPTIONAL COLLAPSIBLE INSPECTOR DRAWER (for D & F) */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {variant === 'D' && (
          <ZenCanvasView
            students={students}
            telemetry={telemetry}
            selectedIds={selectedIds}
            inspectedId={inspectedId}
            tick={tick}
            fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
            isBroadcasting={isBroadcasting || isExhibiting}
            isExamActive={examCount > 0}
            anyLocked={lockedCount > 0}
            onSelectChange={(next, inspect) => {
              setSelectedIds(next);
              if (inspect !== undefined) setInspectedId(inspect);
            }}
            onDoubleClickStudent={(s) => {
              classGridApi.openRemoteControl(s.machineId);
              setRemoteTarget(s);
            }}
            onContextMenuStudent={(e, s) => {
              const ids = selectedIds.has(s.machineId) ? Array.from(selectedIds) : [s.machineId];
              setContextMenu({ x: e.clientX, y: e.clientY, targetStudent: s, targetIds: ids });
            }}
            onToggleBroadcast={handleToggleBroadcast}
            onToggleLockAll={() => handleLock(getTargetIds(), lockedCount === 0)}
            onToggleExam={handleToggleExam}
            onOpenPalette={() => setPaletteOpen(true)}
            onOpenSheet={setSheetTab}
            onWakeStudent={async (id) => {
              await classGridApi.wakeOnLan([id]);
              pushToast('Đã bật máy qua Wake-on-LAN', 'success');
            }}
            onBulkLock={(locked) => handleLock(getTargetIds(), locked)}
            onBulkBlockNet={async (blocked) => {
              await classGridApi.applyWebPolicy(getTargetIds(), {
                blockAllInternet: blocked,
                mode: 'blacklist',
                domains: [],
                allowedUrlPaths: [],
              });
              pushToast(blocked ? 'Đã chặn Internet' : 'Đã mở Internet', 'info');
            }}
            onBulkSendFile={() => setSheetTab('files')}
            onBulkMessage={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
          />
        )}

        {variant === 'E' && (
          <RosterStageView
            students={students}
            telemetry={telemetry}
            tick={tick}
            fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
            isBroadcasting={isBroadcasting || isExhibiting}
            isExamActive={examCount > 0}
            anyLocked={lockedCount > 0}
            onToggleBroadcast={handleToggleBroadcast}
            onToggleLockAll={() => handleLock([], lockedCount === 0)}
            onToggleExam={handleToggleExam}
            onOpenSheet={setSheetTab}
            onRemoteControl={(s) => {
              classGridApi.openRemoteControl(s.machineId);
              setRemoteTarget(s);
            }}
            onToggleExhibit={async (s) => {
              if (telemetry.exhibitSourceId === s.machineId) {
                await classGridApi.stopStudentExhibit();
                pushToast('Đã dừng chiếu máy học sinh', 'info');
              } else {
                await classGridApi.startStudentExhibit(s.machineId, false);
                pushToast(`Đang chiếu màn hình ${s.hostname} lên cả lớp`, 'success');
              }
            }}
            onToggleLockOne={(s) => handleLock([s.machineId], !s.flags.isLocked)}
            onToggleNetOne={async (s) => {
              await classGridApi.applyWebPolicy([s.machineId], {
                blockAllInternet: !s.flags.isInternetBlocked,
                mode: 'blacklist',
                domains: [],
                allowedUrlPaths: [],
              });
            }}
            onToggleMuteOne={(s) => classGridApi.setAudioMute([s.machineId], !s.flags.isAudioMuted)}
            onLowerHand={async (s) => {
              await classGridApi.clearHandRaise([s.machineId]);
              pushToast(`Đã hạ tay ${s.hostname}`, 'success');
            }}
            onWakeStudent={async (id) => {
              await classGridApi.wakeOnLan([id]);
              pushToast('Đã bật máy qua Wake-on-LAN', 'success');
            }}
            onContextMenuStudent={(e, s) =>
              setContextMenu({ x: e.clientX, y: e.clientY, targetStudent: s, targetIds: [s.machineId] })
            }
          />
        )}

        {variant === 'F' && (
          <ClassroomDockView
            students={students}
            telemetry={telemetry}
            selectedIds={selectedIds}
            inspectedId={inspectedId}
            tick={tick}
            fullScreenBroadcast={broadcastConfig.fullScreenOnStudent}
            isBroadcasting={isBroadcasting || isExhibiting}
            isExamActive={examCount > 0}
            anyLocked={lockedCount > 0}
            onSelectChange={(next, inspect) => {
              setSelectedIds(next);
              if (inspect !== undefined) setInspectedId(inspect);
            }}
            onDoubleClickStudent={(s) => {
              classGridApi.openRemoteControl(s.machineId);
              setRemoteTarget(s);
            }}
            onContextMenuStudent={(e, s) => {
              const ids = selectedIds.has(s.machineId) ? Array.from(selectedIds) : [s.machineId];
              setContextMenu({ x: e.clientX, y: e.clientY, targetStudent: s, targetIds: ids });
            }}
            onToggleBroadcast={handleToggleBroadcast}
            onOpenBroadcastConfig={() => setBroadcastModalOpen(true)}
            onToggleLockTarget={() => handleLock(getTargetIds(), lockedCount === 0)}
            onToggleNetTarget={async () => {
              await classGridApi.applyWebPolicy(getTargetIds(), {
                blockAllInternet: true,
                mode: 'blacklist',
                domains: [],
                allowedUrlPaths: [],
              });
              pushToast(`Đã chặn Internet (giữ LAN) trên ${getTargetCount()} máy`, 'warning');
            }}
            onToggleExam={handleToggleExam}
            onOpenSheet={setSheetTab}
            onOpenAttendance={() => setAttendanceOpen(true)}
            onOpenPoll={() => setPollOpen(true)}
            onOpenLaunch={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
            onOpenMessage={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
            onSplitExam={async () => {
              await classGridApi.splitEvenOddExamGroups();
              pushToast('Đã chia nhóm Đề A (lẻ) / Đề B (chẵn)', 'success');
            }}
            onToggleMuteAll={async () => {
              await classGridApi.setAudioMute(getTargetIds(), mutedCount === 0);
              pushToast(mutedCount === 0 ? 'Đã tắt tiếng loa' : 'Đã bật lại tiếng', 'info');
            }}
            onWakeAll={async () => {
              await classGridApi.wakeOnLan([]);
              pushToast('Đã bật các máy Offline (WoL)', 'success');
            }}
            onRestart={() => handlePowerConfirm(getTargetIds(), 'restart')}
            onShutdown={() => handlePowerConfirm(getTargetIds(), 'shutdown')}
            onOpenPalette={() => setPaletteOpen(true)}
            onWakeStudent={async (id) => {
              await classGridApi.wakeOnLan([id]);
              pushToast('Đã bật máy (WoL)', 'success');
            }}
          />
        )}

        {/* Collapsible Inspector Drawer (only shown on click in D & F; E has built-in Focus Stage) */}
        {variant !== 'E' && inspectedStudent && (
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
              } else {
                await classGridApi.startStudentExhibit(s.machineId, false);
                pushToast(`Đang chiếu màn hình ${s.hostname} lên lớp`, 'success');
              }
            }}
            onToggleLock={(s) => handleLock([s.machineId], !s.flags.isLocked)}
            onToggleNet={async (s) => {
              await classGridApi.applyWebPolicy([s.machineId], {
                blockAllInternet: !s.flags.isInternetBlocked,
                mode: 'blacklist',
                domains: [],
                allowedUrlPaths: [],
              });
            }}
            onToggleUsb={(s) => classGridApi.setExamHardware([s.machineId], !s.flags.isUsbStorageBlocked, false)}
            onToggleMute={(s) => classGridApi.setAudioMute([s.machineId], !s.flags.isAudioMuted)}
            onLowerHand={async (s) => {
              await classGridApi.clearHandRaise([s.machineId]);
              pushToast(`Đã hạ tay ${s.hostname}`, 'success');
            }}
            onOpenLaunch={(s) => setQuickInput({ mode: 'launch', ids: [s.machineId] })}
            onWake={(s) => classGridApi.wakeOnLan([s.machineId])}
          />
        )}
      </div>

      {/* QUIET FOOTER FOR D & E ONLY (F stays 100% open for the Floating Dock) */}
      {variant !== 'F' && (
        <footer
          className="h-6 shrink-0 px-4 flex items-center justify-between border-t text-[11px] font-mono cg-tabular text-[var(--text-muted)]"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <span>
            Online {telemetry.onlineCount}/{telemetry.totalCount} ·{' '}
            {telemetry.activeMode === 'idle' ? 'Sẵn sàng (LAN Auto)' : `${telemetry.activeMode} · ${telemetry.nicTxMbps} Mbps`}
          </span>
          <button
            type="button"
            onClick={() => setSheetTab('settings')}
            className="hover:text-[var(--text-primary)] cg-motion-fast"
          >
            License {license?.edition ?? 'PRO'} ({license?.activeSeats ?? onlineCount}/{license?.maxSeats ?? 80})
          </button>
        </footer>
      )}

      {/* SLIDE-OVER FEATURE SHEET & SHARED MODALS */}
      <FeatureSheet
        openTab={sheetTab}
        onChangeTab={setSheetTab}
        onClose={() => setSheetTab(null)}
        students={students}
        selectedIds={getTargetIds()}
        onlineCount={onlineCount}
        presets={presets}
        jobs={transferJobs}
        adapters={adapters}
        diagnostic={diagnostic}
        license={license}
        updateInfo={updateInfo}
        onApplyPreset={async (id) => {
          await classGridApi.applyPolicyPreset(getTargetIds(), id);
          pushToast('Đã áp dụng bộ cấu hình nhanh', 'success');
        }}
        onApplyAppPolicy={async (p) => {
          await classGridApi.applyAppPolicy(getTargetIds(), p);
          pushToast('Đã cập nhật chặn Ứng dụng', 'success');
        }}
        onApplyWebPolicy={async (p) => {
          await classGridApi.applyWebPolicy(getTargetIds(), p);
          pushToast('Đã cập nhật chặn Web', 'success');
        }}
        onToggleExamHardware={async (usb, clip) => {
          await classGridApi.setExamHardware(getTargetIds(), usb, clip);
          pushToast('Đã khóa USB & xóa Clipboard', 'warning');
        }}
        onDistribute={async (path, dir) => {
          const job = await classGridApi.distributeFile(getTargetIds(), path, dir);
          setTransferJobs((prev) => [job, ...prev]);
          pushToast(`Đang gửi file: ${job.title}`, 'info');
        }}
        onDistributeSplitExam={async (a, b) => {
          const { oddIds, evenIds } = await classGridApi.splitEvenOddExamGroups();
          const jA = await classGridApi.distributeFile(oddIds, a, '%USERPROFILE%\\Desktop\\DeThi');
          const jB = await classGridApi.distributeFile(evenIds, b, '%USERPROFILE%\\Desktop\\DeThi');
          setTransferJobs((prev) => [jB, jA, ...prev]);
          pushToast(`Đang phát Đề A (${oddIds.length}) & Đề B (${evenIds.length})`, 'success');
        }}
        onCollect={async (src, exts, root) => {
          const job = await classGridApi.collectFiles(getTargetIds(), src, exts, root);
          setTransferJobs((prev) => [job, ...prev]);
          pushToast('Đang thu bài về máy giáo viên', 'info');
        }}
        onSelectAdapter={async (id) => {
          setAdapters(await classGridApi.selectNetworkAdapter(id));
          pushToast('Đã đổi Card mạng LAN', 'success');
        }}
        onRunDiagnostic={async () => {
          const res = await classGridApi.runLanDiagnostics();
          setDiagnostic(res);
          pushToast(`Hoàn tất chẩn đoán: ${res.gigabitCount} GbE`, 'info');
        }}
        onPushOfflineUpdate={async () => {
          const job = await classGridApi.pushSignedOfflineUpdate([]);
          setTransferJobs((prev) => [job, ...prev]);
          setSheetTab('files');
          pushToast('Đang đẩy bản cập nhật ký số Ed25519', 'success');
        }}
        onOpenAttendance={() => setAttendanceOpen(true)}
        onOpenPoll={() => setPollOpen(true)}
        onOpenLaunch={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
        onOpenMessage={() => setQuickInput({ mode: 'message', ids: getTargetIds() })}
      />

      <CommandPalette
        open={paletteOpen}
        students={students}
        isBroadcasting={isBroadcasting || isExhibiting}
        onClose={() => setPaletteOpen(false)}
        onSelectStudent={(s) => {
          setSelectedIds(new Set([s.machineId]));
          setInspectedId(s.machineId);
        }}
        onToggleBroadcast={handleToggleBroadcast}
        onLockAll={() => handleLock(getTargetIds(), true)}
        onUnlockAll={() => handleLock([], false)}
        onOpenExamConfirm={handleToggleExam}
        onOpenAttendance={() => setAttendanceOpen(true)}
        onOpenPoll={() => setPollOpen(true)}
        onSplitExamGroups={async () => {
          await classGridApi.splitEvenOddExamGroups();
          pushToast('Đã chia nhóm Đề A / Đề B', 'success');
        }}
        onOpenFiles={() => setSheetTab('files')}
        onOpenLaunch={() => setQuickInput({ mode: 'launch', ids: getTargetIds() })}
        onMuteAll={() => classGridApi.setAudioMute([], true)}
        onWakeAll={() => classGridApi.wakeOnLan([])}
      />

      <ContextMenu
        menu={contextMenu}
        onClose={() => setContextMenu(null)}
        onRemoteControl={(s) => {
          classGridApi.openRemoteControl(s.machineId);
          setRemoteTarget(s);
        }}
        onInspect={(s) => setInspectedId(s.machineId)}
        onExhibit={(s) => classGridApi.startStudentExhibit(s.machineId, false)}
        onToggleLock={(ids, locked) => handleLock(ids, locked)}
        onToggleNet={(ids, blocked) =>
          classGridApi.applyWebPolicy(ids, { blockAllInternet: blocked, mode: 'blacklist', domains: [], allowedUrlPaths: [] })
        }
        onToggleMute={(ids, muted) => classGridApi.setAudioMute(ids, muted)}
        onSendFile={() => setSheetTab('files')}
        onSendMessage={(ids) => setQuickInput({ mode: 'message', ids })}
        onLaunchApp={(ids) => setQuickInput({ mode: 'launch', ids })}
        onWake={(ids) => classGridApi.wakeOnLan(ids)}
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
          pushToast('Đang trình chiếu màn hình', 'success');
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
          setAttendance(await classGridApi.startAttendanceSession(title, true));
          pushToast('Đã cập nhật danh sách điểm danh', 'success');
        }}
        onClose={() => setAttendanceOpen(false)}
      />

      <QuickPollModal
        open={pollOpen}
        poll={activePoll}
        onLaunch={async (q, opts) => {
          await classGridApi.launchQuickPoll(q, opts);
          pushToast('Đã phát câu hỏi khảo sát', 'info');
        }}
        onClose={() => setPollOpen(false)}
      />

      <QuickInputModal
        mode={quickInput?.mode ?? null}
        targetCount={quickInput && quickInput.ids.length > 0 ? quickInput.ids.length : onlineCount}
        onSubmit={async (val, extra) => {
          if (!quickInput) return;
          if (quickInput.mode === 'launch') {
            await classGridApi.launchRemote(quickInput.ids, val, extra ?? 'interactive');
            pushToast(`Đã mở "${val}"`, 'success');
          } else {
            await classGridApi.sendMessage(quickInput.ids, val);
            pushToast('Đã gửi thông báo tới lớp', 'success');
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
          pushToast('Đã gửi Ctrl+Alt+Del (SAS)', 'info');
        }}
        onClose={() => setRemoteTarget(null)}
      />

      <SafeConfirmModal dialog={confirmDialog} onClose={() => setConfirmDialog(null)} />

      {toasts.length > 0 && (
        <div className="fixed top-11 right-3 z-50 flex flex-col gap-1.5 pointer-events-none">
          {toasts.map((toast) => (
            <div
              key={toast.id}
              className="px-3 py-1.5 rounded-[6px] border flex items-center gap-2 text-[12px] font-medium"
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
              <CheckCircle2 size={13} strokeWidth={1.75} />
              <span>{toast.text}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

export default ShowcaseV3App;
