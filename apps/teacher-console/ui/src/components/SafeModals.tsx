import React, { useState } from 'react';
import {
  AlertTriangle,
  BarChart3,
  ClipboardCheck,
  Download,
  ExternalLink,
  Keyboard,
  MessageSquare,
  Monitor,
  Radio,
  Send,
  Volume2,
  X,
} from 'lucide-react';
import type {
  AttendanceRecord,
  BroadcastConfig,
  LanTelemetrySnapshot,
  MonitorInfo,
  QuickPollState,
  StudentNode,
} from '../api/types';
import { ThumbnailCanvas } from './ThumbnailCanvas';

/* ============================================================================
 * 1. SAFE GUARD CONFIRMATION DIALOG (Danger action guard)
 * ============================================================================ */
export interface ConfirmDialogState {
  title: string;
  description: string;
  affectedCount: number;
  confirmLabel: string;
  tone: 'danger' | 'warning';
  onConfirm: () => void;
}

export const SafeConfirmModal: React.FC<{
  dialog: ConfirmDialogState | null;
  onClose: () => void;
}> = ({ dialog, onClose }) => {
  if (!dialog) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55"
      onMouseDown={onClose}
    >
      <div
        className="w-[420px] max-w-[92vw] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{
          backgroundColor: 'var(--bg-elevated)',
          borderColor: 'var(--border-strong)',
        }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-start gap-2.5">
          <div
            className="w-8 h-8 rounded-[6px] flex items-center justify-center shrink-0"
            style={{
              backgroundColor: dialog.tone === 'danger' ? 'var(--danger-soft)' : 'var(--warning-soft)',
              color: dialog.tone === 'danger' ? 'var(--danger)' : 'var(--warning)',
            }}
          >
            <AlertTriangle size={16} strokeWidth={1.75} />
          </div>
          <div className="min-w-0 flex-1">
            <h3 className="text-[14px] font-semibold tracking-[-0.01em] text-[var(--text-primary)]">
              {dialog.title}
            </h3>
            <p className="mt-1 text-[12.5px] text-[var(--text-secondary)] leading-relaxed">
              {dialog.description}
            </p>
            <div
              className="mt-2 inline-flex items-center gap-1.5 px-2 py-0.5 rounded-[4px] text-[11px] font-mono cg-tabular border"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-primary)',
              }}
            >
              <span>Phạm vi ảnh hưởng:</span>
              <strong className={dialog.tone === 'danger' ? 'text-[#ef4444]' : 'text-[#f59e0b]'}>
                {dialog.affectedCount} máy
              </strong>
            </div>
          </div>
        </div>

        <div className="flex items-center justify-end gap-2 pt-1 border-t" style={{ borderColor: 'var(--border-subtle)' }}>
          <button type="button" className="cg-btn" onClick={onClose}>
            Hủy bỏ
          </button>
          <button
            type="button"
            className={dialog.tone === 'danger' ? 'cg-btn cg-btn-danger' : 'cg-btn cg-btn-warning-soft'}
            onClick={() => {
              dialog.onConfirm();
              onClose();
            }}
          >
            {dialog.confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * 2. BROADCAST CONFIGURATION MODAL (Monitor, Transport, F2 Audio, F3 PiP)
 * ============================================================================ */
export const BroadcastConfigModal: React.FC<{
  open: boolean;
  monitors: MonitorInfo[];
  config: BroadcastConfig;
  isBroadcasting: boolean;
  onChange: (next: BroadcastConfig) => void;
  onStart: () => void;
  onStop: () => void;
  onClose: () => void;
}> = ({ open, monitors, config, isBroadcasting, onChange, onStart, onStop, onClose }) => {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55" onMouseDown={onClose}>
      <div
        className="w-[460px] max-w-[92vw] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b pb-2.5" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="flex items-center gap-2">
            <Radio size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            <h3 className="text-[14px] font-semibold tracking-[-0.01em]">Cấu hình Trình chiếu 1→80</h3>
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-6 h-6 p-0" onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        <div className="flex flex-col gap-2.5 text-[12.5px]">
          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-[var(--text-secondary)]">Nguồn màn hình phát (DXGI)</span>
            <select
              value={config.monitorId}
              onChange={(e) => onChange({ ...config, monitorId: e.target.value })}
              className="cg-input"
            >
              {monitors.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} ({Math.round(m.dpiScale * 100)}% DPI)
                </option>
              ))}
            </select>
          </label>

          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-[var(--text-secondary)]">Chế độ truyền tải LAN</span>
            <select
              value={config.transport}
              onChange={(e) =>
                onChange({ ...config, transport: e.target.value as BroadcastConfig['transport'] })
              }
              className="cg-input"
            >
              <option value="auto">Tự động (Auto Probe: Multicast+FEC → Fallback Relay K=5)</option>
              <option value="force_multicast">Ép UDP Multicast + Reed-Solomon FEC (4.6 Mbps)</option>
              <option value="force_relay_tree">Ép Cây phân cấp Relay Tree K=5 (Switch thường)</option>
            </select>
          </label>

          <div
            className="grid grid-cols-2 gap-2 p-2.5 rounded-[8px] border"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={config.sharpTextMode}
                onChange={(e) => onChange({ ...config, sharpTextMode: e.target.checked })}
              />
              <span>Ultra-Sharp Text (Code)</span>
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={Boolean(config.includeAudio)}
                onChange={(e) => onChange({ ...config, includeAudio: e.target.checked })}
              />
              <span className="inline-flex items-center gap-1">
                <Volume2 size={12} strokeWidth={1.75} />
                Kèm Âm thanh (F2 Opus)
              </span>
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={!config.fullScreenOnStudent}
                onChange={(e) => onChange({ ...config, fullScreenOnStudent: !e.target.checked })}
              />
              <span>Cửa sổ PiP (F3 — vừa xem vừa code)</span>
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={config.lockStudentInput}
                onChange={(e) => onChange({ ...config, lockStudentInput: e.target.checked })}
              />
              <span>Khóa chuột/phím khi chiếu</span>
            </label>
          </div>
        </div>

        <div className="flex items-center justify-end gap-2 pt-2 border-t" style={{ borderColor: 'var(--border-subtle)' }}>
          <button type="button" className="cg-btn" onClick={onClose}>
            Đóng
          </button>
          {isBroadcasting ? (
            <button
              type="button"
              className="cg-btn cg-btn-danger"
              onClick={() => {
                onStop();
                onClose();
              }}
            >
              Dừng trình chiếu
            </button>
          ) : (
            <button
              type="button"
              className="cg-btn cg-btn-primary"
              onClick={() => {
                onStart();
                onClose();
              }}
            >
              Bắt đầu phát (F5)
            </button>
          )}
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * 3. ATTENDANCE MODAL (F5 — UTF-8 BOM CSV Export)
 * ============================================================================ */
