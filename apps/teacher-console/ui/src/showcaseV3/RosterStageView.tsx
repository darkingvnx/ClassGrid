import React, { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ChevronLeft,
  ChevronRight,
  FolderDown,
  Hand,
  LayoutGrid,
  Lock,
  Monitor,
  MonitorOff,
  MoreHorizontal,
  Power,
  Radio,
  Search,
  Send,
  ShieldAlert,
  Unlock,
  VolumeX,
  WifiOff,
} from 'lucide-react';
import { classGridApi } from '../api/mockAdapter';
import type { ChatMessageItem, LanTelemetrySnapshot, StudentNode } from '../api/types';
import { ThumbnailCanvas } from '../components/ThumbnailCanvas';
import type { SheetTab } from './FeatureSheet';

interface RosterStageViewProps {
  students: StudentNode[];
  telemetry: LanTelemetrySnapshot;
  tick: number;
  fullScreenBroadcast: boolean;
  isBroadcasting: boolean;
  isExamActive: boolean;
  anyLocked: boolean;
  onToggleBroadcast: () => void;
  onToggleLockAll: () => void;
  onToggleExam: () => void;
  onOpenSheet: (tab: SheetTab) => void;
  onRemoteControl: (s: StudentNode) => void;
  onToggleExhibit: (s: StudentNode) => void;
  onToggleLockOne: (s: StudentNode) => void;
  onToggleNetOne: (s: StudentNode) => void;
  onToggleMuteOne: (s: StudentNode) => void;
  onLowerHand: (s: StudentNode) => void;
  onWakeStudent: (id: string) => void;
  onContextMenuStudent: (e: React.MouseEvent, s: StudentNode) => void;
}

type StageMode = 'paged_grid' | 'attention_only' | 'single_focus';

