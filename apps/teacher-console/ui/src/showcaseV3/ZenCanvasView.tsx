import React, { useMemo, useState } from 'react';
import {
  AlertTriangle,
  Ban,
  FolderDown,
  Hand,
  Lock,
  MessageSquare,
  MonitorOff,
  MoreHorizontal,
  Power,
  Radio,
  Search,
  ShieldAlert,
  Unlock,
  X,
} from 'lucide-react';
import type { LanTelemetrySnapshot, StudentNode } from '../api/types';
import { ThumbnailCanvas } from '../components/ThumbnailCanvas';
import type { SheetTab } from './FeatureSheet';

interface ZenCanvasViewProps {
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
  onToggleLockAll: () => void;
  onToggleExam: () => void;
  onOpenPalette: () => void;
  onOpenSheet: (tab: SheetTab) => void;
  onWakeStudent: (id: string) => void;
  onBulkLock: (locked: boolean) => void;
  onBulkBlockNet: (blocked: boolean) => void;
  onBulkSendFile: () => void;
  onBulkMessage: () => void;
}

type ZenFilter = 'all' | 'attention' | 'offline';

export const ZenCanvasView: React.FC<ZenCanvasViewProps> = ({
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
  onToggleLockAll,
  onToggleExam,
  onOpenPalette,
  onOpenSheet,
  onWakeStudent,
  onBulkLock,
  onBulkBlockNet,
  onBulkSendFile,
  onBulkMessage,
}) => {
  const [filter, setFilter] = useState<ZenFilter>('all');
  const [cols, setCols] = useState<5 | 8>(5);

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

  const selectedStudents = students.filter((s) => selectedIds.has(s.machineId));
  const selAnyLocked = selectedStudents.some((s) => s.flags.isLocked);
  const selAnyNet = selectedStudents.some((s) => s.flags.isInternetBlocked);

  return (
    <div className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
      {/* SINGLE SERENE TOP BAR — Zero stacked toolbars, zero technical noise */}
      <header
        className="h-12 shrink-0 px-4 flex items-center justify-between gap-4 border-b"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
      >
        {/* Left: Minimal Filter Segment */}
        <div className="flex items-center gap-1.5">
          {(
            [
              { id: 'all', label: 'Tất cả', count: students.length },
              { id: 'attention', label: 'Cần chú ý', count: attentionCount },
              { id: 'offline', label: 'Offline', count: students.length - telemetry.onlineCount },
            ] as const
          ).map((item) => {
            const active = filter === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setFilter(item.id)}
                className="h-7 px-2.5 rounded-[6px] text-[12.5px] font-medium inline-flex items-center gap-1.5 cg-motion-fast"
                style={{
                  backgroundColor: active ? 'var(--bg-elevated)' : 'transparent',
                  color: active ? 'var(--text-primary)' : 'var(--text-secondary)',
                  border: active ? '1px solid var(--border-strong)' : '1px solid transparent',
                }}
              >
                <span>{item.label}</span>
                <span
                  className="text-[11px] font-mono cg-tabular"
                  style={{
                    color:
                      item.id === 'attention' && item.count > 0
                        ? 'var(--warning)'
                        : 'var(--text-muted)',
                  }}
                >
                  {item.count}
                </span>
              </button>
            );
          })}
        </div>

        {/* Center: ONLY 4 Calm Primary Controls */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onToggleBroadcast}
            className={isBroadcasting ? 'cg-btn cg-btn-danger h-8 px-3.5' : 'cg-btn cg-btn-primary h-8 px-3.5'}
          >
            <Radio size={14} strokeWidth={1.75} className={isBroadcasting ? 'cg-pulse-live' : ''} />
            <span>{isBroadcasting ? 'Dừng chiếu' : 'Trình chiếu'}</span>
          </button>

          <button
            type="button"
            onClick={onToggleLockAll}
            className={anyLocked ? 'cg-btn cg-btn-danger-soft h-8 px-3' : 'cg-btn h-8 px-3'}
          >
            {anyLocked ? <Unlock size={14} strokeWidth={1.75} /> : <Lock size={14} strokeWidth={1.75} />}
            <span>{anyLocked ? 'Mở khóa lớp' : 'Khóa lớp'}</span>
          </button>

          <button
            type="button"
            onClick={onToggleExam}
            className={isExamActive ? 'cg-btn cg-btn-warning-soft h-8 px-3' : 'cg-btn h-8 px-3'}
          >
            <ShieldAlert size={14} strokeWidth={1.75} />
            <span>Chế độ Thi</span>
          </button>

          <button
            type="button"
            onClick={() => onOpenSheet('files')}
            className="cg-btn h-8 px-3"
          >
            <MoreHorizontal size={14} strokeWidth={1.75} />
            <span>Công cụ</span>
          </button>
        </div>

        {/* Right: Quiet Density Switch + Search Icon */}
        <div className="flex items-center gap-1.5">
          <div
            className="flex items-center p-0.5 rounded-[6px] border"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
          >
            <button
              type="button"
              onClick={() => setCols(5)}
              className="h-6 px-2 rounded-[4px] text-[11.5px] font-medium cg-motion-fast"
              style={{
                backgroundColor: cols === 5 ? 'var(--bg-elevated)' : 'transparent',
                color: cols === 5 ? 'var(--text-primary)' : 'var(--text-muted)',
              }}
            >
              Thoáng
            </button>
            <button
              type="button"
              onClick={() => setCols(8)}
              className="h-6 px-2 rounded-[4px] text-[11.5px] font-medium cg-motion-fast"
              style={{
                backgroundColor: cols === 8 ? 'var(--bg-elevated)' : 'transparent',
                color: cols === 8 ? 'var(--text-primary)' : 'var(--text-muted)',
              }}
            >
              Toàn cảnh
            </button>
          </div>

          <button
            type="button"
            onClick={onOpenPalette}
            className="cg-btn cg-btn-ghost w-8 h-8 p-0"
            title="Tìm nhanh / Lệnh (Ctrl+K)"
          >
            <Search size={15} strokeWidth={1.75} />
          </button>
        </div>
      </header>

      {/* CALM, BREATHING CANVAS GRID — Normal screens softly muted; ONLY exceptions pop */}
      <div
        className="relative flex-1 min-h-0 overflow-y-auto cg-scroll p-4"
        style={{ backgroundColor: 'var(--bg-base)' }}
        onClick={() => onSelectChange(new Set(), null)}
      >
        <div
          className="grid gap-3 pb-16"
          style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}
        >
          {visible.map((s) => {
            const isSelected = selectedIds.has(s.machineId);
            const isInspected = inspectedId === s.machineId;
            const isOffline = s.state === 'offline';
            const isHand = !isOffline && s.flags.isHandRaised;
            const hasAlert = !isOffline && s.recentLogs.length > 0;

            const borderColor = isSelected
              ? 'var(--accent)'
              : isHand
                ? 'var(--warning)'
                : hasAlert
                  ? 'var(--danger)'
                  : isInspected
                    ? 'var(--border-strong)'
                    : 'var(--border-subtle)';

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
                  borderColor,
                  borderWidth: isSelected || isHand || hasAlert ? '1.5px' : '1px',
                }}
                className={`group rounded-[8px] border overflow-hidden cursor-pointer cg-motion-fast ${
                  isSelected ? 'ring-2 ring-blue-500/20' : ''
                }`}
              >
                <div className="relative aspect-video w-full bg-[#0e1116]">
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
                        className="opacity-0 group-hover:opacity-100 cg-motion-fast inline-flex items-center gap-1 px-2 py-0.5 rounded-[4px] text-[11px] font-medium border border-[var(--border-strong)] bg-[var(--bg-elevated)]"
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

                {/* Ultra-clean single-line caption — zero clutter */}
                <div className="h-7 px-2 flex items-center justify-between gap-2">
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
                      className="text-[12px] font-mono font-medium cg-tabular shrink-0"
                      style={{ color: isOffline ? 'var(--text-muted)' : 'var(--text-primary)' }}
                    >
                      {s.hostname}
                    </span>
                    {cols === 5 && (
                      <span className="text-[11.5px] text-[var(--text-secondary)] truncate">
                        {s.studentName}
                      </span>
                    )}
                  </div>

                  {/* Show ONLY 1 critical indicator if attention needed */}
                  {isHand ? (
                    <Hand size={12} strokeWidth={1.75} className="text-[#f59e0b] cg-pulse-live shrink-0" />
                  ) : hasAlert ? (
                    <AlertTriangle size={12} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />
                  ) : s.flags.isLocked ? (
                    <Lock size={12} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>

        {/* Minimal Floating Action Bar on selection */}
        {selectedIds.size > 0 && (
          <div
            onClick={(e) => e.stopPropagation()}
            className="fixed bottom-10 left-1/2 -translate-x-1/2 z-30 flex items-center gap-1.5 px-2.5 py-1.5 rounded-[8px] border"
            style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
          >
            <span className="px-2 py-0.5 rounded-[4px] text-[11px] font-mono cg-tabular bg-[#3b82f6] text-white">
              {selectedIds.size} máy
            </span>
            <button
              type="button"
              className="cg-btn"
              onClick={() => onBulkLock(!selAnyLocked)}
            >
              {selAnyLocked ? <Unlock size={13} /> : <Lock size={13} />}
              <span>{selAnyLocked ? 'Mở khóa' : 'Khóa'}</span>
            </button>
            <button
              type="button"
              className="cg-btn"
              onClick={() => onBulkBlockNet(!selAnyNet)}
            >
              <Ban size={13} />
              <span>{selAnyNet ? 'Mở mạng' : 'Chặn mạng'}</span>
            </button>
            <button type="button" className="cg-btn" onClick={onBulkSendFile}>
              <FolderDown size={13} />
              <span>Gửi file</span>
            </button>
            <button type="button" className="cg-btn" onClick={onBulkMessage}>
              <MessageSquare size={13} />
              <span>Nhắn tin</span>
            </button>
            <button
              type="button"
              className="cg-btn cg-btn-ghost px-1.5"
              onClick={() => onSelectChange(new Set(), null)}
            >
              <X size={13} />
            </button>
          </div>
        )}
      </div>
    </div>
  );
};