export const AttendanceModal: React.FC<{
  open: boolean;
  records: AttendanceRecord[];
  totalCount: number;
  onStartSession: (title: string) => void;
  onClose: () => void;
}> = ({ open, records, totalCount, onStartSession, onClose }) => {
  const [title, setTitle] = useState('Tiết 1-2 • Thực hành Thuật toán (11A1)');
  if (!open) return null;

  const exportCsv = () => {
    const header = 'STT,May,MaHS,HoTen,Lop,ThoiGian\n';
    const rows = records
      .map(
        (r, i) =>
          `${i + 1},${r.hostname},${r.studentCode},"${r.studentName}",${r.className},${new Date(
            r.signedInAt
          ).toLocaleTimeString('vi-VN')}`
      )
      .join('\n');
    const blob = new Blob(['\uFEFF' + header + rows], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `ClassGrid_DiemDanh_${new Date().toISOString().slice(0, 10)}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55" onMouseDown={onClose}>
      <div
        className="w-[620px] max-w-[94vw] max-h-[82vh] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b pb-2.5" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="flex items-center gap-2">
            <ClipboardCheck size={15} strokeWidth={1.75} className="text-[#10b981]" />
            <h3 className="text-[14px] font-semibold">Điểm danh đầu giờ (F5 Attendance)</h3>
            <span className="px-1.5 py-0.5 rounded-[4px] text-[11px] font-mono cg-tabular bg-[#10b981]/15 text-[#10b981]">
              {records.length}/{totalCount} đã điểm danh
            </span>
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-6 h-6 p-0" onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        <div className="flex items-center gap-2">
          <input
            type="text"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            className="cg-input flex-1 select-text"
          />
          <button type="button" className="cg-btn cg-btn-primary" onClick={() => onStartSession(title)}>
            Gửi Form Điểm danh
          </button>
          <button type="button" className="cg-btn" onClick={exportCsv}>
            <Download size={13} strokeWidth={1.75} />
            <span>Xuất CSV</span>
          </button>
        </div>

        <div
          className="flex-1 min-h-0 overflow-y-auto cg-scroll rounded-[8px] border select-text"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <table className="w-full text-left border-collapse text-[12px]">
            <thead>
              <tr
                className="border-b text-[11px] text-[var(--text-muted)] font-mono"
                style={{ borderColor: 'var(--border-subtle)' }}
              >
                <th className="py-1.5 px-2.5">Máy</th>
                <th className="py-1.5 px-2.5">Mã HS</th>
                <th className="py-1.5 px-2.5">Họ và tên</th>
                <th className="py-1.5 px-2.5">Lớp</th>
                <th className="py-1.5 px-2.5 text-right">Giờ ký tên</th>
              </tr>
            </thead>
            <tbody>
              {records.slice(0, 40).map((r) => (
                <tr
                  key={r.machineId}
                  className="border-b last:border-b-0"
                  style={{ borderColor: 'var(--border-subtle)' }}
                >
                  <td className="py-1.5 px-2.5 font-mono cg-tabular">{r.hostname}</td>
                  <td className="py-1.5 px-2.5 font-mono cg-tabular text-[var(--text-secondary)]">{r.studentCode}</td>
                  <td className="py-1.5 px-2.5 font-medium">{r.studentName}</td>
                  <td className="py-1.5 px-2.5 text-[var(--text-secondary)]">{r.className}</td>
                  <td className="py-1.5 px-2.5 text-right font-mono cg-tabular text-[var(--text-muted)]">
                    {new Date(r.signedInAt).toLocaleTimeString('vi-VN')}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * 4. QUICK POLL MODAL (F9 — Live 80-student response bars)
 * ============================================================================ */
export const QuickPollModal: React.FC<{
  open: boolean;
  poll: QuickPollState | null;
  onLaunch: (question: string, options: string[]) => void;
  onClose: () => void;
}> = ({ open, poll, onLaunch, onClose }) => {
  const [question, setQuestion] = useState('Độ phức tạp của thuật toán Tìm kiếm nhị phân (Binary Search) là bao nhiêu?');
  const [optText, setOptText] = useState('O(n)\nO(log n)\nO(n log n)\nO(1)');
  if (!open) return null;

  const handleLaunch = () => {
    const opts = optText
      .split('\n')
      .map((s) => s.trim())
      .filter(Boolean);
    if (question.trim() && opts.length >= 2) {
      onLaunch(question.trim(), opts);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55" onMouseDown={onClose}>
      <div
        className="w-[500px] max-w-[92vw] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b pb-2.5" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="flex items-center gap-2">
            <BarChart3 size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            <h3 className="text-[14px] font-semibold">Khảo sát nhanh (F9 Quick Poll)</h3>
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-6 h-6 p-0" onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        <div className="flex flex-col gap-2">
          <input
            type="text"
            value={question}
            onChange={(e) => setQuestion(e.target.value)}
            className="cg-input select-text"
            placeholder="Nhập câu hỏi nhanh..."
          />
          <textarea
            rows={4}
            value={optText}
            onChange={(e) => setOptText(e.target.value)}
            className="w-full p-2 rounded-[6px] text-[12.5px] font-mono border outline-none select-text"
            style={{
              backgroundColor: 'var(--bg-base)',
              borderColor: 'var(--border-subtle)',
              color: 'var(--text-primary)',
            }}
          />
          <div className="flex justify-end">
            <button type="button" className="cg-btn cg-btn-primary" onClick={handleLaunch}>
              Phát câu hỏi tới cả lớp
            </button>
          </div>
        </div>

        {poll && (
          <div
            className="p-3 rounded-[8px] border flex flex-col gap-2"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-medium truncate">{poll.question}</span>
              <span className="font-mono cg-tabular text-[11px] text-[#10b981] shrink-0">
                {poll.totalResponses} phản hồi
              </span>
            </div>
            {poll.options.map((opt) => (
              <div key={opt.label} className="flex flex-col gap-1">
                <div className="flex items-center justify-between text-[11.5px] font-mono cg-tabular">
                  <span>{opt.label}</span>
                  <span className="text-[var(--text-secondary)]">
                    {opt.votes} ({opt.percent}%)
                  </span>
                </div>
                <div className="h-1.5 w-full rounded-full overflow-hidden" style={{ backgroundColor: 'var(--bg-elevated)' }}>
                  <div
                    className="h-full bg-[#3b82f6] cg-motion-drawer"
                    style={{ width: `${opt.percent}%` }}
                  />
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};

/* ============================================================================
 * 5. REMOTE LAUNCH URL / APP MODAL (F12) & BROADCAST MESSAGE MODAL
 * ============================================================================ */
export const QuickInputModal: React.FC<{
  mode: 'launch' | 'message' | null;
  targetCount: number;
  onSubmit: (value: string, extra?: 'interactive' | 'silent_system') => void;
  onClose: () => void;
}> = ({ mode, targetCount, onSubmit, onClose }) => {
  const [val, setVal] = useState('');
  const [execMode, setExecMode] = useState<'interactive' | 'silent_system'>('interactive');

  React.useEffect(() => {
    if (mode === 'launch') {
      setVal('https://lms.school.edu.vn/thi-giua-ky');
    } else if (mode === 'message') {
      setVal('Các em lưu bài vào Desktop\\BaiNop trước khi nộp bài nhé!');
    }
  }, [mode]);

  if (!mode) return null;
  const isLaunch = mode === 'launch';

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55" onMouseDown={onClose}>
      <div
        className="w-[440px] max-w-[92vw] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b pb-2" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="flex items-center gap-2">
            {isLaunch ? (
              <ExternalLink size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            ) : (
              <MessageSquare size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            )}
            <h3 className="text-[14px] font-semibold">
              {isLaunch ? 'Mở đồng loạt Ứng dụng / URL (F12)' : 'Gửi thông báo tới máy học sinh'}
            </h3>
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-6 h-6 p-0" onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        <input
          type="text"
          value={val}
          onChange={(e) => setVal(e.target.value)}
          placeholder={isLaunch ? 'https://... hoặc C:\\Program Files\\...' : 'Nội dung thông báo...'}
          className="cg-input w-full select-text"
        />

        {isLaunch && (
          <div className="flex items-center gap-3 text-[12px]">
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="radio"
                checked={execMode === 'interactive'}
                onChange={() => setExecMode('interactive')}
              />
              <span>Mở trên màn hình HS (User Session)</span>
            </label>
            <label className="flex items-center gap-1.5 cursor-pointer">
              <input
                type="radio"
                checked={execMode === 'silent_system'}
                onChange={() => setExecMode('silent_system')}
              />
              <span>Chạy ngầm (SYSTEM)</span>
            </label>
          </div>
        )}

        <div className="flex items-center justify-between pt-2 border-t" style={{ borderColor: 'var(--border-subtle)' }}>
          <span className="text-[11px] font-mono cg-tabular text-[var(--text-muted)]">
            Đích: {targetCount} máy
          </span>
          <div className="flex gap-2">
            <button type="button" className="cg-btn" onClick={onClose}>
              Hủy
            </button>
            <button
              type="button"
              className="cg-btn cg-btn-primary"
              onClick={() => {
                if (val.trim()) {
                  onSubmit(val.trim(), execMode);
                  onClose();
                }
              }}
            >
              <Send size={13} strokeWidth={1.75} />
              <span>Thực hiện</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * 6. 1-TO-1 REMOTE CONTROL MODAL (with Letterbox C6 + Ctrl+Alt+Del)
 * ============================================================================ */
export const RemoteControlModal: React.FC<{
  student: StudentNode | null;
  telemetry: LanTelemetrySnapshot;
  tick: number;
  onSendCtrlAltDel: (machineId: string) => void;
  onClose: () => void;
}> = ({ student, telemetry, tick, onSendCtrlAltDel, onClose }) => {
  const [cursor, setCursor] = useState({ x: 0.5, y: 0.5 });
  const [clicks, setClicks] = useState(0);

  if (!student) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70" onMouseDown={onClose}>
      <div
        className="w-[860px] max-w-[95vw] rounded-[10px] border overflow-hidden flex flex-col"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-strong)' }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div
          className="h-10 px-3 flex items-center justify-between border-b"
          style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <Monitor size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            <span className="text-[13px] font-semibold font-mono">{student.hostname}</span>
            <span className="text-[12px] text-[var(--text-secondary)]">
              {student.studentName} • {student.ip}
            </span>
            <span className="px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono cg-tabular bg-[#10b981]/15 text-[#10b981]">
              Noise_XXpsk3 • RTT {student.telemetry.rttMs}ms
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              className="cg-btn"
              onClick={() => onSendCtrlAltDel(student.machineId)}
            >
              <Keyboard size={13} strokeWidth={1.75} />
              <span>Gửi Ctrl+Alt+Del (SAS)</span>
            </button>
            <button type="button" className="cg-btn cg-btn-ghost w-7 h-7 p-0" onClick={onClose}>
              <X size={14} />
            </button>
          </div>
        </div>

        <div className="p-3 bg-[#090b0e] flex items-center justify-center">
          <div className="w-full max-w-[820px] aspect-video rounded-[6px] overflow-hidden border border-[var(--border-strong)] cursor-crosshair">
            <ThumbnailCanvas
              student={student}
              telemetry={telemetry}
              tick={tick}
              width={800}
              height={450}
              isLarge
              onPointerMoveNorm={(x, y) => setCursor({ x, y })}
              onPointerClickNorm={(x, y) => {
                setCursor({ x, y });
                setClicks((c) => c + 1);
              }}
            />
          </div>
        </div>

        <div
          className="h-7 px-3 flex items-center justify-between border-t text-[11px] font-mono cg-tabular text-[var(--text-secondary)]"
          style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }}
        >
          <span>Letterbox Viewport (C6) • 1920×1080 → Aspect Preserved</span>
          <span>
            SendInput norm: ({cursor.x.toFixed(3)}, {cursor.y.toFixed(3)}) • Events sent: {clicks}
          </span>
        </div>
      </div>
    </div>
  );
};
