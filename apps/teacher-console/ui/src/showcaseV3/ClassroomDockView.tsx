import React, { useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BarChart3,
  ClipboardCheck,
  ExternalLink,
  FolderDown,
  Hand,
  Lock,
  MessageSquare,
  MonitorOff,
  Power,
  Radio,
  RotateCw,
  Search,
  Settings,
  Shield,
  ShieldAlert,
  SlidersHorizontal,
  Sparkles,
  Unlock,
  VolumeX,
  WifiOff,
  X,
} from 'lucide-react';
import type { LanTelemetrySnapshot, StudentNode } from '../api/types';
import { ThumbnailCanvas } from '../components/ThumbnailCanvas';
import type { SheetTab } from './FeatureSheet';

interface ClassroomDockViewProps {
  students: StudentNode[];
  telemetry: LanTelemetrySnapshot;
  selectedIds: Set<string>;
  inspectedId: string | null;
  tick: number;
  fullScreenBroadcast: boolean;
  isBroadcasting: boolean;
  isExamActive: boolean;
  anyLocked: boolean;
  onSelectChange: (next: Set<string>, inspect?: string | null) => void;
  onDoubleClickStudent: (s: StudentNode) => void;
  onContextMenuStudent: (e: React.MouseEvent, s: StudentNode) => void;
  onToggleBroadcast: () => void;
  onOpenBroadcastConfig: () => void;
  onToggleLockTarget: () => void;
  onToggleNetTarget: () => void;
  onToggleExam: () => void;
  onOpenSheet: (tab: SheetTab) => void;
  onOpenAttendance: () => void;
  onOpenPoll: () => void;
  onOpenLaunch: () => void;
  onOpenMessage: () => void;
  onSplitExam: () => void;
  onToggleMuteAll: () => void;
  onWakeAll: () => void;
  onRestart: () => void;
  onShutdown: () => void;
  onOpenPalette: () => void;
  onWakeStudent: (id: string) => void;
}

type DockPopover = null | 'classroom' | 'system';

