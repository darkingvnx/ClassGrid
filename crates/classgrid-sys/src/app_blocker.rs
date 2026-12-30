//! Multi-Factor Application Blocker (ETW Kernel-Process + PE VersionInfo + SHA-256 Cache).
//!
//! Defeats students renaming `.exe` files (e.g. `chrome.exe` -> `notepad.exe`) by inspecting:
//! 1. Embedded PE `OriginalFilename` via Win32 `GetFileVersionInfoW` / `VerQueryValueW`
//! 2. Streaming SHA-256 file hash with bounded `(Path, Size, Mtime)` cache
//! 3. Execution zone (`DRIVE_REMOVABLE` USB drives, `%TEMP%`, `\Downloads\`)

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct FileCacheKey {
    path: String,
    size: u64,
    modified_secs: u64,
}

/// Bounded cache of SHA-256 executable hashes so repeated process launches don't
/// re-hash large binaries from disk (keeps CPU < 0.2%).
pub struct FileHashCache {
    entries: HashMap<FileCacheKey, String>,
    max_entries: usize,
}

impl FileHashCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries: max_entries.max(32),
        }
    }

    pub fn hash_file_cached(&mut self, path: &Path) -> std::io::Result<String> {
        let meta = std::fs::metadata(path)?;
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let key = FileCacheKey {
            path: path.to_string_lossy().to_string(),
            size: meta.len(),
            modified_secs,
        };

        if let Some(hit) = self.entries.get(&key) {
            return Ok(hit.clone());
        }

        let digest = stream_sha256_hex(path)?;
        if self.entries.len() >= self.max_entries {
            self.entries.clear();
        }
        self.entries.insert(key, digest.clone());
        Ok(digest)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn stream_sha256_hex(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let out: [u8; 32] = hasher.finalize().into();
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for b in out {
        hex.push(LUT[(b >> 4) as usize] as char);
        hex.push(LUT[(b & 0x0F) as usize] as char);
    }
    Ok(hex)
}

/// Checks whether an executable path resides in an untrusted user-writable staging folder
/// (`%TEMP%`, `\Downloads\`, `\AppData\Local\Temp\`) — blocked in Exam Whitelist mode.
pub fn is_untrusted_staging_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase().replace('/', "\\");
    lower.contains("\\appdata\\local\\temp\\")
        || lower.contains("\\windows\\temp\\")
        || lower.contains("\\downloads\\")
        || lower.starts_with("\\tmp\\")
}

#[cfg(windows)]
pub mod win_etw {
    use std::ffi::c_void;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
    use windows::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::System::Diagnostics::Etw::{
        ControlTraceW, EnableTraceEx2, StartTraceW, CONTROLTRACE_HANDLE,
        EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_PROPERTIES,
        EVENT_TRACE_REAL_TIME_MODE, WNODE_FLAG_TRACED_GUID,
    };
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    /// `Microsoft-Windows-Kernel-Process` ETW Provider GUID (`{22FB2CD6-0E7B-422B-A0C7-2FAD1FD0E716}`).
    pub const KERNEL_PROCESS_PROVIDER_GUID: GUID =
        GUID::from_u128(0x22FB_2CD6_0E7B_422B_A0C7_2FAD_1FD0_E716);

    /// `WINEVENT_KEYWORD_PROCESS` (0x10) — receives only ProcessStart/ProcessStop events (near-0% CPU).
    pub const KEYWORD_PROCESS: u64 = 0x10;

    const DRIVE_REMOVABLE: u32 = 2;

