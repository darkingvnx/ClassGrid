import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Ban,
  Hand,
  Lock,
  MessageSquare,
  MonitorOff,
  Power,
  Radio,
  Send,
  Share2,
  ShieldCheck,
  Unlock,
  VolumeX,
  WifiOff,
  X,
} from 'lucide-react';
import type { LanTelemetrySnapshot, StudentNode } from '../api/types';
import { ThumbnailCanvas } from './ThumbnailCanvas';

export type GridLayoutMode = 'grid' | 'map';

interface ThumbnailWallProps {
  students: StudentNode[];
  telemetry: LanTelemetrySnapshot;
  selectedIds: Set<string>;
  inspectedId: string | null;
  columns: number;
  layoutMode: GridLayoutMode;
  showExamGroups: boolean;
  fullScreenBroadcast: boolean;
  tick: number;
  t: Record<string, string>;
  onSelectChange: (next: Set<string>, inspectId?: string | null) => void;
  onDoubleClickStudent: (student: StudentNode) => void;
  onContextMenuStudent: (e: React.MouseEvent, student: StudentNode) => void;
  onWakeStudent: (machineId: string) => void;
  // Floating Action Bar actions
  onBulkLock: (locked: boolean) => void;
  onBulkBlockNet: (blocked: boolean) => void;
  onBulkMute: (muted: boolean) => void;
  onBulkSendFile: () => void;
  onBulkMessage: () => void;
  emptyState?: React.ReactNode;
}

interface MarqueeRect {
  startX: number;
  startY: number;
  currX: number;
  currY: number;
}

