import React from 'react';
import {
  Activity,
  BarChart3,
  ClipboardCheck,
  ExternalLink,
  FolderDown,
  MessageSquare,
  Settings,
  Shield,
  X,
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
import {
  DiagnosticsWorkspace,
  FilesWorkspace,
  PolicyWorkspace,
  SettingsWorkspace,
} from '../components/Workspaces';

export type SheetTab = 'files' | 'policy' | 'diag' | 'settings';

interface FeatureSheetProps {
  openTab: SheetTab | null;
  onChangeTab: (tab: SheetTab) => void;
  onClose: () => void;
  students: StudentNode[];
  selectedIds: string[];
  onlineCount: number;
  presets: PolicyPreset[];
  jobs: FileTransferJob[];
  adapters: NetworkAdapterItem[];
  diagnostic: LanDiagnosticResult | null;
  license: LicenseStatus | null;
  updateInfo: OfflineUpdateInfo | null;
  onApplyPreset: (id: string) => void;
  onApplyAppPolicy: (p: AppBlockPolicy) => void;
  onApplyWebPolicy: (p: WebBlockPolicy) => void;
  onToggleExamHardware: (usb: boolean, clip: boolean) => void;
  onDistribute: (path: string, dir: string) => void;
  onDistributeSplitExam: (a: string, b: string) => void;
  onCollect: (src: string, exts: string[], root: string) => void;
  onSelectAdapter: (id: string) => void;
  onRunDiagnostic: () => void;
  onPushOfflineUpdate: () => void;
  onOpenAttendance: () => void;
  onOpenPoll: () => void;
  onOpenLaunch: () => void;
  onOpenMessage: () => void;
}

export const FeatureSheet: React.FC<FeatureSheetProps> = ({
  openTab,
  onChangeTab,
  onClose,
  students,
  selectedIds,
  onlineCount,
  presets,
  jobs,
  adapters,
  diagnostic,
  license,
  updateInfo,
  onApplyPreset,
  onApplyAppPolicy,
  onApplyWebPolicy,
  onToggleExamHardware,
  onDistribute,
  onDistributeSplitExam,
  onCollect,
  onSelectAdapter,
  onRunDiagnostic,
  onPushOfflineUpdate,
  onOpenAttendance,
  onOpenPoll,
  onOpenLaunch,
  onOpenMessage,
}) => {
  if (!openTab) return null;

  const tabs: { id: SheetTab; label: string; icon: React.ReactNode }[] = [
    { id: 'files', label: 'Gửi & Thu bài', icon: <FolderDown size={14} strokeWidth={1.75} /> },
    { id: 'policy', label: 'Chặn Web / App', icon: <Shield size={14} strokeWidth={1.75} /> },
    { id: 'diag', label: 'Chẩn đoán LAN', icon: <Activity size={14} strokeWidth={1.75} /> },
    { id: 'settings', label: 'Bản quyền & Update', icon: <Settings size={14} strokeWidth={1.75} /> },
  ];

  return (
    <div
      className="fixed inset-0 z-40 flex justify-end bg-black/45"
      onMouseDown={onClose}
    >
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="w-[820px] max-w-[95vw] h-full border-l flex flex-col overflow-hidden cg-motion-drawer"
        style={{ backgroundColor: 'var(--bg-base)', borderColor: 'var(--border-strong)' }}
      >
        {/* Sheet Header */}
        <div
          className="h-11 px-4 flex items-center justify-between border-b shrink-0"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <div className="flex items-center gap-1">
            {tabs.map((tab) => {
              const active = openTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => onChangeTab(tab.id)}
                  className="h-7 px-2.5 rounded-[6px] text-[12.5px] font-medium inline-flex items-center gap-1.5 cg-motion-fast"
                  style={{
                    backgroundColor: active ? 'var(--accent-soft)' : 'transparent',
                    color: active ? 'var(--accent)' : 'var(--text-secondary)',
                  }}
                >
                  {tab.icon}
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>
          <button type="button" className="cg-btn cg-btn-ghost w-7 h-7 p-0" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        {/* Quick Classroom Strip inside Sheet so main screen stays 100% uncluttered */}
        <div
          className="px-4 py-2 border-b flex flex-wrap items-center gap-2 shrink-0"
          style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
        >
          <span className="text-[11px] font-medium text-[var(--text-muted)] mr-1">Tác vụ lớp học:</span>
          <button
            type="button"
            className="cg-btn h-7 text-[12px]"
            onClick={() => {
              onClose();
              onOpenAttendance();
            }}
          >
            <ClipboardCheck size={13} className="text-[#10b981]" />
            <span>Điểm danh (CSV)</span>
          </button>
          <button
            type="button"
            className="cg-btn h-7 text-[12px]"
            onClick={() => {
              onClose();
              onOpenPoll();
            }}
          >
            <BarChart3 size={13} className="text-[#3b82f6]" />
            <span>Khảo sát nhanh</span>
          </button>
          <button
            type="button"
            className="cg-btn h-7 text-[12px]"
            onClick={() => {
              onClose();
              onOpenLaunch();
            }}
          >
            <ExternalLink size={13} />
            <span>Mở App / URL</span>
          </button>
          <button
            type="button"
            className="cg-btn h-7 text-[12px]"
            onClick={() => {
              onClose();
              onOpenMessage();
            }}
          >
            <MessageSquare size={13} />
            <span>Gửi thông báo</span>
          </button>
        </div>

        {/* Workspace Content */}
        {openTab === 'files' && (
          <FilesWorkspace
            jobs={jobs}
            selectedIds={selectedIds}
            onlineCount={onlineCount}
            onDistribute={onDistribute}
            onDistributeSplitExam={onDistributeSplitExam}
            onCollect={onCollect}
          />
        )}
        {openTab === 'policy' && (
          <PolicyWorkspace
            presets={presets}
            selectedIds={selectedIds}
            onlineCount={onlineCount}
            onApplyPreset={onApplyPreset}
            onApplyAppPolicy={onApplyAppPolicy}
            onApplyWebPolicy={onApplyWebPolicy}
            onToggleExamHardware={onToggleExamHardware}
          />
        )}
        {openTab === 'diag' && (
          <DiagnosticsWorkspace
            students={students}
            adapters={adapters}
            diagnostic={diagnostic}
            onSelectAdapter={onSelectAdapter}
            onRunDiagnostic={onRunDiagnostic}
          />
        )}
        {openTab === 'settings' && (
          <SettingsWorkspace
            license={license}
            updateInfo={updateInfo}
            onPushOfflineUpdate={onPushOfflineUpdate}
          />
        )}
      </div>
    </div>
  );
};
