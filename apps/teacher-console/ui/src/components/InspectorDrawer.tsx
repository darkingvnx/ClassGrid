import React, { useEffect, useState } from 'react';
import {
  AlertTriangle,
  AppWindow,
  Check,
  ExternalLink,
  Hand,
  HardDrive,
  Lock,
  Monitor,
  Power,
  Radio,
  Send,
  ShieldAlert,
  Unlock,
  Usb,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  X,
} from 'lucide-react';
import { activeClassGridApi, type IClassGridBridge } from '../api';
import type { ChatMessageItem, LanTelemetrySnapshot, StudentNode } from '../api/types';
import { ThumbnailCanvas } from './ThumbnailCanvas';

interface InspectorDrawerProps {
  api?: IClassGridBridge;
  student: StudentNode | null;
  telemetry: LanTelemetrySnapshot;
  tick: number;
  fullScreenBroadcast: boolean;
  t: Record<string, string>;
  onClose: () => void;
  onRemoteControl: (student: StudentNode) => void;
  onToggleExhibit: (student: StudentNode) => void;
  onToggleLock: (student: StudentNode) => void;
  onToggleNet: (student: StudentNode) => void;
  onToggleUsb: (student: StudentNode) => void;
  onToggleMute: (student: StudentNode) => void;
  onLowerHand: (student: StudentNode) => void;
  onOpenLaunch: (student: StudentNode) => void;
  onWake: (student: StudentNode) => void;
}