export const RosterStageView: React.FC<RosterStageViewProps> = ({
  students,
  telemetry,
  tick,
  fullScreenBroadcast,
  isBroadcasting,
  isExamActive,
  anyLocked,
  onToggleBroadcast,
  onToggleLockAll,
  onToggleExam,
  onOpenSheet,
  onRemoteControl,
  onToggleExhibit,
  onToggleLockOne,
  onToggleNetOne,
  onToggleMuteOne,
  onLowerHand,
  onWakeStudent,
  onContextMenuStudent,
}) => {
  const [query, setQuery] = useState('');
  const [stageMode, setStageMode] = useState<StageMode>('paged_grid');
  const [page, setPage] = useState(0);
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [chatHistory, setChatHistory] = useState<ChatMessageItem[]>([]);
  const [chatInput, setChatInput] = useState('');

  const pageSize = 12; // Spacious 4x3 — easy to read every screen, zero eye strain!

  const { pinned, rest } = useMemo(() => {
    const q = query.trim().toLowerCase();
    const matched = q
      ? students.filter(
          (s) =>
            s.hostname.toLowerCase().includes(q) ||
            s.studentName.toLowerCase().includes(q) ||
            s.ip.includes(q)
        )
      : students;

    const pin: StudentNode[] = [];
    const others: StudentNode[] = [];
    for (const s of matched) {
      if (s.state === 'online' && (s.flags.isHandRaised || s.recentLogs.length > 0 || s.flags.isLocked)) {
        pin.push(s);
      } else {
        others.push(s);
      }
    }
    return { pinned: pin, rest: others };
  }, [students, query]);

  const totalPages = Math.max(1, Math.ceil(students.length / pageSize));
  const pagedStudents = useMemo(() => {
    const start = page * pageSize;
    return students.slice(start, start + pageSize);
  }, [students, page]);

  const focusedStudent = useMemo(
    () => (focusedId ? students.find((s) => s.machineId === focusedId) ?? null : null),
    [students, focusedId]
  );

  useEffect(() => {
    if (!focusedStudent) return;
    let active = true;
    classGridApi.getChatHistory(focusedStudent.machineId).then((items) => {
      if (active) setChatHistory(items);
    });
    return () => {
      active = false;
    };
  }, [focusedStudent?.machineId]);

  const handleSelectRosterItem = (s: StudentNode) => {
    setFocusedId(s.machineId);
    setStageMode('single_focus');
  };

  const handleSendChat = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!focusedStudent || !chatInput.trim()) return;
    const item = await classGridApi.sendChatMessage(focusedStudent.machineId, chatInput.trim());
    setChatHistory((prev) => [...prev, item]);
    setChatInput('');
  };

  const renderRosterRow = (s: StudentNode) => {
    const active = stageMode === 'single_focus' && focusedId === s.machineId;
    const isOffline = s.state === 'offline';
    const isHand = !isOffline && s.flags.isHandRaised;
    const hasAlert = !isOffline && s.recentLogs.length > 0;

    return (
      <button
        key={s.machineId}
        type="button"
        onClick={() => handleSelectRosterItem(s)}
        onContextMenu={(e) => {
          e.preventDefault();
          onContextMenuStudent(e, s);
        }}
        className="w-full h-8 px-2.5 rounded-[6px] flex items-center justify-between gap-2 text-left cg-motion-fast"
        style={{
          backgroundColor: active ? 'var(--accent-soft)' : 'transparent',
          color: isOffline ? 'var(--text-muted)' : 'var(--text-primary)',
        }}
      >
        <div className="flex items-center gap-2 min-w-0">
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
          <span className="text-[12px] font-mono font-medium cg-tabular shrink-0">{s.hostname}</span>
          <span className="text-[12px] text-[var(--text-secondary)] truncate">{s.studentName}</span>
        </div>

        {isHand ? (
          <Hand size={12} strokeWidth={1.75} className="text-[#f59e0b] shrink-0" />
        ) : hasAlert ? (
          <AlertTriangle size={12} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />
        ) : s.flags.isLocked ? (
          <Lock size={12} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />
        ) : null}
      </button>
    );
  };

  const renderBigCard = (s: StudentNode) => {
    const isOffline = s.state === 'offline';
    const isHand = !isOffline && s.flags.isHandRaised;
    const hasAlert = !isOffline && s.recentLogs.length > 0;

    return (
      <div
        key={s.machineId}
        onClick={() => handleSelectRosterItem(s)}
        onDoubleClick={() => !isOffline && onRemoteControl(s)}
        onContextMenu={(e) => {
          e.preventDefault();
          onContextMenuStudent(e, s);
        }}
        className="group rounded-[8px] border overflow-hidden cursor-pointer cg-motion-fast hover:border-[var(--border-strong)]"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: isHand ? 'var(--warning)' : hasAlert ? 'var(--danger)' : 'var(--border-subtle)',
        }}
      >
        <div className="relative aspect-video bg-[#0e1116]">
          {isOffline ? (
            <div
              className="w-full h-full flex flex-col items-center justify-center gap-1.5"
              style={{ backgroundColor: 'var(--bg-surface)' }}
            >
              <MonitorOff size={20} strokeWidth={1.5} className="opacity-35 text-[var(--text-muted)]" />
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onWakeStudent(s.machineId);
                }}
                className="cg-btn h-6 px-2 text-[11px]"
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
              width={400}
              height={225}
              fullScreenBroadcast={fullScreenBroadcast}
            />
          )}
        </div>
        <div className="px-2.5 py-2 flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="text-[12.5px] font-mono font-semibold cg-tabular">{s.hostname}</span>
              <span className="text-[12px] text-[var(--text-secondary)] truncate">{s.studentName}</span>
            </div>
            <div className="text-[11px] text-[var(--text-muted)] truncate mt-0.5">
              {isOffline ? 'Đang tắt máy' : s.activeWindowTitle}
            </div>
          </div>
          {isHand && <Hand size={14} strokeWidth={1.75} className="text-[#f59e0b] shrink-0" />}
          {!isHand && hasAlert && <AlertTriangle size={14} strokeWidth={1.75} className="text-[#ef4444] shrink-0" />}
        </div>
      </div>
    );
  };

  return (
    <div className="flex-1 min-w-0 min-h-0 flex overflow-hidden">
      {/* LEFT CLEAN ROSTER — No tiny 80-box visual overload */}
      <aside
        className="w-64 shrink-0 h-full border-r flex flex-col overflow-hidden"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
      >
        <div className="p-2.5 border-b" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="relative flex items-center">
            <Search size={13} strokeWidth={1.75} className="absolute left-2.5 text-[var(--text-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Tìm học sinh, PC-xx..."
              className="cg-input w-full pl-7 select-text"
            />
          </div>
        </div>

        <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-2 flex flex-col gap-3">
          {pinned.length > 0 && (
            <div className="flex flex-col gap-0.5">
              <div className="px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-[#f59e0b]">
                Cần chú ý ({pinned.length})
              </div>
              {pinned.map(renderRosterRow)}
            </div>
          )}

          <div className="flex flex-col gap-0.5">
            <div className="px-2 pb-1 text-[10.5px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
              Danh sách lớp ({rest.length})
            </div>
            {rest.map(renderRosterRow)}
          </div>
        </div>
      </aside>

      {/* RIGHT SPACIOUS STAGE */}
      <div className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
        {/* Clean Stage Topbar */}
        <header
          className="h-12 shrink-0 px-4 flex items-center justify-between gap-3 border-b"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          {/* Stage View Mode Tabs */}
          <div
            className="flex items-center p-0.5 rounded-[6px] border"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
          >
            <button
              type="button"
              onClick={() => setStageMode('paged_grid')}
              className="h-6 px-2.5 rounded-[4px] text-[12px] font-medium inline-flex items-center gap-1.5"
              style={{
                backgroundColor: stageMode === 'paged_grid' ? 'var(--bg-elevated)' : 'transparent',
                color: stageMode === 'paged_grid' ? 'var(--text-primary)' : 'var(--text-secondary)',
              }}
            >
              <LayoutGrid size={12} strokeWidth={1.75} />
              <span>Lưới lớn (12 máy)</span>
            </button>
            <button
              type="button"
              onClick={() => setStageMode('attention_only')}
              className="h-6 px-2.5 rounded-[4px] text-[12px] font-medium inline-flex items-center gap-1.5"
              style={{
                backgroundColor: stageMode === 'attention_only' ? 'var(--bg-elevated)' : 'transparent',
                color: stageMode === 'attention_only' ? 'var(--text-primary)' : 'var(--text-secondary)',
              }}
            >
              <span>Cần chú ý ({pinned.length})</span>
            </button>
            {focusedStudent && (
              <button
                type="button"
                onClick={() => setStageMode('single_focus')}
                className="h-6 px-2.5 rounded-[4px] text-[12px] font-medium inline-flex items-center gap-1.5"
                style={{
                  backgroundColor: stageMode === 'single_focus' ? 'var(--bg-elevated)' : 'transparent',
                  color: stageMode === 'single_focus' ? 'var(--text-primary)' : 'var(--text-secondary)',
                }}
              >
                <Monitor size={12} strokeWidth={1.75} />
                <span>{focusedStudent.hostname}</span>
              </button>
            )}
          </div>

          {/* 4 Big Calm Action Buttons */}
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onToggleBroadcast}
              className={isBroadcasting ? 'cg-btn cg-btn-danger h-8 px-3' : 'cg-btn cg-btn-primary h-8 px-3'}
            >
              <Radio size={14} strokeWidth={1.75} className={isBroadcasting ? 'cg-pulse-live' : ''} />
              <span>{isBroadcasting ? 'Dừng chiếu' : 'Trình chiếu'}</span>
            </button>
            <button
              type="button"
              onClick={onToggleLockAll}
              className={anyLocked ? 'cg-btn cg-btn-danger-soft h-8 px-3' : 'cg-btn h-8 px-3'}
            >
              {anyLocked ? <Unlock size={14} /> : <Lock size={14} />}
              <span>{anyLocked ? 'Mở khóa' : 'Khóa lớp'}</span>
            </button>
            <button
              type="button"
              onClick={onToggleExam}
              className={isExamActive ? 'cg-btn cg-btn-warning-soft h-8 px-3' : 'cg-btn h-8 px-3'}
            >
              <ShieldAlert size={14} />
              <span>Thi cử</span>
            </button>
            <button type="button" onClick={() => onOpenSheet('files')} className="cg-btn h-8 px-3">
              <FolderDown size={14} />
              <span>Gửi / Thu bài</span>
            </button>
            <button
              type="button"
              onClick={() => onOpenSheet('policy')}
              className="cg-btn cg-btn-ghost w-8 h-8 p-0"
              title="Thêm công cụ & Cài đặt"
            >
              <MoreHorizontal size={15} />
            </button>
          </div>
        </header>

        {/* Stage Content */}
        <div
          className="flex-1 min-h-0 overflow-y-auto cg-scroll p-5"
          style={{ backgroundColor: 'var(--bg-base)' }}
        >
          {stageMode === 'paged_grid' && (
            <div className="flex flex-col gap-4 h-full">
              <div className="grid grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
                {pagedStudents.map(renderBigCard)}
              </div>

              {/* Clean Pagination Footer */}
              <div className="mt-auto pt-2 flex items-center justify-center gap-3">
                <button
                  type="button"
                  disabled={page === 0}
                  onClick={() => setPage((p) => Math.max(0, p - 1))}
                  className="cg-btn h-7 px-2.5"
                >
                  <ChevronLeft size={14} />
                  <span>Trang trước</span>
                </button>
                <span className="text-[12px] font-mono cg-tabular text-[var(--text-secondary)]">
                  Trang <strong className="text-[var(--text-primary)]">{page + 1}</strong> / {totalPages} (PC-
                  {String(page * pageSize + 1).padStart(2, '0')} – PC-
                  {String(Math.min(students.length, (page + 1) * pageSize)).padStart(2, '0')})
                </span>
                <button
                  type="button"
                  disabled={page >= totalPages - 1}
                  onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
                  className="cg-btn h-7 px-2.5"
                >
                  <span>Trang sau</span>
                  <ChevronRight size={14} />
                </button>
              </div>
            </div>
          )}

          {stageMode === 'attention_only' && (
            <div className="flex flex-col gap-3">
              {pinned.length === 0 ? (
                <div className="py-20 text-center text-[13px] text-[var(--text-secondary)]">
                  Lớp học đang ổn định — không có học sinh giơ tay hay cảnh báo vi phạm nào.
                </div>
              ) : (
                <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
                  {pinned.map(renderBigCard)}
                </div>
              )}
            </div>
          )}

          {stageMode === 'single_focus' && focusedStudent && (
            <div className="max-w-[980px] mx-auto flex flex-col gap-4">
              {/* Focused Student Header */}
              <div className="flex items-center justify-between gap-3">
                <div>
                  <div className="flex items-center gap-2">
                    <h2 className="text-[15px] font-semibold font-mono">{focusedStudent.hostname}</h2>
                    <span className="text-[14px] font-medium">{focusedStudent.studentName}</span>
                    <span className="text-[12px] font-mono text-[var(--text-muted)] select-text">
                      {focusedStudent.ip}
                    </span>
                  </div>
                  <div className="text-[12px] text-[var(--text-secondary)] mt-0.5">
                    Đang mở: {focusedStudent.activeWindowTitle}
                  </div>
                </div>
                <button
                  type="button"
                  className="cg-btn"
                  onClick={() => setStageMode('paged_grid')}
                >
                  Quay lại lưới 12 máy
                </button>
              </div>

              {/* Large Stage Screen */}
              <div
                className="aspect-video w-full rounded-[10px] overflow-hidden border bg-[#0e1116]"
                style={{ borderColor: 'var(--border-strong)' }}
              >
                <ThumbnailCanvas
                  student={focusedStudent}
                  telemetry={telemetry}
                  tick={tick}
                  width={960}
                  height={540}
                  isLarge
                  fullScreenBroadcast={fullScreenBroadcast}
                />
              </div>

              {/* Clean Horizontal Action Bar Below Stage */}
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    className="cg-btn cg-btn-primary h-8 px-3"
                    disabled={focusedStudent.state === 'offline'}
                    onClick={() => onRemoteControl(focusedStudent)}
                  >
                    <Monitor size={14} />
                    <span>Điều khiển 1-to-1</span>
                  </button>
                  <button
                    type="button"
                    className={
                      telemetry.exhibitSourceId === focusedStudent.machineId
                        ? 'cg-btn cg-btn-success-soft h-8 px-3'
                        : 'cg-btn h-8 px-3'
                    }
                    disabled={focusedStudent.state === 'offline'}
                    onClick={() => onToggleExhibit(focusedStudent)}
                  >
                    <Radio size={14} />
                    <span>
                      {telemetry.exhibitSourceId === focusedStudent.machineId
                        ? 'Dừng chiếu HS này'
                        : 'Chiếu máy HS này lên lớp'}
                    </span>
                  </button>
                  <button
                    type="button"
                    className={focusedStudent.flags.isLocked ? 'cg-btn cg-btn-danger-soft h-8' : 'cg-btn h-8'}
                    disabled={focusedStudent.state === 'offline'}
                    onClick={() => onToggleLockOne(focusedStudent)}
                  >
                    {focusedStudent.flags.isLocked ? <Unlock size={13} /> : <Lock size={13} />}
                    <span>{focusedStudent.flags.isLocked ? 'Mở khóa' : 'Khóa máy'}</span>
                  </button>
                  <button
                    type="button"
                    className={focusedStudent.flags.isInternetBlocked ? 'cg-btn cg-btn-warning-soft h-8' : 'cg-btn h-8'}
                    disabled={focusedStudent.state === 'offline'}
                    onClick={() => onToggleNetOne(focusedStudent)}
                  >
                    <WifiOff size={13} />
                    <span>{focusedStudent.flags.isInternetBlocked ? 'Mở Internet' : 'Chặn Internet'}</span>
                  </button>
                  <button
                    type="button"
                    className="cg-btn h-8"
                    disabled={focusedStudent.state === 'offline'}
                    onClick={() => onToggleMuteOne(focusedStudent)}
                  >
                    <VolumeX size={13} />
                    <span>{focusedStudent.flags.isAudioMuted ? 'Bật tiếng' : 'Tắt tiếng'}</span>
                  </button>
                  {focusedStudent.flags.isHandRaised && (
                    <button
                      type="button"
                      className="cg-btn cg-btn-warning-soft h-8"
                      onClick={() => onLowerHand(focusedStudent)}
                    >
                      <Hand size={13} />
                      <span>Hạ tay</span>
                    </button>
                  )}
                </div>

                <div className="text-[11.5px] font-mono cg-tabular text-[var(--text-muted)] select-text">
                  Agent {focusedStudent.telemetry.ramUsedMb}MB • RTT {focusedStudent.telemetry.rttMs}ms • Ổ C{' '}
                  {focusedStudent.telemetry.diskFreeGb}GB
                </div>
              </div>

              {/* Clean 1-to-1 Chat Input */}
              <div
                className="p-3 rounded-[8px] border flex flex-col gap-2"
                style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
              >
                {chatHistory.length > 0 && (
                  <div className="flex flex-col gap-1 max-h-24 overflow-y-auto cg-scroll select-text">
                    {chatHistory.map((m) => (
                      <div key={m.id} className="text-[12px]">
                        <span className="font-medium text-[var(--text-secondary)]">{m.senderName}: </span>
                        <span>{m.text}</span>
                      </div>
                    ))}
                  </div>
                )}
                <form onSubmit={handleSendChat} className="flex items-center gap-2">
                  <input
                    type="text"
                    value={chatInput}
                    onChange={(e) => setChatInput(e.target.value)}
                    placeholder={`Nhắn tin riêng cho ${focusedStudent.studentName} (${focusedStudent.hostname})...`}
                    className="cg-input flex-1 select-text"
                  />
                  <button type="submit" className="cg-btn cg-btn-primary" disabled={!chatInput.trim()}>
                    <Send size={13} />
                    <span>Gửi</span>
                  </button>
                </form>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