    /// Extracts the embedded PE `OriginalFilename` string resource from an executable.
    /// Renaming `chrome.exe` -> `notepad.exe` on disk CANNOT alter this embedded field.
    pub fn extract_pe_original_filename(exe_path: &str) -> Option<String> {
        let path_w: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut handle = 0u32;
            let size = GetFileVersionInfoSizeW(PCWSTR(path_w.as_ptr()), Some(&mut handle));
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(PCWSTR(path_w.as_ptr()), 0, size, data.as_mut_ptr().cast())
                .ok()?;

            // Query first translation table entry `(lang_id, code_page)`
            let trans_query: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
            let mut trans_ptr: *mut c_void = std::ptr::null_mut();
            let mut trans_len = 0u32;
            if !VerQueryValueW(
                data.as_ptr().cast(),
                PCWSTR(trans_query.as_ptr()),
                &mut trans_ptr,
                &mut trans_len,
            )
            .as_bool()
                || trans_len < 4
                || trans_ptr.is_null()
            {
                return None;
            }

            let pair = std::slice::from_raw_parts(trans_ptr as *const u16, 2);
            let sub_block = format!(
                "\\StringFileInfo\\{:04x}{:04x}\\OriginalFilename\0",
                pair[0], pair[1]
            );
            let sub_w: Vec<u16> = sub_block.encode_utf16().collect();
            let mut val_ptr: *mut c_void = std::ptr::null_mut();
            let mut val_len = 0u32;
            if !VerQueryValueW(
                data.as_ptr().cast(),
                PCWSTR(sub_w.as_ptr()),
                &mut val_ptr,
                &mut val_len,
            )
            .as_bool()
                || val_len == 0
                || val_ptr.is_null()
            {
                return None;
            }

            let wide_slice = std::slice::from_raw_parts(val_ptr as *const u16, val_len as usize);
            let trimmed = match wide_slice.iter().position(|&c| c == 0) {
                Some(idx) => &wide_slice[..idx],
                None => wide_slice,
            };
            Some(String::from_utf16_lossy(trimmed))
        }
    }

    /// Returns `true` if `exe_path` resides on a removable USB drive (`DRIVE_REMOVABLE`).
    pub fn is_removable_drive_path(exe_path: &str) -> bool {
        if exe_path.len() < 3 || !exe_path.as_bytes()[1].eq(&b':') {
            return false;
        }
        let root = format!("{}:\\\0", &exe_path[0..1]);
        let root_w: Vec<u16> = root.encode_utf16().collect();
        unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) == DRIVE_REMOVABLE }
    }

    /// Immediately terminates a policy-violating process by PID.
    pub fn terminate_blocked_process(pid: u32) -> Result<(), String> {
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
                .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
            let res = TerminateProcess(handle, 1)
                .map_err(|e| format!("TerminateProcess({pid}) failed: {e}"));
            let _ = CloseHandle(handle);
            res
        }
    }

    /// RAII real-time ETW trace session subscribed to `Microsoft-Windows-Kernel-Process`.
    /// Delivers kernel-level `ProcessStart` notifications with near-0% idle CPU.
    pub struct EtwProcessMonitorSession {
        session_handle: CONTROLTRACE_HANDLE,
        session_name: String,
    }

    impl EtwProcessMonitorSession {
        pub fn start(session_name: &str) -> Result<Self, String> {
            let name_w: Vec<u16> = session_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let props_size =
                std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_w.len() * 2;
            let mut buffer = vec![0u8; props_size];

            unsafe {
                let props = &mut *(buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
                props.Wnode.BufferSize = props_size as u32;
                props.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
                props.Wnode.ClientContext = 1; // QPC clock
                props.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
                props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;

                let mut session_handle = CONTROLTRACE_HANDLE::default();
                let err = StartTraceW(&mut session_handle, PCWSTR(name_w.as_ptr()), props);
                if err != ERROR_SUCCESS {
                    return Err(format!("StartTraceW failed: {:?}", err));
                }

                let en = EnableTraceEx2(
                    session_handle,
                    &KERNEL_PROCESS_PROVIDER_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                    4, // TRACE_LEVEL_INFORMATION
                    KEYWORD_PROCESS,
                    0,
                    0,
                    None,
                );
                if en != ERROR_SUCCESS {
                    let _ = ControlTraceW(
                        session_handle,
                        PCWSTR::null(),
                        props,
                        EVENT_TRACE_CONTROL_STOP,
                    );
                    return Err(format!("EnableTraceEx2 failed: {:?}", en));
                }

                Ok(Self {
                    session_handle,
                    session_name: session_name.to_string(),
                })
            }
        }
    }

    impl Drop for EtwProcessMonitorSession {
        fn drop(&mut self) {
            let name_w: Vec<u16> = self
                .session_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let props_size =
                std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_w.len() * 2;
            let mut buffer = vec![0u8; props_size];
            unsafe {
                let props = &mut *(buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
                props.Wnode.BufferSize = props_size as u32;
                props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
                let _ = ControlTraceW(
                    self.session_handle,
                    PCWSTR(name_w.as_ptr()),
                    props,
                    EVENT_TRACE_CONTROL_STOP,
                );
            }
        }
    }
}