export const InspectorDrawer: React.FC<InspectorDrawerProps> = ({
  api = activeClassGridApi,
  student,
  telemetry,
  tick,
  fullScreenBroadcast,
  t,
  onClose,
  onRemoteControl,
  onToggleExhibit,
  onToggleLock,
  onToggleNet,
  onToggleUsb,
  onToggleMute,
  onLowerHand,
  onOpenLaunch,
  onWake,
}) => {
  const [chatHistory, setChatHistory] = useState<ChatMessageItem[]>([]);
  const [chatInput, setChatInput] = useState('');

  useEffect(() => {
    if (!student) return;
    let active = true;
    api
      .getChatHistory(student.machineId)
      .then((items) => {
        if (active) setChatHistory(items);
      })
      .catch(() => {
        if (active) setChatHistory([]);
      });
    return () => {
      active = false;
    };
  }, [api, student?.machineId]);

  if (!student) return null;

  const isOffline = student.state === 'offline';
  const isExhibiting = telemetry.exhibitSourceId === student.machineId;
  const lowDisk = !isOffline && student.telemetry.diskFreeGb < 5;
  const highLoss = !isOffline && student.telemetry.packetLossPct > 2;

  const handleSendChat = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = chatInput.trim();
    if (!trimmed) return;
    try {
      const msg = await api.sendChatMessage(student.machineId, trimmed);
      setChatHistory((prev) => [...prev, msg]);
      setChatInput('');
    } catch {
      // Handled silently if backend unactivated
    }
  };

  return (
    <aside
      className="w-80 shrink-0 h-full flex flex-col border-l cg-motion-drawer overflow-hidden"
      style={{
        backgroundColor: 'var(--bg-surface)',
        borderColor: 'var(--border-subtle)',
      }}
    >
      {/* Header */}
      <div
        className="h-10 px-3 flex items-center justify-between border-b shrink-0"
        style={{ borderColor: 'var(--border-subtle)' }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <span
            className="w-2 h-2 rounded-full shrink-0"
            style={{ backgroundColor: isOffline ? 'var(--text-muted)' : 'var(--success)' }}
          />
          <span className="text-[13px] font-semibold font-mono cg-tabular">{student.hostname}</span>
          <span className="text-[12px] text-[var(--text-secondary)] truncate">{student.studentName}</span>
        </div>
        <button
          type="button"
          className="cg-btn cg-btn-ghost w-6 h-6 p-0"
          onClick={onClose}
          title="Esc"
        >
          <X size={14} strokeWidth={1.75} />
        </button>
      </div>

      {/* Scrollable Inspector Body */}
      <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-3 flex flex-col gap-3">
        {/* Live Preview */}
        <div
          className="rounded-[8px] overflow-hidden border"
          style={{ borderColor: 'var(--border-subtle)' }}
        >
          <div className="aspect-video w-full bg-[#0e1116]">
            <ThumbnailCanvas
              student={student}
              telemetry={telemetry}
              tick={tick}
              width={400}
              height={225}
              isLarge
              fullScreenBroadcast={fullScreenBroadcast}
            />
          </div>
          <div
            className="px-2 py-1.5 flex items-center gap-1.5 border-t text-[11px]"
            style={{
              backgroundColor: 'var(--bg-elevated)',
              borderColor: 'var(--border-subtle)',
              color: 'var(--text-secondary)',
            }}
            title={student.activeWindowTitle}
          >
            <AppWindow size={12} strokeWidth={1.75} className="shrink-0 text-[var(--text-muted)]" />
            <span className="truncate">{student.activeWindowTitle}</span>
          </div>
        </div>

        {/* Help Request Banner (F7) */}
        {student.flags.isHandRaised && (
          <div
            className="p-2 rounded-[6px] border flex items-start justify-between gap-2"
            style={{
              backgroundColor: 'var(--warning-soft)',
              borderColor: 'rgba(245, 158, 11, 0.35)',
            }}
          >
            <div className="flex items-start gap-1.5 min-w-0">
              <Hand size={14} strokeWidth={1.75} className="text-[#f59e0b] shrink-0 mt-0.5" />
              <div className="min-w-0">
                <div className="text-[11px] font-semibold text-[#f59e0b]">Yêu cầu trợ giúp</div>
                <div className="text-[12px] text-[var(--text-primary)] leading-snug">
                  {student.helpTopic || 'Học sinh đang giơ tay phát biểu'}
                </div>
              </div>
            </div>
            <button
              type="button"
              className="cg-btn h-6 px-2 text-[11px] shrink-0"
              onClick={() => onLowerHand(student)}
            >
              <Check size={11} strokeWidth={2} />
              {t.lowerHand}
            </button>
          </div>
        )}

        {/* Primary Action Pair: 1-to-1 Control & F1 Student Exhibit */}
        <div className="grid grid-cols-2 gap-1.5">
          {isOffline ? (
            <button
              type="button"
              className="cg-btn cg-btn-primary col-span-2"
              onClick={() => onWake(student)}
            >
              <Power size={14} strokeWidth={1.75} />
              <span>{t.wakeOnLan}</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                className="cg-btn cg-btn-primary"
                onClick={() => onRemoteControl(student)}
              >
                <Monitor size={14} strokeWidth={1.75} />
                <span>{t.remoteControl}</span>
              </button>
              <button
                type="button"
                className={isExhibiting ? 'cg-btn cg-btn-success-soft' : 'cg-btn'}
                onClick={() => onToggleExhibit(student)}
              >
                <Radio size={14} strokeWidth={1.75} className={isExhibiting ? 'cg-pulse-live' : ''} />
                <span>{isExhibiting ? t.stopExhibit : t.studentExhibit}</span>
              </button>
            </>
          )}
        </div>

        {/* Quick Controls Matrix */}
        {!isOffline && (
          <div className="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              className={student.flags.isLocked ? 'cg-btn cg-btn-danger-soft' : 'cg-btn'}
              onClick={() => onToggleLock(student)}
            >
              {student.flags.isLocked ? <Unlock size={13} strokeWidth={1.75} /> : <Lock size={13} strokeWidth={1.75} />}
              <span>{student.flags.isLocked ? t.unlock : t.lock}</span>
            </button>
            <button
              type="button"
              className={student.flags.isInternetBlocked ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
              onClick={() => onToggleNet(student)}
            >
              {student.flags.isInternetBlocked ? (
                <Wifi size={13} strokeWidth={1.75} />
              ) : (
                <WifiOff size={13} strokeWidth={1.75} />
              )}
              <span>{student.flags.isInternetBlocked ? t.unblockNet : t.blockNet}</span>
            </button>
            <button
              type="button"
              className={student.flags.isUsbStorageBlocked ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
              onClick={() => onToggleUsb(student)}
            >
              <Usb size={13} strokeWidth={1.75} />
              <span>{student.flags.isUsbStorageBlocked ? 'Mở USB' : 'Khóa USB'}</span>
            </button>
            <button
              type="button"
              className={student.flags.isAudioMuted ? 'cg-btn cg-btn-warning-soft' : 'cg-btn'}
              onClick={() => onToggleMute(student)}
            >
              {student.flags.isAudioMuted ? (
                <Volume2 size={13} strokeWidth={1.75} />
              ) : (
                <VolumeX size={13} strokeWidth={1.75} />
              )}
              <span>{student.flags.isAudioMuted ? t.unmuteAudio : t.muteAudio}</span>
            </button>
            <button
              type="button"
              className="cg-btn col-span-2"
              onClick={() => onOpenLaunch(student)}
            >
              <ExternalLink size={13} strokeWidth={1.75} />
              <span>{t.launchApp}</span>
            </button>
          </div>
        )}

        {/* Telemetry & Hardware Specs (select-text + tabular-nums) */}
        <div
          className="rounded-[8px] border p-2.5 flex flex-col gap-1.5"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <div className="flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
              {t.hardwareSpecs}
            </span>
            <span className="text-[11px] font-mono text-[var(--text-muted)] select-text">
              {student.studentCode}
            </span>
          </div>

          <div className="grid grid-cols-2 gap-x-2 gap-y-1 text-[11.5px] font-mono cg-tabular select-text">
            <div className="text-[var(--text-muted)]">IPv4</div>
            <div className="text-right text-[var(--text-primary)]">{student.ip}</div>

            <div className="text-[var(--text-muted)]">MAC</div>
            <div className="text-right text-[var(--text-primary)]">{student.mac}</div>

            <div className="text-[var(--text-muted)]">Agent RAM</div>
            <div className="text-right text-[#10b981]">
              {student.telemetry.ramUsedMb} MB / {Math.round(student.telemetry.ramTotalMb / 1024)} GB
            </div>

            <div className="text-[var(--text-muted)]">CPU / RTT</div>
            <div className="text-right text-[var(--text-primary)]">
              {student.telemetry.cpuPercent}% • {student.telemetry.rttMs}ms
            </div>

            <div className="text-[var(--text-muted)]">NIC / Loss</div>
            <div className={`text-right ${highLoss ? 'text-[#ef4444] font-semibold' : 'text-[var(--text-primary)]'}`}>
              {student.telemetry.linkSpeedMbps}M • {student.telemetry.packetLossPct}%
            </div>

            <div className="text-[var(--text-muted)] flex items-center gap-1">
              <HardDrive size={11} strokeWidth={1.75} />
              <span>Ổ C trống</span>
            </div>
            <div className={`text-right ${lowDisk ? 'text-[#f59e0b] font-semibold' : 'text-[var(--text-primary)]'}`}>
              {student.telemetry.diskFreeGb} / {student.telemetry.diskTotalGb} GB
            </div>

            <div className="text-[var(--text-muted)]">Relay / Nhóm</div>
            <div className="text-right text-[var(--text-secondary)]">
              {student.relayRole} • {student.groupTag === 'De_A_Le' ? 'Đề A' : 'Đề B'}
            </div>
          </div>
        </div>

        {/* 1-to-1 Direct Chat (F7) */}
        <div
          className="rounded-[8px] border p-2.5 flex flex-col gap-2"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
            {t.quickChat}
          </span>
          <div className="max-h-24 overflow-y-auto cg-scroll flex flex-col gap-1.5 select-text">
            {chatHistory.length === 0 ? (
              <span className="text-[11.5px] text-[var(--text-muted)]">
                Chưa có tin nhắn với {student.hostname}.
              </span>
            ) : (
              chatHistory.map((m) => (
                <div
                  key={m.id}
                  className="px-2 py-1 rounded-[6px] text-[11.5px] border"
                  style={{
                    backgroundColor: 'var(--bg-surface)',
                    borderColor: 'var(--border-subtle)',
                  }}
                >
                  <div className="text-[10.5px] font-medium text-[var(--text-muted)]">{m.senderName}</div>
                  <div className="text-[var(--text-primary)]">{m.text}</div>
                </div>
              ))
            )}
          </div>
          <form onSubmit={handleSendChat} className="flex items-center gap-1.5">
            <input
              type="text"
              value={chatInput}
              onChange={(e) => setChatInput(e.target.value)}
              placeholder={t.chatPlaceholder}
              className="cg-input flex-1 min-w-0 select-text"
              disabled={isOffline}
            />
            <button type="submit" className="cg-btn cg-btn-primary px-2" disabled={isOffline || !chatInput.trim()}>
              <Send size={13} strokeWidth={1.75} />
            </button>
          </form>
        </div>

        {/* Security & ETW/DNS Blocked Logs */}
        <div
          className="rounded-[8px] border p-2.5 flex flex-col gap-2"
          style={{
            backgroundColor: 'var(--bg-elevated)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <div className="flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
              {t.blockedLogs}
            </span>
            <span className="text-[11px] font-mono cg-tabular text-[var(--text-muted)]">
              {student.recentLogs.length}
            </span>
          </div>
          {student.recentLogs.length === 0 ? (
            <span className="text-[11.5px] text-[var(--text-muted)]">{t.noBlockedLogs}</span>
          ) : (
            <div className="flex flex-col gap-1.5 select-text">
              {student.recentLogs.map((log) => (
                <div
                  key={log.id}
                  className="p-2 rounded-[6px] border flex items-start gap-2"
                  style={{
                    backgroundColor: 'var(--bg-surface)',
                    borderColor: 'rgba(239, 68, 68, 0.25)',
                  }}
                >
                  {log.type === 'app_etw' ? (
                    <ShieldAlert size={13} strokeWidth={1.75} className="text-[#ef4444] shrink-0 mt-0.5" />
                  ) : (
                    <AlertTriangle size={13} strokeWidth={1.75} className="text-[#f59e0b] shrink-0 mt-0.5" />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="text-[11.5px] font-mono text-[var(--text-primary)] break-all">
                      {log.target}
                    </div>
                    <div className="text-[11px] text-[var(--text-secondary)]">{log.reason}</div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </aside>
  );
};