export const ClassroomDockView: React.FC<ClassroomDockViewProps> = ({
  students,
  telemetry,
  selectedIds,
  inspectedId,
  tick,
  fullScreenBroadcast,
  isBroadcasting,
  isExamActive,
  anyLocked,
  onSelectChange,
  onDoubleClickStudent,
  onContextMenuStudent,
  onToggleBroadcast,
  onOpenBroadcastConfig,
  onToggleLockTarget,
  onToggleNetTarget,
  onToggleExam,
  onOpenSheet,
  onOpenAttendance,
  onOpenPoll,
  onOpenLaunch,
  onOpenMessage,
  onSplitExam,
  onToggleMuteAll,
  onWakeAll,
  onRestart,
  onShutdown,
  onOpenPalette,
  onWakeStudent,
}) => {
  const [filter, setFilter] = useState<'all' | 'attention' | 'offline'>('all');
  const [popover, setPopover] = useState<DockPopover>(null);
  const [cols, setCols] = useState<4 | 6 | 8>(6);

  const attentionCount = useMemo(
    () =>
      students.filter(
        (s) => s.state === 'online' && (s.flags.isHandRaised || s.recentLogs.length > 0 || s.flags.isLocked)
      ).length,
    [students]
  );

  const visible = useMemo(() => {
    if (filter === 'attention') {
      return students.filter(
        (s) => s.state === 'online' && (s.flags.isHandRaised || s.recentLogs.length > 0 || s.flags.isLocked)
      );
    }
    if (filter === 'offline') {
      return students.filter((s) => s.state === 'offline');
    }
    return students;
  }, [students, filter]);

  const targetText = selectedIds.size > 0 ? `${selectedIds.size} máy đang chọn` : 'Toàn lớp';

  return (
    <div
      className="relative flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden"
      style={{ backgroundColor: 'var(--bg-base)' }}
      onClick={() => setPopover(null)}
    >
      {/* ULTRA-THIN TOP STRIP — Zero action buttons here; actions live calmly in the bottom Dock */}
      <div className="h-10 shrink-0 px-5 flex items-center justify-between">
        <div className="flex items-center gap-1">
          {(
            [
              { id: 'all', label: `Tất cả (${students.length})` },
              { id: 'attention', label: `Cần chú ý (${attentionCount})` },
              { id: 'offline', label: `Offline (${students.length - telemetry.onlineCount})` },
            ] as const
          ).map((f) => {
            const active = filter === f.id;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFilter(f.id)}
                className="h-6 px-2.5 rounded-[5px] text-[12px] font-medium cg-motion-fast"
                style={{
                  backgroundColor: active ? 'var(--bg-surface)' : 'transparent',
                  color: active ? 'var(--text-primary)' : 'var(--text-secondary)',
                  border: active ? '1px solid var(--border-subtle)' : '1px solid transparent',
                }}
              >
                {f.label}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
          {selectedIds.size > 0 && (
            <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-[5px] bg-[#3b82f6]/15 text-[#3b82f6] font-medium">
              <span>Đang chọn {selectedIds.size} máy</span>
              <button
                type="button"
                onClick={() => onSelectChange(new Set(), null)}
                className="hover:opacity-75"
              >
                <X size={12} />
              </button>
            </span>
          )}
          <div
            className="flex items-center p-0.5 rounded-[5px] border"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            {([4, 6, 8] as const).map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setCols(c)}
                className="h-5 px-2 rounded-[3px] text-[11px] font-mono cg-tabular"
                style={{
                  backgroundColor: cols === c ? 'var(--bg-elevated)' : 'transparent',
                  color: cols === c ? 'var(--text-primary)' : 'var(--text-muted)',
                }}
              >
                {c} cột
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={onOpenPalette}
            className="cg-btn cg-btn-ghost h-7 px-2 text-[12px]"
          >
            <Search size={13} strokeWidth={1.75} />
            <span className="hidden sm:inline">Tìm nhanh</span>
          </button>
        </div>
      </div>

      {/* SPACIOUS APPLE-CLASSROOM STYLE CARD WALL */}
      <div
        className="flex-1 min-h-0 overflow-y-auto cg-scroll px-5 pt-2 pb-24"
        onClick={() => onSelectChange(new Set(), null)}
      >
        <div
          className="grid gap-3.5"
          style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}
        >
          {visible.map((s) => {
            const isSelected = selectedIds.has(s.machineId);
            const isInspected = inspectedId === s.machineId;
            const isOffline = s.state === 'offline';
            const isHand = !isOffline && s.flags.isHandRaised;
            const hasAlert = !isOffline && s.recentLogs.length > 0;

            return (
              <div
                key={s.machineId}
                onClick={(e) => {
                  e.stopPropagation();
                  if (e.ctrlKey || e.metaKey) {
                    const next = new Set(selectedIds);
                    if (next.has(s.machineId)) next.delete(s.machineId);
                    else next.add(s.machineId);
                    onSelectChange(next, s.machineId);
                  } else {
                    onSelectChange(new Set([s.machineId]), s.machineId);
                  }
                }}
                onDoubleClick={(e) => {
                  e.stopPropagation();
                  if (!isOffline) onDoubleClickStudent(s);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  onContextMenuStudent(e, s);
                }}
                style={{
                  backgroundColor: 'var(--bg-surface)',
                  borderColor: isSelected
                    ? 'var(--accent)'
                    : isHand
                      ? 'var(--warning)'
                      : hasAlert
                        ? 'var(--danger)'
                        : isInspected
                          ? 'var(--border-strong)'
                          : 'var(--border-subtle)',
                  borderWidth: isSelected || isHand || hasAlert ? '1.5px' : '1px',
                }}
                className={`group rounded-[8px] border overflow-hidden cursor-pointer cg-motion-fast ${
                  isSelected ? 'ring-2 ring-blue-500/20' : ''
                }`}
              >
                <div className="relative aspect-video bg-[#0e1116]">
                  {isOffline ? (
                    <div
                      className="w-full h-full flex flex-col items-center justify-center gap-1.5"
                      style={{ backgroundColor: 'var(--bg-surface)' }}
                    >
                      <MonitorOff size={18} strokeWidth={1.5} className="opacity-35 text-[var(--text-muted)]" />
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onWakeStudent(s.machineId);
                        }}
                        className="opacity-0 group-hover:opacity-100 cg-motion-fast cg-btn h-6 px-2 text-[11px]"
                      >
                        <Power size={11} />
                        Bật máy
                      </button>
                    </div>
                  ) : (
                    <ThumbnailCanvas
                      student={s}
                      telemetry={telemetry}
                      tick={tick}
                      calmMode
                      fullScreenBroadcast={fullScreenBroadcast}
                    />
                  )}
                </div>

                {/* Pure 1-line Apple Classroom Caption: PC-01 · Nguyễn Minh Anh */}
                <div className="h-8 px-2.5 flex items-center justify-between gap-1.5">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span
                      className="w-1.5 h-1.5 rounded-full shrink-0"
                      style={{
                        backgroundColor: isOffline
                          ? 'var(--text-muted)'
                          : s.flags.isLocked || hasAlert
                            ? 'var(--danger)'
                            : isHand
                              ? 'var(--warning)'
                              : 'var(--success)',
                      }}
                    />
                    <span
                      className="text-[12px] font-medium truncate"
                      style={{ color: isOffline ? 'var(--text-muted)' : 'var(--text-primary)' }}
                    >
                      <span className="font-mono cg-tabular">{s.hostname}</span>
                      {cols <= 6 && (
                        <span className="font-normal text-[var(--text-secondary)]"> · {s.studentName}</span>
                      )}
                    </span>
                  </div>
                  {isHand && <Hand size={12} strokeWidth={1.75} className="text-[#f59e0b] shrink-0" />}
                  {!isHand && hasAlert && <AlertTriangle size={12} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* ====================================================================
       * FLOATING BOTTOM CLASSROOM DOCK (Single serene command anchor)
       * ==================================================================== */}
      <div
        onClick={(e) => e.stopPropagation()}
        className="fixed bottom-4 left-1/2 -translate-x-1/2 z-30 flex flex-col items-center gap-2"
      >
        {/* Popover above Dock (Classroom or System) */}
        {popover === 'classroom' && (
          <div
            className="w-[340px] p-2 rounded-[10px] border grid grid-cols-2 gap-1.5"
            style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
          >
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onOpenAttendance();
              }}
            >
              <ClipboardCheck size={14} className="text-[#10b981]" />
              <span>Điểm danh (CSV)</span>
            </button>
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onOpenPoll();
              }}
            >
              <BarChart3 size={14} className="text-[#3b82f6]" />
              <span>Khảo sát nhanh</span>
            </button>
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onOpenLaunch();
              }}
            >
              <ExternalLink size={14} />
              <span>Mở App / URL</span>
            </button>
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onOpenMessage();
              }}
            >
              <MessageSquare size={14} />
              <span>Gửi thông báo</span>
            </button>
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onSplitExam();
              }}
            >
              <Sparkles size={14} className="text-[#f59e0b]" />
              <span>Chia Đề A / B</span>
            </button>
            <button
              type="button"
              className="cg-btn justify-start h-9 px-2.5"
              onClick={() => {
                setPopover(null);
                onToggleMuteAll();
              }}
            >
              <VolumeX size={14} />
              <span>Tắt tiếng loa</span>
            </button>
          </div>
        )}

        {popover === 'system' && (
          <div
            className="w-[340px] p-2 rounded-[10px] border flex flex-col gap-1.5"
            style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
          >
            <div className="px-1.5 py-0.5 text-[11px] font-mono text-[var(--text-muted)]">
              Phạm vi: {targetText} • Mode: {telemetry.activeMode} • TX {telemetry.nicTxMbps} Mbps
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                className="cg-btn justify-start h-8"
                onClick={() => {
                  setPopover(null);
                  onOpenSheet('diag');
                }}
              >
                <Activity size={13} className="text-[#3b82f6]" />
                <span>Chẩn đoán LAN</span>
              </button>
              <button
                type="button"
                className="cg-btn justify-start h-8"
                onClick={() => {
                  setPopover(null);
                  onOpenSheet('settings');
                }}
              >
                <Settings size={13} />
                <span>Bản quyền & Update</span>
              </button>
              <button
                type="button"
                className="cg-btn cg-btn-success-soft justify-start h-8"
                onClick={() => {
                  setPopover(null);
                  onWakeAll();
                }}
              >
                <Power size={13} />
                <span>Bật máy (WoL)</span>
              </button>
              <button
                type="button"
                className="cg-btn cg-btn-danger-soft justify-start h-8"
                onClick={() => {
                  setPopover(null);
                  onRestart();
                }}
              >
                <RotateCw size={13} />
                <span>Khởi động lại</span>
              </button>
              <button
                type="button"
                className="cg-btn cg-btn-danger-soft justify-start h-8 col-span-2"
                onClick={() => {
                  setPopover(null);
                  onShutdown();
                }}
              >
                <Power size={13} />
                <span>Tắt máy ({targetText})</span>
              </button>
            </div>
          </div>
        )}

        {/* The 6-Button Floating Classroom Dock */}
        <div
          className="px-2.5 py-1.5 rounded-[10px] border flex items-center gap-1.5"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-strong)',
          }}
        >
          {/* 1. Broadcast */}
          <div className="flex items-center">
            <button
              type="button"
              onClick={onToggleBroadcast}
              className={
                isBroadcasting
                  ? 'cg-btn cg-btn-danger h-9 px-3 rounded-r-none border-r-0'
                  : 'cg-btn cg-btn-primary h-9 px-3 rounded-r-none border-r-0'
              }
            >
              <Radio size={15} strokeWidth={1.75} className={isBroadcasting ? 'cg-pulse-live' : ''} />
              <span>{isBroadcasting ? 'Dừng chiếu' : 'Trình chiếu'}</span>
            </button>
            <button
              type="button"
              onClick={onOpenBroadcastConfig}
              className={
                isBroadcasting
                  ? 'cg-btn cg-btn-danger h-9 px-2 rounded-l-none'
                  : 'cg-btn cg-btn-primary h-9 px-2 rounded-l-none'
              }
              title="Cấu hình Trình chiếu (Audio / PiP / Monitor)"
            >
              <SlidersHorizontal size={12} />
            </button>
          </div>

          <div className="w-px h-5 mx-0.5" style={{ backgroundColor: 'var(--border-subtle)' }} />

          {/* 2. Lock */}
          <button
            type="button"
            onClick={onToggleLockTarget}
            className={anyLocked ? 'cg-btn cg-btn-danger-soft h-9 px-3' : 'cg-btn h-9 px-3'}
          >
            {anyLocked ? <Unlock size={14} strokeWidth={1.75} /> : <Lock size={14} strokeWidth={1.75} />}
            <span>{anyLocked ? 'Mở khóa' : 'Khóa máy'}</span>
          </button>

          {/* 3. Block Net / Exam */}
          <button
            type="button"
            onClick={onToggleNetTarget}
            onContextMenu={(e) => {
              e.preventDefault();
              onOpenSheet('policy');
            }}
            className="cg-btn h-9 px-3"
          >
            <WifiOff size={14} strokeWidth={1.75} />
            <span>Chặn mạng</span>
          </button>

          {/* 4. Exam Mode */}
          <button
            type="button"
            onClick={onToggleExam}
            className={isExamActive ? 'cg-btn cg-btn-warning-soft h-9 px-3' : 'cg-btn h-9 px-3'}
          >
            <ShieldAlert size={14} strokeWidth={1.75} />
            <span>Thi cử</span>
          </button>

          {/* 5. Files */}
          <button
            type="button"
            onClick={() => onOpenSheet('files')}
            className="cg-btn h-9 px-3"
          >
            <FolderDown size={14} strokeWidth={1.75} />
            <span>Gửi / Thu bài</span>
          </button>

          <div className="w-px h-5 mx-0.5" style={{ backgroundColor: 'var(--border-subtle)' }} />

          {/* 6. Classroom Popover */}
          <button
            type="button"
            onClick={() => setPopover((p) => (p === 'classroom' ? null : 'classroom'))}
            className={popover === 'classroom' ? 'cg-btn cg-btn-primary h-9 px-3' : 'cg-btn h-9 px-3'}
          >
            <ClipboardCheck size={14} strokeWidth={1.75} />
            <span>Lớp học</span>
          </button>

          {/* 7. Policy & System Popover */}
          <button
            type="button"
            onClick={() => setPopover((p) => (p === 'system' ? null : 'system'))}
            className={popover === 'system' ? 'cg-btn cg-btn-primary h-9 px-2.5' : 'cg-btn h-9 px-2.5'}
            title="Chẩn đoán LAN, Nguồn & Bản quyền"
          >
            <Shield size={14} strokeWidth={1.75} />
            <span>Hệ thống</span>
          </button>
        </div>
      </div>
    </div>
  );
};