export const ThumbnailWall: React.FC<ThumbnailWallProps> = ({
  students,
  telemetry,
  selectedIds,
  inspectedId,
  columns,
  layoutMode,
  showExamGroups,
  fullScreenBroadcast,
  tick,
  t,
  onSelectChange,
  onDoubleClickStudent,
  onContextMenuStudent,
  onWakeStudent,
  onBulkLock,
  onBulkBlockNet,
  onBulkMute,
  onBulkSendFile,
  onBulkMessage,
  emptyState,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const lastClickedIdxRef = useRef<number | null>(null);
  const [marquee, setMarquee] = useState<MarqueeRect | null>(null);

  const handleTileClick = useCallback(
    (e: React.MouseEvent, student: StudentNode, index: number) => {
      e.stopPropagation();
      const next = new Set(selectedIds);
      if (e.shiftKey && lastClickedIdxRef.current !== null) {
        const start = Math.min(lastClickedIdxRef.current, index);
        const end = Math.max(lastClickedIdxRef.current, index);
        for (let i = start; i <= end; i++) {
          if (students[i]) next.add(students[i].machineId);
        }
        onSelectChange(next, student.machineId);
      } else if (e.ctrlKey || e.metaKey) {
        if (next.has(student.machineId)) {
          next.delete(student.machineId);
        } else {
          next.add(student.machineId);
        }
        lastClickedIdxRef.current = index;
        onSelectChange(next, student.machineId);
      } else {
        lastClickedIdxRef.current = index;
        onSelectChange(new Set([student.machineId]), student.machineId);
      }
    },
    [selectedIds, students, onSelectChange]
  );

  // Marquee drag selection on background
  const handleBgMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('[data-machine-card]')) return;
    if ((e.target as HTMLElement).closest('[data-floating-bar]')) return;
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    const startX = e.clientX;
    const startY = e.clientY;
    setMarquee({ startX, startY, currX: startX, currY: startY });
    if (!e.ctrlKey && !e.metaKey) {
      onSelectChange(new Set(), null);
    }
  };

  useEffect(() => {
    if (!marquee) return;

    const handleMove = (e: MouseEvent) => {
      const nextMarquee = { ...marquee, currX: e.clientX, currY: e.clientY };
      setMarquee(nextMarquee);

      const left = Math.min(nextMarquee.startX, nextMarquee.currX);
      const right = Math.max(nextMarquee.startX, nextMarquee.currX);
      const top = Math.min(nextMarquee.startY, nextMarquee.currY);
      const bottom = Math.max(nextMarquee.startY, nextMarquee.currY);

      if (right - left < 6 && bottom - top < 6) return;

      const root = containerRef.current;
      if (!root) return;
      const cards = root.querySelectorAll<HTMLElement>('[data-machine-card]');
      const hit = new Set<string>();
      cards.forEach((el) => {
        const r = el.getBoundingClientRect();
        const intersects = !(r.right < left || r.left > right || r.bottom < top || r.top > bottom);
        if (intersects) {
          const id = el.getAttribute('data-machine-id');
          if (id) hit.add(id);
        }
      });
      onSelectChange(hit, hit.size === 1 ? Array.from(hit)[0] : inspectedId);
    };

    const handleUp = () => {
      setMarquee(null);
    };

    window.addEventListener('mousemove', handleMove);
    window.addEventListener('mouseup', handleUp);
    return () => {
      window.removeEventListener('mousemove', handleMove);
      window.removeEventListener('mouseup', handleUp);
    };
  }, [marquee, onSelectChange, inspectedId]);

  const renderTile = (student: StudentNode, idx: number, compactMap = false) => {
    const isSelected = selectedIds.has(student.machineId);
    const isInspected = inspectedId === student.machineId;
    const isOffline = student.state === 'offline';
    const isExhibitSource = telemetry.exhibitSourceId === student.machineId;
    const hasAlert = student.recentLogs.length > 0;

    // Status dot color
    const dotColor = isOffline
      ? 'var(--text-muted)'
      : student.flags.isLocked
        ? 'var(--danger)'
        : student.flags.isHandRaised || hasAlert
          ? 'var(--warning)'
          : 'var(--success)';

    // Up to 3 crisp 12px Lucide icons on right of h-6 bar per spec Section 5
    const statusIcons: React.ReactNode[] = [];
    if (!isOffline) {
      if (student.flags.isHandRaised) {
        statusIcons.push(
          <span key="hand" title={student.helpTopic || t.filterHand} className="cg-pulse-live text-[#f59e0b]">
            <Hand size={12} strokeWidth={1.75} />
          </span>
        );
      }
      if (student.flags.isLocked) {
        statusIcons.push(
          <span key="lock" title={t.filterLocked} className="text-[#ef4444]">
            <Lock size={12} strokeWidth={1.75} />
          </span>
        );
      }
      if (hasAlert && statusIcons.length < 3) {
        statusIcons.push(
          <span key="alert" title={student.recentLogs[0]?.target} className="text-[#ef4444]">
            <AlertTriangle size={12} strokeWidth={1.75} />
          </span>
        );
      }
      if (student.flags.isInternetBlocked && statusIcons.length < 3) {
        statusIcons.push(
          <span key="net" title={t.blockNet} className="text-[#f59e0b]">
            <WifiOff size={12} strokeWidth={1.75} />
          </span>
        );
      }
      if (student.flags.isAudioMuted && statusIcons.length < 3) {
        statusIcons.push(
          <span key="mute" title={t.muteAudio} className="text-[var(--text-secondary)]">
            <VolumeX size={12} strokeWidth={1.75} />
          </span>
        );
      }
      if (
        (student.relayRole === 'relay_l1' || student.relayRole === 'relay_l2') &&
        telemetry.activeMode === 'relay_tree' &&
        statusIcons.length < 3
      ) {
        statusIcons.push(
          <span key="relay" title={`Relay ${student.relayRole.toUpperCase()}`} className="text-[#10b981]">
            <Share2 size={12} strokeWidth={1.75} />
          </span>
        );
      }
    }

    return (
      <div
        key={student.machineId}
        data-machine-card="true"
        data-machine-id={student.machineId}
        onClick={(e) => handleTileClick(e, student, idx)}
        onDoubleClick={(e) => {
          e.stopPropagation();
          if (!isOffline) onDoubleClickStudent(student);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onContextMenuStudent(e, student);
        }}
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: isSelected
            ? 'var(--accent)'
            : isExhibitSource
              ? 'var(--success)'
              : isInspected
                ? 'var(--border-strong)'
                : 'var(--border-subtle)',
          borderWidth: isSelected || isExhibitSource ? '1.5px' : '1px',
        }}
        className={`group relative flex flex-col overflow-hidden rounded-[8px] border cg-motion-fast cursor-pointer ${
          isSelected ? 'ring-2 ring-blue-500/20' : ''
        }`}
      >
        {/* Fixed 16:9 Screen Region */}
        <div className="relative w-full aspect-video overflow-hidden bg-[#0e1116]">
          {isOffline ? (
            <div
              className="w-full h-full flex flex-col items-center justify-center gap-1.5"
              style={{ backgroundColor: 'var(--bg-surface)' }}
            >
              <MonitorOff size={compactMap ? 16 : 20} strokeWidth={1.5} className="opacity-40 text-[var(--text-muted)]" />
              <span className="text-[11px] text-[var(--text-muted)] font-medium">Offline</span>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onWakeStudent(student.machineId);
                }}
                className="opacity-0 group-hover:opacity-100 cg-motion-fast inline-flex items-center gap-1 px-2 py-0.5 rounded-[4px] text-[11px] font-medium border border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)] hover:border-[var(--accent)]"
              >
                <Power size={11} strokeWidth={1.75} />
                {t.wakeOnLan}
              </button>
            </div>
          ) : (
            <>
              <ThumbnailCanvas
                student={student}
                telemetry={telemetry}
                tick={tick}
                width={320}
                height={180}
                fullScreenBroadcast={fullScreenBroadcast}
              />
              {/* Minimal contextual badges only when active */}
              <div className="pointer-events-none absolute top-1 left-1 flex items-center gap-1">
                {isExhibitSource && (
                  <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[4px] text-[10px] font-semibold bg-[#10b981] text-white">
                    <Radio size={10} strokeWidth={2} className="cg-pulse-live" />
                    EXHIBIT
                  </span>
                )}
                {student.flags.isExamMode && (
                  <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-[4px] text-[10px] font-semibold bg-[#f59e0b]/90 text-[#0b0d10]">
                    <ShieldCheck size={10} strokeWidth={2} />
                    EXAM
                  </span>
                )}
                {showExamGroups && student.groupTag && (
                  <span
                    className={`px-1.5 py-0.5 rounded-[4px] text-[10px] font-mono font-semibold ${
                      student.groupTag === 'De_A_Le'
                        ? 'bg-[#3b82f6]/90 text-white'
                        : 'bg-[#10b981]/90 text-white'
                    }`}
                  >
                    {student.groupTag === 'De_A_Le' ? 'ĐỀ A' : 'ĐỀ B'}
                  </span>
                )}
              </div>
            </>
          )}
        </div>

        {/* Strict h-6 (24px) Bottom Info Bar */}
        <div
          className="h-6 px-1.5 flex items-center justify-between gap-1 border-t shrink-0"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <div className="flex items-center gap-1.5 min-w-0">
            <span
              className="w-1.5 h-1.5 rounded-full shrink-0"
              style={{ backgroundColor: dotColor }}
            />
            <span
              className="text-[12px] font-medium font-mono cg-tabular shrink-0"
              style={{ color: isOffline ? 'var(--text-muted)' : 'var(--text-primary)' }}
            >
              {student.hostname}
            </span>
            {!compactMap && columns <= 8 && (
              <span
                className="text-[11px] truncate"
                style={{ color: isOffline ? 'var(--text-muted)' : 'var(--text-secondary)' }}
                title={`${student.studentName} — ${student.activeWindowTitle}`}
              >
                {student.studentName}
              </span>
            )}
          </div>
          {statusIcons.length > 0 && (
            <div className="flex items-center gap-1 shrink-0">{statusIcons.slice(0, 3)}</div>
          )}
        </div>
      </div>
    );
  };

  // Determine Floating Action Bar state
  const selectedStudents = students.filter((s) => selectedIds.has(s.machineId));
  const anyLocked = selectedStudents.some((s) => s.flags.isLocked);
  const anyNetBlocked = selectedStudents.some((s) => s.flags.isInternetBlocked);
  const anyMuted = selectedStudents.some((s) => s.flags.isAudioMuted);

  return (
    <div
      ref={containerRef}
      onMouseDown={handleBgMouseDown}
      className="relative flex-1 min-h-0 overflow-y-auto cg-scroll p-2.5 select-none"
      style={{ backgroundColor: 'var(--bg-base)' }}
    >
      {layoutMode === 'grid' ? (
        <div
          className="grid gap-2 pb-14"
          style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
        >
          {students.map((student, idx) => renderTile(student, idx, false))}
        </div>
      ) : (
        /* F8 Custom Classroom Seating Map using student.seatCoord */
        <div className="flex flex-col gap-3 pb-16 min-w-[820px]">
          <div className="flex items-center justify-center">
            <div
              className="px-6 py-1.5 rounded-[6px] border text-[12px] font-medium flex items-center gap-2"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-strong)',
                color: 'var(--text-primary)',
              }}
            >
              <span>Bàn Giáo Viên / Bảng Chiếu (LAB-01 — 8 Hàng × 10 Máy)</span>
            </div>
          </div>

          <div className="flex flex-col gap-2">
            {Array.from({ length: 8 }, (_, rowIdx) => {
              const rowSeats = students
                .filter((s) => s.seatCoord.row === rowIdx)
                .sort((a, b) => a.seatCoord.col - b.seatCoord.col);
              const leftSide = rowSeats.filter((s) => s.seatCoord.col < 5);
              const rightSide = rowSeats.filter((s) => s.seatCoord.col >= 5);
              if (rowSeats.length === 0) return null;

              return (
                <div key={rowIdx} className="grid grid-cols-[26px_1fr_24px_1fr] items-center gap-1.5">
                  <div className="text-[11px] font-mono cg-tabular text-center text-[var(--text-muted)]">
                    H{rowIdx + 1}
                  </div>
                  <div className="grid grid-cols-5 gap-1.5">
                    {leftSide.map((s) => renderTile(s, students.indexOf(s), true))}
                  </div>
                  <div className="h-full flex items-center justify-center">
                    <div className="w-px h-full" style={{ backgroundColor: 'var(--border-subtle)' }} />
                  </div>
                  <div className="grid grid-cols-5 gap-1.5">
                    {rightSide.map((s) => renderTile(s, students.indexOf(s), true))}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* Empty filter / first-run onboarding state */}
      {students.length === 0 &&
        (emptyState ?? (
          <div className="h-full flex flex-col items-center justify-center gap-1 text-[var(--text-secondary)]">
            <MonitorOff size={24} strokeWidth={1.5} className="text-[var(--text-muted)]" />
            <span className="text-[13px] font-medium">Không có máy nào khớp bộ lọc hiện tại</span>
          </div>
        ))}

      {/* Marquee Drag Selection Box (rgba(59,130,246,0.15) + 1px solid #3B82F6) */}
      {marquee &&
        Math.abs(marquee.currX - marquee.startX) > 5 &&
        Math.abs(marquee.currY - marquee.startY) > 5 && (
          <div
            className="fixed pointer-events-none z-40"
            style={{
              left: Math.min(marquee.startX, marquee.currX),
              top: Math.min(marquee.startY, marquee.currY),
              width: Math.abs(marquee.currX - marquee.startX),
              height: Math.abs(marquee.currY - marquee.startY),
              backgroundColor: 'var(--marquee-bg)',
              border: '1px solid #3b82f6',
              borderRadius: '2px',
            }}
          />
        )}

      {/* Floating Action Bar when >= 1 PC selected */}
      {selectedIds.size > 0 && (
        <div
          data-floating-bar="true"
          className="fixed bottom-9 left-1/2 -translate-x-1/2 z-30 flex items-center gap-1.5 px-2.5 py-1.5 rounded-[8px] border cg-motion-fast"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border-strong)',
          }}
        >
          <span className="px-2 py-0.5 rounded-[4px] text-[11px] font-mono font-semibold cg-tabular bg-[#3b82f6] text-white">
            {selectedIds.size} {t.selectedCount}
          </span>

          <div className="w-px h-4 mx-0.5" style={{ backgroundColor: 'var(--border-subtle)' }} />

          <button
            type="button"
            className={anyLocked ? 'cg-btn cg-btn-success-soft' : 'cg-btn cg-btn-danger-soft'}
            onClick={() => onBulkLock(!anyLocked)}
          >
            {anyLocked ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
            <span>{anyLocked ? t.unlock : t.lock}</span>
          </button>

          <button
            type="button"
            className={anyNetBlocked ? 'cg-btn' : 'cg-btn cg-btn-warning-soft'}
            onClick={() => onBulkBlockNet(!anyNetBlocked)}
          >
            {anyNetBlocked ? <WifiOff size={13} strokeWidth={1.75} /> : <Ban size={13} strokeWidth={1.75} />}
            <span>{anyNetBlocked ? t.unblockNet : t.blockNet}</span>
          </button>

          <button
            type="button"
            className="cg-btn"
            onClick={() => onBulkMute(!anyMuted)}
          >
            <VolumeX size={13} strokeWidth={1.75} />
            <span>{anyMuted ? t.unmuteAudio : t.muteAudio}</span>
          </button>

          <button type="button" className="cg-btn" onClick={onBulkSendFile}>
            <Send size={13} strokeWidth={1.75} />
            <span>{t.distribute}</span>
          </button>

          <button type="button" className="cg-btn" onClick={onBulkMessage}>
            <MessageSquare size={13} strokeWidth={1.75} />
            <span>{t.sendMessage}</span>
          </button>

          <button
            type="button"
            className="cg-btn cg-btn-ghost px-1.5"
            title={`${t.clearSelection} (Esc)`}
            onClick={() => onSelectChange(new Set(), null)}
          >
            <X size={14} strokeWidth={1.75} />
          </button>
        </div>
      )}
    </div>
  );
};
