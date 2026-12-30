import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  BarChart3,
  ClipboardCheck,
  ExternalLink,
  FolderDown,
  Lock,
  Monitor,
  Power,
  Radio,
  Search,
  Send,
  ShieldAlert,
  Sparkles,
  Unlock,
  VolumeX,
} from 'lucide-react';
import type { StudentNode } from '../api/types';

export interface PaletteCommand {
  id: string;
  label: string;
  group: 'action' | 'machine';
  shortcut?: string;
  meta?: string;
  icon: React.ReactNode;
  onRun: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  students: StudentNode[];
  isBroadcasting: boolean;
  onClose: () => void;
  onSelectStudent: (student: StudentNode) => void;
  onToggleBroadcast: () => void;
  onLockAll: () => void;
  onUnlockAll: () => void;
  onOpenExamConfirm: () => void;
  onOpenAttendance: () => void;
  onOpenPoll: () => void;
  onSplitExamGroups: () => void;
  onOpenFiles: () => void;
  onOpenLaunch: () => void;
  onMuteAll: () => void;
  onWakeAll: () => void;
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  students,
  isBroadcasting,
  onClose,
  onSelectStudent,
  onToggleBroadcast,
  onLockAll,
  onUnlockAll,
  onOpenExamConfirm,
  onOpenAttendance,
  onOpenPoll,
  onSplitExamGroups,
  onOpenFiles,
  onOpenLaunch,
  onMuteAll,
  onWakeAll,
}) => {
  const [query, setQuery] = useState('');
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setActiveIdx(0);
      setTimeout(() => inputRef.current?.focus(), 10);
    }
  }, [open]);

  const items = useMemo<PaletteCommand[]>(() => {
    const actions: PaletteCommand[] = [
      {
        id: 'cmd-broadcast',
        label: isBroadcasting ? 'Dừng Trình chiếu màn hình' : 'Bắt đầu Trình chiếu 1→80',
        group: 'action',
        shortcut: 'F5',
        icon: <Radio size={14} strokeWidth={1.75} className="text-[#3b82f6]" />,
        onRun: onToggleBroadcast,
      },
      {
        id: 'cmd-lock',
        label: 'Khóa màn hình các máy đang chọn / toàn lớp',
        group: 'action',
        shortcut: 'Ctrl+L',
        icon: <Lock size={14} strokeWidth={1.75} className="text-[#ef4444]" />,
        onRun: onLockAll,
      },
      {
        id: 'cmd-unlock',
        label: 'Mở khóa toàn bộ lớp học',
        group: 'action',
        icon: <Unlock size={14} strokeWidth={1.75} className="text-[#10b981]" />,
        onRun: onUnlockAll,
      },
      {
        id: 'cmd-exam',
        label: 'Bật Chế độ Thi cử (Cắt Internet + App + USB)',
        group: 'action',
        icon: <ShieldAlert size={14} strokeWidth={1.75} className="text-[#f59e0b]" />,
        onRun: onOpenExamConfirm,
      },
      {
        id: 'cmd-split',
        label: 'Chia nhóm Đề A (Lẻ) / Đề B (Chẵn)',
        group: 'action',
        icon: <Sparkles size={14} strokeWidth={1.75} />,
        onRun: onSplitExamGroups,
      },
      {
        id: 'cmd-attendance',
        label: 'Điểm danh đầu giờ & Xuất CSV (UTF-8)',
        group: 'action',
        icon: <ClipboardCheck size={14} strokeWidth={1.75} />,
        onRun: onOpenAttendance,
      },
      {
        id: 'cmd-poll',
        label: 'Mở Khảo sát nhanh (Quick Poll)',
        group: 'action',
        icon: <BarChart3 size={14} strokeWidth={1.75} />,
        onRun: onOpenPoll,
      },
      {
        id: 'cmd-files',
        label: 'Mở không gian Gửi file P2P & Thu bài tập',
        group: 'action',
        icon: <FolderDown size={14} strokeWidth={1.75} />,
        onRun: onOpenFiles,
      },
      {
        id: 'cmd-launch',
        label: 'Mở đồng loạt Ứng dụng / URL trên máy học sinh',
        group: 'action',
        icon: <ExternalLink size={14} strokeWidth={1.75} />,
        onRun: onOpenLaunch,
      },
      {
        id: 'cmd-mute',
        label: 'Tắt tiếng loa toàn phòng máy (Master Mute)',
        group: 'action',
        icon: <VolumeX size={14} strokeWidth={1.75} />,
        onRun: onMuteAll,
      },
      {
        id: 'cmd-wol',
        label: 'Bật toàn bộ máy Offline (Wake-on-LAN)',
        group: 'action',
        icon: <Power size={14} strokeWidth={1.75} className="text-[#10b981]" />,
        onRun: onWakeAll,
      },
    ];

    const q = query.trim().toLowerCase();
    const filteredActions = q
      ? actions.filter((a) => a.label.toLowerCase().includes(q))
      : actions;

    const matchedMachines: PaletteCommand[] = students
      .filter((s) => {
        if (!q) return s.flags.isHandRaised || s.recentLogs.length > 0;
        return (
          s.hostname.toLowerCase().includes(q) ||
          s.studentName.toLowerCase().includes(q) ||
          s.ip.includes(q) ||
          (s.studentCode?.toLowerCase().includes(q) ?? false)
        );
      })
      .slice(0, 8)
      .map((s) => ({
        id: s.machineId,
        label: `${s.hostname} — ${s.studentName}`,
        group: 'machine',
        meta: `${s.ip} • ${s.state === 'online' ? s.activeWindowTitle : 'Offline'}`,
        icon: <Monitor size={14} strokeWidth={1.75} className={s.state === 'online' ? 'text-[#10b981]' : 'text-[var(--text-muted)]'} />,
        onRun: () => onSelectStudent(s),
      }));

    return [...filteredActions, ...matchedMachines];
  }, [
    query,
    students,
    isBroadcasting,
    onSelectStudent,
    onToggleBroadcast,
    onLockAll,
    onUnlockAll,
    onOpenExamConfirm,
    onOpenAttendance,
    onOpenPoll,
    onSplitExamGroups,
    onOpenFiles,
    onOpenLaunch,
    onMuteAll,
    onWakeAll,
  ]);

  useEffect(() => {
    setActiveIdx(0);
  }, [query]);

  if (!open) return null;

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActiveIdx((i) => (items.length ? (i + 1) % items.length : 0));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActiveIdx((i) => (items.length ? (i - 1 + items.length) % items.length : 0));
    } else if (e.key === 'Enter' && items[activeIdx]) {
      e.preventDefault();
      items[activeIdx].onRun();
      onClose();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] bg-black/50"
      onMouseDown={onClose}
    >
      <div
        className="w-[540px] max-w-[92vw] rounded-[10px] border overflow-hidden"
        style={{
          backgroundColor: 'var(--bg-elevated)',
          borderColor: 'var(--border-strong)',
        }}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <div
          className="h-10 px-3 flex items-center gap-2 border-b"
          style={{ borderColor: 'var(--border-subtle)' }}
        >
          <Search size={15} strokeWidth={1.75} className="text-[var(--text-muted)] shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Gõ lệnh hoặc tìm máy (PC-07, 192.168.1.107, tên học sinh)..."
            className="flex-1 bg-transparent border-0 outline-none text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] select-text"
          />
          <kbd
            className="px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono border"
            style={{
              backgroundColor: 'var(--bg-surface)',
              borderColor: 'var(--border-subtle)',
              color: 'var(--text-muted)',
            }}
          >
            ESC
          </kbd>
        </div>

        <div className="max-h-[360px] overflow-y-auto cg-scroll p-1.5">
          {items.length === 0 ? (
            <div className="py-8 text-center text-[12.5px] text-[var(--text-muted)]">
              Không tìm thấy lệnh hoặc máy phù hợp.
            </div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                onMouseEnter={() => setActiveIdx(idx)}
                onClick={() => {
                  item.onRun();
                  onClose();
                }}
                className="w-full px-2.5 py-1.5 rounded-[6px] flex items-center justify-between gap-2 text-left cg-motion-fast"
                style={{
                  backgroundColor: idx === activeIdx ? 'var(--accent-soft)' : 'transparent',
                  color: 'var(--text-primary)',
                }}
              >
                <div className="flex items-center gap-2.5 min-w-0">
                  <span className="shrink-0 text-[var(--text-secondary)]">{item.icon}</span>
                  <div className="min-w-0">
                    <div className="text-[12.5px] font-medium truncate">{item.label}</div>
                    {item.meta && (
                      <div className="text-[11px] font-mono text-[var(--text-muted)] truncate">
                        {item.meta}
                      </div>
                    )}
                  </div>
                </div>
                {item.shortcut ? (
                  <kbd
                    className="px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono border shrink-0"
                    style={{
                      backgroundColor: 'var(--bg-surface)',
                      borderColor: 'var(--border-subtle)',
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {item.shortcut}
                  </kbd>
                ) : (
                  <Send size={11} strokeWidth={1.75} className="text-[var(--text-muted)] shrink-0 opacity-60" />
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
