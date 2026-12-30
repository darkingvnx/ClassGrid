import React, { useEffect, useRef, useState } from 'react';
import { CheckCircle2, Copy, FolderOutput, KeyRound, Lock, ShieldCheck, Upload, X } from 'lucide-react';
import type { LicenseStatus } from '../api/types';

export interface CommercialSetupPayload {
  classroomId: string;
  classroomPassphrase: string;
  uninstallPassword: string;
  licenseToken: string;
}

interface FirstRunSetupModalProps {
  open: boolean;
  license: LicenseStatus | null;
  hwidCode?: string;
  onCopyHwid?: () => void;
  onExportStudentDeploy?: () => Promise<void>;
  onSave: (payload: CommercialSetupPayload) => Promise<void>;
  onClose: () => void;
}

export const FirstRunSetupModal: React.FC<FirstRunSetupModalProps> = ({
  open,
  license,
  hwidCode,
  onCopyHwid,
  onExportStudentDeploy,
  onSave,
  onClose,
}) => {
  const [classroomId, setClassroomId] = useState(license?.classroomId ?? 'LAB-01');
  const [passphrase, setPassphrase] = useState('');
  const [uninstallPwd, setUninstallPwd] = useState('');
  const [licenseToken, setLicenseToken] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [exporting, setExporting] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setClassroomId(license?.classroomId ?? 'LAB-01');
      setError(null);
    }
  }, [open, license?.classroomId]);

  if (!open) return null;

  const handleLoadLicenseFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const content = String(reader.result ?? '').trim();
      setLicenseToken(content);
      setError(null);
    };
    reader.readAsText(file);
    e.target.value = '';
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!classroomId.trim()) {
      setError('Vui lòng nhập mã phòng máy (ví dụ: LAB-01).');
      return;
    }
    if (passphrase.trim().length > 0 && passphrase.trim().length < 8) {
      setError('Mật khẩu mã hóa phòng máy (Noise PSK) phải tối thiểu 8 ký tự.');
      return;
    }
    if (uninstallPwd.trim().length > 0 && uninstallPwd.trim().length < 8) {
      setError('Mật khẩu gỡ cài đặt (Argon2id) nên tối thiểu 8 ký tự để chống đoán.');
      return;
    }
    if (licenseToken.trim().length > 0 && !licenseToken.trim().startsWith('CG1.')) {
      setError('Mã bản quyền Offline phải đúng định dạng CG1.<payload>.<ed25519_sig>.');
      return;
    }
    setError(null);
    setSaving(true);
    try {
      await onSave({
        classroomId: classroomId.trim().toUpperCase(),
        classroomPassphrase: passphrase.trim(),
        uninstallPassword: uninstallPwd.trim(),
        licenseToken: licenseToken.trim(),
      });
      onClose();
    } catch (err) {
      setError(typeof err === 'string' ? err : err instanceof Error ? err.message : 'Lưu cấu hình thất bại.');
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55" onMouseDown={onClose}>
      <form
        onSubmit={handleSubmit}
        onMouseDown={(e) => e.stopPropagation()}
        className="w-[560px] max-w-[95vw] rounded-[10px] border p-4 flex flex-col gap-3"
        style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }}
      >
        <div className="flex items-center justify-between border-b pb-2.5" style={{ borderColor: 'var(--border-subtle)' }}>
          <div className="flex items-center gap-2">
            <ShieldCheck size={16} strokeWidth={1.75} className="text-[#10b981]" />
            <h3 className="text-[14px] font-semibold tracking-[-0.01em]">
              Thiết lập Bảo mật & Kích hoạt Bản quyền Offline
            </h3>
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-6 h-6 p-0" onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        {license && (
          <div
            className="p-2.5 rounded-[8px] border flex items-center justify-between text-[12px]"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            <div className="flex items-center gap-2 min-w-0">
              <CheckCircle2
                size={14}
                strokeWidth={1.75}
                className={license.valid ? 'text-[#10b981] shrink-0' : 'text-[#f59e0b] shrink-0'}
              />
              <div className="min-w-0">
                <div className="font-medium truncate">{license.org}</div>
                <div className="text-[11px] font-mono cg-tabular text-[var(--text-secondary)]">
                  {license.licId} • {license.edition} • HWID {license.hwidMatchScore} • {license.maxSeats} máy
                </div>
              </div>
            </div>
            <span className="px-2 py-0.5 rounded-[4px] text-[10.5px] font-mono bg-[#10b981]/15 text-[#10b981] shrink-0">
              DPAPI SEALED
            </span>
          </div>
        )}

        {hwidCode && (
          <div
            className="p-2.5 rounded-[8px] border flex items-center justify-between gap-2 text-[11.5px]"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)' }}
          >
            <div className="min-w-0">
              <div className="text-[10.5px] font-medium text-[var(--text-secondary)]">
                Mã phần cứng máy Giáo viên (gửi cho nhà cung cấp để cấp Key khóa máy):
              </div>
              <div className="font-mono text-[11px] truncate select-text text-[var(--text-primary)] mt-0.5">
                {hwidCode}
              </div>
            </div>
            <button
              type="button"
              className="cg-btn h-7 px-2 text-[11.5px] shrink-0"
              onClick={onCopyHwid}
            >
              <Copy size={12} />
              <span>Copy HWID</span>
            </button>
          </div>
        )}

        <div className="flex flex-col gap-2.5 text-[12.5px]">
          <div className="grid grid-cols-2 gap-2.5">
            <label className="flex flex-col gap-1">
              <span className="text-[11.5px] font-medium text-[var(--text-secondary)]">
                Mã phòng máy (F13 Cô lập LAN)
              </span>
              <input
                type="text"
                value={classroomId}
                onChange={(e) => setClassroomId(e.target.value)}
                placeholder="LAB-01"
                className="cg-input font-mono select-text"
              />
            </label>

            <label className="flex flex-col gap-1">
              <span className="text-[11.5px] font-medium text-[var(--text-secondary)] inline-flex items-center gap-1">
                <Lock size={11} />
                Mật khẩu gỡ Agent (Argon2id)
              </span>
              <input
                type="password"
                value={uninstallPwd}
                onChange={(e) => setUninstallPwd(e.target.value)}
                placeholder="Để trống nếu giữ nguyên"
                className="cg-input select-text"
              />
            </label>
          </div>

          <label className="flex flex-col gap-1">
            <span className="text-[11.5px] font-medium text-[var(--text-secondary)]">
              Khóa mã hóa LAN nội bộ (Noise_XXpsk3 — Lưu bằng Windows DPAPI)
            </span>
            <input
              type="password"
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              placeholder="Tối thiểu 8 ký tự (ví dụ: Lab01#ClassGrid2026!)"
              className="cg-input select-text"
            />
          </label>

          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between">
              <span className="text-[11.5px] font-medium text-[var(--text-secondary)] inline-flex items-center gap-1">
                <KeyRound size={11} />
                Key bản quyền Offline (.cglic — Xác thực Ed25519 nhúng cứng)
              </span>
              <button
                type="button"
                className="cg-btn h-6 px-2 text-[11px]"
                onClick={() => fileInputRef.current?.click()}
              >
                <Upload size={11} />
                <span>Chọn file .cglic...</span>
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept=".cglic,.txt"
                onChange={handleLoadLicenseFile}
                className="hidden"
              />
            </div>
            <textarea
              rows={2}
              value={licenseToken}
              onChange={(e) => setLicenseToken(e.target.value)}
              placeholder="Bấm 'Chọn file .cglic...' hoặc dán chuỗi CG1.... vào đây"
              className="w-full p-2 rounded-[6px] font-mono text-[11.5px] border outline-none select-text"
              style={{
                backgroundColor: 'var(--bg-base)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-primary)',
              }}
            />
          </div>
        </div>

        {error && (
          <div
            className="px-2.5 py-1.5 rounded-[6px] border text-[12px] text-[#ef4444]"
            style={{ backgroundColor: 'var(--danger-soft)', borderColor: 'rgba(239,68,68,0.35)' }}
          >
            {error}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t" style={{ borderColor: 'var(--border-subtle)' }}>
          {onExportStudentDeploy ? (
            <button
              type="button"
              className="cg-btn text-[11.5px]"
              disabled={exporting || saving}
              onClick={async () => {
                setError(null);
                setExporting(true);
                try {
                  await onExportStudentDeploy();
                } catch (err) {
                  setError(typeof err === 'string' ? err : err instanceof Error ? err.message : 'Xuất gói cài thất bại.');
                } finally {
                  setExporting(false);
                }
              }}
            >
              <FolderOutput size={13} />
              <span>{exporting ? 'Đang xuất...' : 'Xuất file cài Máy Học sinh (0 lệnh)'}</span>
            </button>
          ) : (
            <span className="text-[11px] text-[var(--text-muted)]">
              Lưu tại %LOCALAPPDATA%\ClassGrid\secrets.dpapi
            </span>
          )}
          <div className="flex gap-2">
            <button type="button" className="cg-btn" onClick={onClose} disabled={saving}>
              Đóng
            </button>
            <button type="submit" className="cg-btn cg-btn-primary" disabled={saving}>
              {saving ? 'Đang lưu...' : 'Lưu & Mã hóa DPAPI'}
            </button>
          </div>
        </div>
      </form>
    </div>
  );
};
