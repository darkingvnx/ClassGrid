import React, { useState } from 'react';
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Download,
  FolderDown,
  HardDrive,
  KeyRound,
  Network,
  RefreshCw,
  Send,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Upload,
  Usb,
  Wifi,
} from 'lucide-react';
import type {
  AppBlockPolicy,
  FileTransferJob,
  LanDiagnosticResult,
  LicenseStatus,
  NetworkAdapterItem,
  OfflineUpdateInfo,
  PolicyPreset,
  StudentNode,
  WebBlockPolicy,
} from '../api/types';

/* ============================================================================
 * 1. POLICY & EXAM WORKSPACE (Web WFP/DNS, App ETW, C4 Presets, F10 USB/Clipboard)
 * ============================================================================ */
export const PolicyWorkspace: React.FC<{
  presets: PolicyPreset[];
  selectedIds: string[];
  onlineCount: number;
  onApplyPreset: (presetId: string) => void;
  onApplyAppPolicy: (policy: AppBlockPolicy) => void;
  onApplyWebPolicy: (policy: WebBlockPolicy) => void;
  onToggleExamHardware: (blockUsb: boolean, clearClipboard: boolean) => void;
}> = ({
  presets,
  selectedIds,
  onlineCount,
  onApplyPreset,
  onApplyAppPolicy,
  onApplyWebPolicy,
  onToggleExamHardware,
}) => {
  const [activePresetId, setActivePresetId] = useState<string>(presets[0]?.id ?? 'normal_teaching');
  const [blockAllInternet, setBlockAllInternet] = useState(false);
  const [webMode, setWebMode] = useState<'blacklist' | 'whitelist'>('blacklist');
  const [domainsText, setDomainsText] = useState('*.facebook.com\n*.tiktok.com\n*.youtube.com');
  const [appMode, setAppMode] = useState<'blacklist' | 'exam_whitelist'>('blacklist');
  const [appsText, setAppsText] = useState('chrome.exe\ngarena.exe\nvalorant.exe\ntelegram.exe');
  const [blockUsb, setBlockUsb] = useState(false);
  const [blockTemp, setBlockTemp] = useState(true);
  const [blockAdmin, setBlockAdmin] = useState(true);

  const scopeLabel = selectedIds.length > 0 ? `${selectedIds.length} máy đang chọn` : `Toàn lớp (${onlineCount} máy)`;

  return (
    <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-4 flex flex-col gap-4">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-[14px] font-semibold tracking-[-0.01em]">
            Chặn Ứng dụng (ETW), Lọc Web (WFP / DNS) & Chế độ Thi cử
          </h2>
          <p className="text-[12px] text-[var(--text-secondary)]">
            Phạm vi áp dụng: <span className="font-mono cg-tabular text-[var(--text-primary)]">{scopeLabel}</span> — Đã bật cơ chế C1 Rollback Journal tự nhả chặn nếu mất kết nối.
          </p>
        </div>
      </div>

      {/* C4 Policy Presets (Loaded from classGridApi.getPolicyPresets) */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
        {presets.map((p) => {
          const active = activePresetId === p.id;
          return (
            <div
              key={p.id}
              className="p-3 rounded-[8px] border flex flex-col justify-between gap-2.5 cg-motion-fast"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: active ? 'var(--accent)' : 'var(--border-subtle)',
              }}
            >
              <div>
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-semibold">{p.name}</span>
                  {active && (
                    <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-mono bg-[#3b82f6]/15 text-[#3b82f6]">
                      ACTIVE
                    </span>
                  )}
                </div>
                <p className="mt-1 text-[12px] text-[var(--text-secondary)] leading-snug">{p.description}</p>
              </div>
              <div className="flex items-center justify-between pt-2 border-t" style={{ borderColor: 'var(--border-subtle)' }}>
                <div className="flex items-center gap-1.5 text-[10.5px] font-mono text-[var(--text-muted)]">
                  <span>{p.blockAllInternet ? 'WFP-OFFLINE' : p.webMode.toUpperCase()}</span>
                  {p.blockUsbStorage && <span>• USB-LOCK</span>}
                </div>
                <button
                  type="button"
                  className={active ? 'cg-btn cg-btn-primary h-7' : 'cg-btn h-7'}
                  onClick={() => {
                    setActivePresetId(p.id);
                    setBlockAllInternet(p.blockAllInternet);
                    setWebMode(p.webMode);
                    setAppMode(p.appMode);
                    setBlockUsb(p.blockUsbStorage);
                    setBlockAdmin(p.blockAdminTools);
                    onApplyPreset(p.id);
                  }}
                >
                  Áp dụng
                </button>
              </div>
            </div>
          );
        })}
      </div>

      {/* Two-Column Detailed Policy Editors */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        {/* Web WFP & Local DNS Filter */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-3"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Wifi size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
              <span className="text-[13px] font-semibold">Mạng Internet & Lọc Tên miền (WFP + Local DNS)</span>
            </div>
          </div>

          <label className="flex items-center justify-between p-2 rounded-[6px] border cursor-pointer" style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }}>
            <div>
              <div className="text-[12.5px] font-medium">Cắt toàn bộ Internet (Giữ nguyên LAN phòng máy)</div>
              <div className="text-[11px] text-[var(--text-secondary)]">Chặn cổng TCP/UDP ngoài subnet RFC1918 ở tầng WFP Kernel</div>
            </div>
            <input
              type="checkbox"
              checked={blockAllInternet}
              onChange={(e) => setBlockAllInternet(e.target.checked)}
            />
          </label>

          <div className="flex items-center gap-2 text-[12px]">
            <button
              type="button"
              className={webMode === 'blacklist' ? 'cg-btn cg-btn-primary' : 'cg-btn'}
              onClick={() => setWebMode('blacklist')}
            >
              Chặn theo danh sách (Blacklist)
            </button>
            <button
              type="button"
              className={webMode === 'whitelist' ? 'cg-btn cg-btn-primary' : 'cg-btn'}
              onClick={() => setWebMode('whitelist')}
            >
              Chỉ cho phép (Whitelist)
            </button>
          </div>

          <textarea
            rows={4}
            value={domainsText}
            onChange={(e) => setDomainsText(e.target.value)}
            className="w-full p-2 rounded-[6px] font-mono text-[12px] border outline-none select-text"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)', color: 'var(--text-primary)' }}
          />

          <div className="flex justify-end">
            <button
              type="button"
              className="cg-btn cg-btn-primary"
              onClick={() =>
                onApplyWebPolicy({
                  blockAllInternet,
                  mode: webMode,
                  domains: domainsText.split('\n').map((s) => s.trim()).filter(Boolean),
                  allowedUrlPaths: [],
                })
              }
            >
              Áp dụng luật Web
            </button>
          </div>
        </div>

        {/* App ETW + PE OriginalFilename + F10 USB/Clipboard */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-3"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <ShieldAlert size={15} strokeWidth={1.75} className="text-[#f59e0b]" />
            <span className="text-[13px] font-semibold">Chặn Ứng dụng (ETW + PE OriginalFilename) & USB (F10)</span>
          </div>

          <div className="flex items-center gap-2 text-[12px]">
            <button
              type="button"
              className={appMode === 'blacklist' ? 'cg-btn cg-btn-primary' : 'cg-btn'}
              onClick={() => setAppMode('blacklist')}
            >
              Chặn ứng dụng cấm
            </button>
            <button
              type="button"
              className={appMode === 'exam_whitelist' ? 'cg-btn cg-btn-primary' : 'cg-btn'}
              onClick={() => setAppMode('exam_whitelist')}
            >
              Exam Whitelist (Chỉ mở IDE/Word)
            </button>
          </div>

          <textarea
            rows={4}
            value={appsText}
            onChange={(e) => setAppsText(e.target.value)}
            className="w-full p-2 rounded-[6px] font-mono text-[12px] border outline-none select-text"
            style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-subtle)', color: 'var(--text-primary)' }}
          />

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 text-[12px]">
            <label className="flex items-center gap-2 cursor-pointer">
              <input type="checkbox" checked={blockUsb} onChange={(e) => setBlockUsb(e.target.checked)} />
              <span>Khóa USB Storage (F10 USBSTOR)</span>
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input type="checkbox" checked={blockTemp} onChange={(e) => setBlockTemp(e.target.checked)} />
              <span>Chặn chạy từ %TEMP% / Downloads</span>
            </label>
            <label className="flex items-center gap-2 cursor-pointer sm:col-span-2">
              <input type="checkbox" checked={blockAdmin} onChange={(e) => setBlockAdmin(e.target.checked)} />
              <span>C5 Anti-Tamper: Chặn cmd / powershell / regedit / taskmgr</span>
            </label>
          </div>

          <div className="flex items-center justify-between pt-1">
            <button
              type="button"
              className="cg-btn cg-btn-warning-soft"
              onClick={() => onToggleExamHardware(true, true)}
            >
              <Usb size={13} strokeWidth={1.75} />
              <span>Khóa USB & Xóa Clipboard ngay</span>
            </button>
            <button
              type="button"
              className="cg-btn cg-btn-primary"
              onClick={() =>
                onApplyAppPolicy({
                  mode: appMode,
                  blockedNames: appsText.split('\n').map((s) => s.trim()).filter(Boolean),
                  blockedSigners: ['Riot Games, Inc.', 'Garena'],
                  blockRemovableUsb: blockUsb,
                  blockTempAndDownloads: blockTemp,
                  blockAdminTools: blockAdmin,
                })
              }
            >
              Áp dụng luật App
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

/* ============================================================================
 * 2. FILES WORKSPACE (P2P K=4 Distribute, F6 Split Exam A/B, 4-Slot Collect)
 * ============================================================================ */
export const FilesWorkspace: React.FC<{
  jobs: FileTransferJob[];
  selectedIds: string[];
  onlineCount: number;
  onDistribute: (filePath: string, targetDir: string) => void;
  onDistributeSplitExam: (examA: string, examB: string) => void;
  onCollect: (sourceDir: string, exts: string[], saveRoot: string) => void;
}> = ({ jobs, selectedIds, onlineCount, onDistribute, onDistributeSplitExam, onCollect }) => {
  const [distFile, setDistFile] = useState('D:\\GiaoAn\\DeThi_GiuaKy_Tin11.zip');
  const [targetDir, setTargetDir] = useState('%USERPROFILE%\\Desktop\\DeThi');
  const [examAFile, setExamAFile] = useState('D:\\GiaoAn\\De_A_MayLe.pdf');
  const [examBFile, setExamBFile] = useState('D:\\GiaoAn\\De_B_MayChan.pdf');
  const [collectDir, setCollectDir] = useState('%USERPROFILE%\\Desktop\\BaiNop');
  const [collectExts, setCollectExts] = useState('.cpp, .py, .docx, .zip');
  const [saveRoot, setSaveRoot] = useState('D:\\ThuBai\\Lop_11A1_2026');

  return (
    <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-4 flex flex-col gap-4">
      <div>
        <h2 className="text-[14px] font-semibold tracking-[-0.01em]">
          Gửi file P2P Cut-Through (K=4) & Thu bài tập Giới hạn Luồng (4–6 Slots)
        </h2>
        <p className="text-[12px] text-[var(--text-secondary)]">
          Toàn bộ chunk được mã hóa Noise_XXpsk3 và đối chiếu mã băm SHA-256 tự động — không gây nghẽn ổ cứng máy giáo viên.
        </p>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-3">
        {/* Standard 1-to-80 P2P Distribute */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-2.5"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <Upload size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            <span className="text-[13px] font-semibold">Gửi file xuống máy con</span>
          </div>
          <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
            <span>Tệp nguồn (Máy giáo viên)</span>
            <input value={distFile} onChange={(e) => setDistFile(e.target.value)} className="cg-input font-mono select-text" />
          </label>
          <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
            <span>Thư mục đích trên máy học sinh</span>
            <input value={targetDir} onChange={(e) => setTargetDir(e.target.value)} className="cg-input font-mono select-text" />
          </label>
          <button
            type="button"
            className="cg-btn cg-btn-primary mt-auto"
            onClick={() => onDistribute(distFile, targetDir)}
          >
            <Send size={13} strokeWidth={1.75} />
            <span>
              Đẩy P2P tới {selectedIds.length > 0 ? `${selectedIds.length} máy` : `${onlineCount} máy`}
            </span>
          </button>
        </div>

        {/* F6 Even/Odd Exam Split Distribute */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-2.5"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <Sparkles size={15} strokeWidth={1.75} className="text-[#f59e0b]" />
            <span className="text-[13px] font-semibold">Phát Đề Chẵn / Lẻ tự động (F6)</span>
          </div>
          <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
            <span>Đề A (Máy lẻ: PC-01, 03, 05...)</span>
            <input value={examAFile} onChange={(e) => setExamAFile(e.target.value)} className="cg-input font-mono select-text" />
          </label>
          <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
            <span>Đề B (Máy chẵn: PC-02, 04, 06...)</span>
            <input value={examBFile} onChange={(e) => setExamBFile(e.target.value)} className="cg-input font-mono select-text" />
          </label>
          <button
            type="button"
            className="cg-btn cg-btn-warning-soft mt-auto"
            onClick={() => onDistributeSplitExam(examAFile, examBFile)}
          >
            <Sparkles size={13} strokeWidth={1.75} />
            <span>Chia nhóm & Phát 2 đề đồng loạt</span>
          </button>
        </div>

        {/* 80-to-1 Bounded Collect */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-2.5"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <FolderDown size={15} strokeWidth={1.75} className="text-[#10b981]" />
            <span className="text-[13px] font-semibold">Thu bài tập về máy GV</span>
          </div>
          <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
            <span>Thư mục bài làm trên máy HS</span>
            <input value={collectDir} onChange={(e) => setCollectDir(e.target.value)} className="cg-input font-mono select-text" />
          </label>
          <div className="grid grid-cols-2 gap-1.5">
            <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
              <span>Đuôi tệp</span>
              <input value={collectExts} onChange={(e) => setCollectExts(e.target.value)} className="cg-input font-mono select-text" />
            </label>
            <label className="flex flex-col gap-1 text-[11.5px] text-[var(--text-secondary)]">
              <span>Lưu theo tên máy</span>
              <input value={saveRoot} onChange={(e) => setSaveRoot(e.target.value)} className="cg-input font-mono select-text" />
            </label>
          </div>
          <button
            type="button"
            className="cg-btn cg-btn-success-soft mt-auto"
            onClick={() =>
              onCollect(
                collectDir,
                collectExts.split(',').map((s) => s.trim()).filter(Boolean),
                saveRoot
              )
            }
          >
            <Download size={13} strokeWidth={1.75} />
            <span>Thu bài (4 luồng song song)</span>
          </button>
        </div>
      </div>

      {/* Live Transfer Jobs List */}
      <div className="flex flex-col gap-2">
        <div className="text-[12px] font-semibold text-[var(--text-secondary)] uppercase tracking-wide">
          Tiến trình truyền tệp đang chạy & gần đây ({jobs.length})
        </div>
        {jobs.length === 0 ? (
          <div
            className="p-6 rounded-[8px] border text-center text-[12.5px] text-[var(--text-muted)]"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            Chưa có phiên gửi hoặc thu bài nào. Chọn một tác vụ phía trên để bắt đầu.
          </div>
        ) : (
          jobs.map((job) => {
            const pct = job.totalMachines > 0 ? Math.round((job.completedMachines * 100) / job.totalMachines) : 0;
            const done = job.state === 'completed';
            return (
              <div
                key={job.jobId}
                className="p-3 rounded-[8px] border flex flex-col gap-2"
                style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    {done ? (
                      <CheckCircle2 size={15} strokeWidth={1.75} className="text-[#10b981] shrink-0" />
                    ) : (
                      <RefreshCw size={14} strokeWidth={1.75} className="text-[#3b82f6] animate-spin shrink-0" />
                    )}
                    <span className="text-[13px] font-medium truncate">{job.title}</span>
                    <span className="px-1.5 py-0.5 rounded-[4px] text-[10.5px] font-mono bg-[var(--bg-elevated)] text-[var(--text-secondary)]">
                      {job.direction === 'distribute' ? 'P2P K=4' : `COLLECT ${job.activeSlots} SLOTS`}
                    </span>
                  </div>
                  <div className="flex items-center gap-3 text-[11.5px] font-mono cg-tabular shrink-0">
                    <span className="text-[var(--text-secondary)]">{job.speedMbps} Mbps</span>
                    <span className="text-[#10b981]">SHA-256: {job.sha256VerifiedCount}/{job.totalMachines}</span>
                    <span className="font-semibold text-[var(--text-primary)]">{pct}%</span>
                  </div>
                </div>
                <div className="h-1.5 w-full rounded-full overflow-hidden" style={{ backgroundColor: 'var(--bg-elevated)' }}>
                  <div
                    className="h-full cg-motion-drawer"
                    style={{
                      width: `${pct}%`,
                      backgroundColor: done ? 'var(--success)' : 'var(--accent)',
                    }}
                  />
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
};

/* ============================================================================
 * 3. DIAGNOSTICS, HARDWARE INVENTORY (F15) & MULTI-NIC (C2) WORKSPACE
 * ============================================================================ */
export const DiagnosticsWorkspace: React.FC<{
  students: StudentNode[];
  adapters: NetworkAdapterItem[];
  diagnostic: LanDiagnosticResult | null;
  onSelectAdapter: (adapterId: string) => void;
  onRunDiagnostic: () => void;
}> = ({ students, adapters, diagnostic, onSelectAdapter, onRunDiagnostic }) => {
  const allLogs = students.flatMap((s) =>
    s.recentLogs.map((log) => ({ ...log, hostname: s.hostname, studentName: s.studentName }))
  );

  return (
    <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-4 flex flex-col gap-4">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h2 className="text-[14px] font-semibold tracking-[-0.01em]">
            Nhật ký Bảo mật, Kiểm kê Phần cứng & Chẩn đoán Mạng LAN (F15 / C2)
          </h2>
          <p className="text-[12px] text-[var(--text-secondary)]">
            Phát hiện cáp LAN 100Mbps, dây lỏng rớt gói (&gt;2%), ổ đĩa sắp đầy (&lt;5GB) và chọn Card mạng vật lý.
          </p>
        </div>
        <button type="button" className="cg-btn cg-btn-primary" onClick={onRunDiagnostic}>
          <Activity size={14} strokeWidth={1.75} />
          <span>Chạy Chẩn đoán LAN (1-Click)</span>
        </button>
      </div>

      {/* Diagnostic Result Summary */}
      {diagnostic && (
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5">
          <div className="p-3 rounded-[8px] border" style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}>
            <div className="text-[11px] text-[var(--text-secondary)]">Tốc độ Switch / NIC</div>
            <div className="mt-1 text-[16px] font-semibold font-mono cg-tabular">
              {diagnostic.gigabitCount} <span className="text-[11px] text-[#10b981]">GbE</span> / {diagnostic.fastEthernetCount}{' '}
              <span className="text-[11px] text-[var(--text-muted)]">100M</span>
            </div>
          </div>
          <div className="p-3 rounded-[8px] border" style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}>
            <div className="text-[11px] text-[var(--text-secondary)]">Độ tin cậy Multicast</div>
            <div className="mt-1 text-[16px] font-semibold font-mono cg-tabular text-[#10b981]">
              {diagnostic.multicastDeliveryPct}% <span className="text-[11px] text-[var(--text-muted)]">({diagnostic.avgRttMs}ms)</span>
            </div>
          </div>
          <div className="p-3 rounded-[8px] border" style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}>
            <div className="text-[11px] text-[var(--text-secondary)]">Cáp lỏng / Packet Loss &gt; 2%</div>
            <div className="mt-1 text-[16px] font-semibold font-mono cg-tabular text-[#ef4444]">
              {diagnostic.flakyMachines.length} máy
            </div>
            <div className="text-[11px] font-mono text-[var(--text-muted)] truncate select-text">
              {diagnostic.flakyMachines.map((m) => `${m.hostname} (${m.lossPct}%)`).join(', ') || 'Không có'}
            </div>
          </div>
          <div className="p-3 rounded-[8px] border" style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}>
            <div className="text-[11px] text-[var(--text-secondary)]">Ổ C sắp đầy (&lt; 5 GB)</div>
            <div className="mt-1 text-[16px] font-semibold font-mono cg-tabular text-[#f59e0b]">
              {diagnostic.lowDiskMachines.length} máy
            </div>
            <div className="text-[11px] font-mono text-[var(--text-muted)] truncate select-text">
              {diagnostic.lowDiskMachines.map((m) => `${m.hostname} (${m.diskFreeGb}GB)`).join(', ') || 'Không có'}
            </div>
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        {/* C2 Multi-NIC Physical Selector */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-2.5"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-2">
            <Network size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
            <span className="text-[13px] font-semibold">Card mạng truyền phát (C2 Multi-NIC Selector)</span>
          </div>
          <div className="flex flex-col gap-1.5">
            {adapters.map((nic) => (
              <button
                key={nic.id}
                type="button"
                disabled={nic.isVirtual}
                onClick={() => onSelectAdapter(nic.id)}
                className="p-2.5 rounded-[6px] border text-left flex items-center justify-between gap-2 cg-motion-fast disabled:opacity-50"
                style={{
                  backgroundColor: nic.selected ? 'var(--accent-soft)' : 'var(--bg-elevated)',
                  borderColor: nic.selected ? 'var(--accent)' : 'var(--border-subtle)',
                }}
              >
                <div className="min-w-0">
                  <div className="text-[12.5px] font-medium flex items-center gap-2">
                    <span className="truncate">{nic.name}</span>
                    {nic.isPhysicalEthernet && (
                      <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-mono bg-[#10b981]/15 text-[#10b981]">
                        PHYSICAL LAN
                      </span>
                    )}
                    {nic.isVirtual && (
                      <span className="px-1.5 py-0.5 rounded-[4px] text-[10px] font-mono bg-[var(--bg-surface)] text-[var(--text-muted)]">
                        AUTO-EXCLUDED
                      </span>
                    )}
                  </div>
                  <div className="text-[11px] text-[var(--text-secondary)]">{nic.description}</div>
                </div>
                <span className="text-[12px] font-mono cg-tabular shrink-0 select-text">{nic.ipv4}</span>
              </button>
            ))}
          </div>
        </div>

        {/* Aggregated Security / ETW / DNS Violations */}
        <div
          className="p-3.5 rounded-[8px] border flex flex-col gap-2.5"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <AlertTriangle size={15} strokeWidth={1.75} className="text-[#ef4444]" />
              <span className="text-[13px] font-semibold">Cảnh báo ETW / DNS / USB gần nhất</span>
            </div>
            <span className="text-[11px] font-mono cg-tabular text-[var(--text-muted)]">{allLogs.length} sự kiện</span>
          </div>
          <div className="flex flex-col gap-1.5 select-text">
            {allLogs.map((log) => (
              <div
                key={log.id}
                className="p-2 rounded-[6px] border flex items-start justify-between gap-2 text-[12px]"
                style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }}
              >
                <div className="min-w-0">
                  <div className="font-mono text-[11.5px] text-[var(--text-primary)]">
                    <span className="text-[#ef4444] font-semibold">{log.hostname}</span> • {log.target}
                  </div>
                  <div className="text-[11px] text-[var(--text-secondary)]">{log.reason}</div>
                </div>
                <span className="text-[10.5px] font-mono cg-tabular text-[var(--text-muted)] shrink-0">
                  {new Date(log.timestamp).toLocaleTimeString('vi-VN')}
                </span>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Hardware Inventory Mini Table */}
      <div
        className="rounded-[8px] border overflow-hidden select-text"
        style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
      >
        <div className="px-3 py-2 border-b flex items-center gap-2" style={{ borderColor: 'var(--border-subtle)' }}>
          <HardDrive size={14} strokeWidth={1.75} className="text-[var(--text-secondary)]" />
          <span className="text-[12.5px] font-semibold">Kiểm kê nhanh 15 máy cần chú ý / mẫu tài nguyên</span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse text-[12px] font-mono cg-tabular">
            <thead>
              <tr className="border-b text-[11px] text-[var(--text-muted)]" style={{ borderColor: 'var(--border-subtle)' }}>
                <th className="py-1.5 px-3">Máy</th>
                <th className="py-1.5 px-3">IPv4</th>
                <th className="py-1.5 px-3">Link</th>
                <th className="py-1.5 px-3">RTT / Loss</th>
                <th className="py-1.5 px-3">Agent RAM</th>
                <th className="py-1.5 px-3">Ổ C trống</th>
                <th className="py-1.5 px-3">Cửa sổ hiện tại</th>
              </tr>
            </thead>
            <tbody>
              {students
                .filter((s) => s.telemetry.diskFreeGb < 5 || s.telemetry.packetLossPct > 0 || s.seatIndex <= 10)
                .slice(0, 15)
                .map((s) => (
                  <tr key={s.machineId} className="border-b last:border-b-0" style={{ borderColor: 'var(--border-subtle)' }}>
                    <td className="py-1.5 px-3 font-semibold">{s.hostname}</td>
                    <td className="py-1.5 px-3 text-[var(--text-secondary)]">{s.ip}</td>
                    <td className="py-1.5 px-3">{s.telemetry.linkSpeedMbps}M</td>
                    <td className={`py-1.5 px-3 ${s.telemetry.packetLossPct > 2 ? 'text-[#ef4444] font-semibold' : ''}`}>
                      {s.telemetry.rttMs}ms / {s.telemetry.packetLossPct}%
                    </td>
                    <td className="py-1.5 px-3 text-[#10b981]">{s.telemetry.ramUsedMb} MB</td>
                    <td className={`py-1.5 px-3 ${s.telemetry.diskFreeGb < 5 ? 'text-[#f59e0b] font-semibold' : ''}`}>
                      {s.telemetry.diskFreeGb} GB
                    </td>
                    <td className="py-1.5 px-3 font-sans text-[var(--text-secondary)] truncate max-w-[240px]">
                      {s.activeWindowTitle}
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
 * 4. LICENSE, ROOM ISOLATION (F13), ROLLBACK (C1) & OFFLINE AUTO-UPDATER (F14)
 * ============================================================================ */
export const SettingsWorkspace: React.FC<{
  license: LicenseStatus | null;
  updateInfo: OfflineUpdateInfo | null;
  onPushOfflineUpdate: () => void;
}> = ({ license, updateInfo, onPushOfflineUpdate }) => {
  return (
    <div className="flex-1 min-h-0 overflow-y-auto cg-scroll p-4 flex flex-col gap-4">
      <div>
        <h2 className="text-[14px] font-semibold tracking-[-0.01em]">
          Bản quyền Offline (Ed25519), Cô lập Phòng máy (F13) & Cập nhật LAN (F14)
        </h2>
        <p className="text-[12px] text-[var(--text-secondary)]">
          Quản lý giấy phép Floating License 80 ghế, bảo vệ Rollback Journal (C1) và đẩy gói nâng cấp MSI đã ký số.
        </p>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
        {/* License Card */}
        {license && (
          <div
            className="p-4 rounded-[8px] border flex flex-col gap-3"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <KeyRound size={15} strokeWidth={1.75} className="text-[#10b981]" />
                <span className="text-[13px] font-semibold">Giấy phép Thương mại Offline (Ed25519)</span>
              </div>
              <span className="px-2 py-0.5 rounded-[4px] text-[10.5px] font-mono font-semibold bg-[#10b981]/15 text-[#10b981]">
                {license.edition} • VALID
              </span>
            </div>

            <div className="grid grid-cols-2 gap-y-1.5 text-[12px] font-mono cg-tabular select-text">
              <span className="text-[var(--text-muted)]">License ID</span>
              <span className="text-right">{license.licId}</span>
              <span className="text-[var(--text-muted)]">Đơn vị</span>
              <span className="text-right font-sans">{license.org}</span>
              <span className="text-[var(--text-muted)]">Floating Seats</span>
              <span className="text-right text-[#10b981]">
                {license.activeSeats} / {license.maxSeats} máy
              </span>
              <span className="text-[var(--text-muted)]">Fuzzy HWID Score</span>
              <span className="text-right">{license.hwidMatchScore} (Khớp phần cứng)</span>
              <span className="text-[var(--text-muted)]">Thời hạn</span>
              <span className="text-right">{license.expiresAt === 0 ? 'Vĩnh viễn (Offline)' : new Date(license.expiresAt).toLocaleDateString('vi-VN')}</span>
              <span className="text-[var(--text-muted)]">ClassroomID (F13)</span>
              <span className="text-right text-[#3b82f6]">{license.classroomId} (Cô lập phòng)</span>
            </div>

            <div
              className="p-2.5 rounded-[6px] border flex items-center gap-2 text-[12px]"
              style={{ backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }}
            >
              <ShieldCheck size={15} strokeWidth={1.75} className="text-[#10b981] shrink-0" />
              <span>
                <strong>C1 Crash-Safe Rollback Journal & Dead-Man&apos;s Switch:</strong>{' '}
                {license.rollbackSafeActive ? 'Đang kích hoạt (Tự phục hồi DNS/WFP/USB nếu mất điện)' : 'Tắt'}
              </span>
            </div>
          </div>
        )}

        {/* F14 Signed Offline Auto-Updater */}
        {updateInfo && (
          <div
            className="p-4 rounded-[8px] border flex flex-col gap-3"
            style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Shield size={15} strokeWidth={1.75} className="text-[#3b82f6]" />
                <span className="text-[13px] font-semibold">Cập nhật Agent Nội bộ Ký số (F14 Auto-Updater)</span>
              </div>
              {updateInfo.ed25519Signed && (
                <span className="px-2 py-0.5 rounded-[4px] text-[10.5px] font-mono bg-[#3b82f6]/15 text-[#3b82f6]">
                  ED25519 VERIFIED
                </span>
              )}
            </div>

            <div className="grid grid-cols-2 gap-y-1.5 text-[12px] font-mono cg-tabular select-text">
              <span className="text-[var(--text-muted)]">Phiên bản Agent hiện tại</span>
              <span className="text-right">v{updateInfo.currentVersion}</span>
              <span className="text-[var(--text-muted)]">Gói sẵn sàng trong LAN</span>
              <span className="text-right text-[#10b981]">v{updateInfo.availableVersion}</span>
              <span className="text-[var(--text-muted)]">Tên gói cài đặt</span>
              <span className="text-right truncate">{updateInfo.packageName}</span>
              <span className="text-[var(--text-muted)]">SHA-256 Digest</span>
              <span className="text-right">{updateInfo.sha256Short}…</span>
            </div>

            <p className="text-[12px] text-[var(--text-secondary)]">
              Đẩy gói cập nhật qua cây P2P K=4 không cần Internet. Mỗi Student Service tự kiểm tra chữ ký Ed25519 trước khi cài âm thầm (<code className="font-mono">msiexec /qn</code>).
            </p>

            <div className="mt-auto flex justify-end">
              <button type="button" className="cg-btn cg-btn-primary" onClick={onPushOfflineUpdate}>
                <Upload size={13} strokeWidth={1.75} />
                <span>Đẩy bản cập nhật v{updateInfo.availableVersion} xuống 80 máy</span>
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
