import React, { useEffect, useRef } from 'react';
import {
  ExternalLink,
  Eye,
  Lock,
  MessageSquare,
  Monitor,
  Power,
  Radio,
  RotateCw,
  Send,
  Unlock,
  VolumeX,
  WifiOff,
} from 'lucide-react';
import type { StudentNode } from '../api/types';

export interface ContextMenuState {
  x: number;
  y: number;
  targetStudent: StudentNode;
  targetIds: string[];
}

interface ContextMenuProps {
  menu: ContextMenuState | null;
  onClose: () => void;
  onRemoteControl: (student: StudentNode) => void;
  onInspect: (student: StudentNode) => void;
  onExhibit: (student: StudentNode) => void;
  onToggleLock: (ids: string[], locked: boolean) => void;
  onToggleNet: (ids: string[], blocked: boolean) => void;
  onToggleMute: (ids: string[], muted: boolean) => void;
  onSendFile: (ids: string[]) => void;
  onSendMessage: (ids: string[]) => void;
  onLaunchApp: (ids: string[]) => void;
  onWake: (ids: string[]) => void;
  onRestart: (ids: string[]) => void;
  onShutdown: (ids: string[]) => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({
  menu,
  onClose,
  onRemoteControl,
  onInspect,
  onExhibit,
  onToggleLock,
  onToggleNet,
  onToggleMute,
  onSendFile,
  onSendMessage,
  onLaunchApp,
  onWake,
  onRestart,
  onShutdown,
}) => {
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menu) return;
    const close = () => onClose();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', close);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', close);
      window.removeEventListener('keydown', onKey);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  const { targetStudent, targetIds } = menu;
  const count = targetIds.length;
  const isMulti = count > 1;
  const isOffline = targetStudent.state === 'offline';

  // Keep inside viewport bounds
  const left = Math.min(menu.x, window.innerWidth - 248);
  const top = Math.min(menu.y, window.innerHeight - 360);

  const Item: React.FC<{
    icon: React.ReactNode;
    label: string;
    shortcut?: string;
    danger?: boolean;
    disabled?: boolean;
    onClick: () => void;
  }> = ({ icon, label, shortcut, danger, disabled, onClick }) => (
    <button
      type="button"
      disabled={disabled}
      onClick={() => {
        onClick();
        onClose();
      }}
      className="w-full px-2.5 py-1.5 rounded-[5px] flex items-center justify-between gap-2 text-left text-[12.5px] cg-motion-fast disabled:opacity-40 disabled:cursor-not-allowed hover:bg-[var(--bg-hover)]"
      style={{ color: danger ? 'var(--danger)' : 'var(--text-primary)' }}
    >
      <span className="flex items-center gap-2 min-w-0">
        <span className="shrink-0 opacity-80">{icon}</span>
        <span className="truncate">{label}</span>
      </span>
      {shortcut && (
        <span className="text-[10.5px] font-mono text-[var(--text-muted)] shrink-0">{shortcut}</span>
      )}
    </button>
  );

  return (
    <div
      ref={ref}
      onMouseDown={(e) => e.stopPropagation()}
      className="fixed z-50 w-60 p-1 rounded-[8px] border select-none"
      style={{
        left,
        top,
        backgroundColor: 'var(--bg-elevated)',
        borderColor: 'var(--border-strong)',
      }}
    >
      <div
        className="px-2.5 py-1 mb-1 border-b text-[11px] font-mono cg-tabular flex items-center justify-between"
        style={{ borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }}
      >
        <span className="truncate font-semibold text-[var(--text-primary)]">
          {isMulti ? `${count} máy đang chọn` : `${targetStudent.hostname} • ${targetStudent.studentName}`}
        </span>
      </div>

      {!isMulti && (
        <>
          <Item
            icon={<Monitor size={13} strokeWidth={1.75} />}
            label="Điều khiển từ xa"
            shortcut="DblClick"
            disabled={isOffline}
            onClick={() => onRemoteControl(targetStudent)}
          />
          <Item
            icon={<Eye size={13} strokeWidth={1.75} />}
            label="Xem phóng to / Chi tiết"
            onClick={() => onInspect(targetStudent)}
          />
          <Item
            icon={<Radio size={13} strokeWidth={1.75} className="text-[#10b981]" />}
            label="Trình chiếu máy HS này"
            disabled={isOffline}
            onClick={() => onExhibit(targetStudent)}
          />
          <div className="my-1 border-t" style={{ borderColor: 'var(--border-subtle)' }} />
        </>
      )}

      <Item
        icon={targetStudent.flags.isLocked ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
        label={targetStudent.flags.isLocked ? 'Mở khóa màn hình' : 'Khóa màn hình'}
        shortcut="Ctrl+L"
        onClick={() => onToggleLock(targetIds, !targetStudent.flags.isLocked)}
      />
      <Item
        icon={<WifiOff size={13} strokeWidth={1.75} />}
        label={targetStudent.flags.isInternetBlocked ? 'Mở lại Internet' : 'Chặn Internet (giữ LAN)'}
        onClick={() => onToggleNet(targetIds, !targetStudent.flags.isInternetBlocked)}
      />
      <Item
        icon={<VolumeX size={13} strokeWidth={1.75} />}
        label={targetStudent.flags.isAudioMuted ? 'Bật lại âm thanh' : 'Tắt tiếng loa (Mute)'}
        onClick={() => onToggleMute(targetIds, !targetStudent.flags.isAudioMuted)}
      />

      <div className="my-1 border-t" style={{ borderColor: 'var(--border-subtle)' }} />

      <Item
        icon={<Send size={13} strokeWidth={1.75} />}
        label={isMulti ? `Gửi file tới ${count} máy` : 'Gửi file riêng'}
        onClick={() => onSendFile(targetIds)}
      />
      <Item
        icon={<MessageSquare size={13} strokeWidth={1.75} />}
        label="Gửi tin nhắn"
        onClick={() => onSendMessage(targetIds)}
      />
      <Item
        icon={<ExternalLink size={13} strokeWidth={1.75} />}
        label="Mở ứng dụng / URL"
        onClick={() => onLaunchApp(targetIds)}
      />

      <div className="my-1 border-t" style={{ borderColor: 'var(--border-subtle)' }} />

      <Item
        icon={<Power size={13} strokeWidth={1.75} className="text-[#10b981]" />}
        label="Bật máy (Wake-on-LAN)"
        onClick={() => onWake(targetIds)}
      />
      <Item
        icon={<RotateCw size={13} strokeWidth={1.75} />}
        label="Khởi động lại"
        danger
        onClick={() => onRestart(targetIds)}
      />
      <Item
        icon={<Power size={13} strokeWidth={1.75} />}
        label="Tắt máy"
        danger
        onClick={() => onShutdown(targetIds)}
      />
    </div>
  );
};
