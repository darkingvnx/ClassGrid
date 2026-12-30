//! Zero-Copy Shared Memory Ring Buffer & SYSTEM-Only Named Pipe IPC.
//!
//! Bridges `ClassGrid.Service.exe` (Session 0) and `ClassGrid.SessionHost.exe` (User Session):
//! - Control commands travel over a `SYSTEM`-only Named Pipe (`D:(A;;GA;;;SY)`).
//! - High-throughput video/thumbnail frames travel through a lock-free SPSC Shared Memory Ring
//!   (`CreateFileMappingW` + `MapViewOfFile`) with zero kernel pipe serialization overhead.

use std::sync::atomic::{AtomicU32, Ordering};

/// Header laid out at offset 0 of the shared memory mapping (32 bytes aligned).
#[repr(C)]
pub struct SharedRingHeader {
    pub magic: u32,
    pub capacity: u32,
    pub write_pos: AtomicU32,
    pub read_pos: AtomicU32,
    pub dropped_frames: AtomicU32,
    pub _reserved: [u32; 3],
}

pub const SHARED_RING_MAGIC: u32 = 0x4347_5242; // "CGRB"
pub const SHARED_RING_HEADER_BYTES: usize = std::mem::size_of::<SharedRingHeader>();

/// Lock-free Single-Producer Single-Consumer (SPSC) framed byte ring buffer operating over
/// a raw shared memory region (`[SharedRingHeader | RingPayloadBytes]`).
///
/// Each pushed message is prefixed with a 4-byte little-endian length. Wrap-around is handled
/// cleanly across the end of the ring buffer without heap allocations on the hot path.
pub struct SpscRingView<'a> {
    header: &'a SharedRingHeader,
    data: &'a mut [u8],
}

impl<'a> SpscRingView<'a> {
    /// Initializes a brand-new shared memory backing slice (called by Producer / Service).
    ///
    /// # Safety
    /// Caller must ensure `backing` is properly aligned for `SharedRingHeader` (4-byte aligned)
    /// and exclusively owned during initialization.
    pub unsafe fn init_in_place(backing: &'a mut [u8]) -> Result<Self, &'static str> {
        if backing.len() <= SHARED_RING_HEADER_BYTES + 16 {
            return Err("backing buffer too small for ring header");
        }
        let (hdr_bytes, data) = backing.split_at_mut(SHARED_RING_HEADER_BYTES);
        let header = &mut *(hdr_bytes.as_mut_ptr() as *mut SharedRingHeader);
        header.magic = SHARED_RING_MAGIC;
        header.capacity = data.len() as u32;
        header.write_pos = AtomicU32::new(0);
        header.read_pos = AtomicU32::new(0);
        header.dropped_frames = AtomicU32::new(0);
        header._reserved = [0; 3];
        Ok(Self { header, data })
    }

    /// Attaches to an already-initialized shared memory region (called by Consumer / SessionHost).
    ///
    /// # Safety
    /// Caller must guarantee the underlying shared memory outlives `'a` and follows SPSC rules.
    pub unsafe fn attach(backing: &'a mut [u8]) -> Result<Self, &'static str> {
        if backing.len() <= SHARED_RING_HEADER_BYTES + 16 {
            return Err("backing buffer too small");
        }
        let (hdr_bytes, data) = backing.split_at_mut(SHARED_RING_HEADER_BYTES);
        let header = &*(hdr_bytes.as_ptr() as *const SharedRingHeader);
        if header.magic != SHARED_RING_MAGIC || header.capacity as usize != data.len() {
            return Err("invalid shared ring magic or capacity mismatch");
        }
        Ok(Self { header, data })
    }

    pub fn dropped_frames(&self) -> u32 {
        self.header.dropped_frames.load(Ordering::Relaxed)
    }

    /// Pushes a complete frame atomically. Returns `false` (and increments `dropped_frames`)
    /// if the consumer has fallen behind and there is insufficient space.
    pub fn try_push_frame(&mut self, frame: &[u8]) -> bool {
        let cap = self.data.len();
        let needed = 4 + frame.len();
        if needed >= cap {
            self.header.dropped_frames.fetch_add(1, Ordering::Relaxed);
            return false;
        }

        let w = self.header.write_pos.load(Ordering::Relaxed) as usize;
        let r = self.header.read_pos.load(Ordering::Acquire) as usize;
        let used = (w + cap - r) % cap;
        let free = cap - 1 - used;
        if needed > free {
            self.header.dropped_frames.fetch_add(1, Ordering::Relaxed);
            return false;
        }

        let len_bytes = (frame.len() as u32).to_le_bytes();
        let mut cursor = w;
        self.write_wrap(cursor, &len_bytes);
        cursor = (cursor + 4) % cap;
        self.write_wrap(cursor, frame);
        cursor = (cursor + frame.len()) % cap;

        self.header.write_pos.store(cursor as u32, Ordering::Release);
        true
    }

    /// Pops the next complete frame if available.
    pub fn try_pop_frame(&self) -> Option<Vec<u8>> {
        let cap = self.data.len();
        let r = self.header.read_pos.load(Ordering::Relaxed) as usize;
        let w = self.header.write_pos.load(Ordering::Acquire) as usize;
        let available = (w + cap - r) % cap;
        if available < 4 {
            return None;
        }

        let mut len_bytes = [0u8; 4];
        self.read_wrap(r, &mut len_bytes);
        let frame_len = u32::from_le_bytes(len_bytes) as usize;
        if available < 4 + frame_len {
            return None;
        }

        let mut out = vec![0u8; frame_len];
        let payload_start = (r + 4) % cap;
        self.read_wrap(payload_start, &mut out);
        let next_r = (payload_start + frame_len) % cap;
        self.header.read_pos.store(next_r as u32, Ordering::Release);
        Some(out)
    }

    fn write_wrap(&mut self, offset: usize, src: &[u8]) {
        let cap = self.data.len();
        let first = (cap - offset).min(src.len());
        self.data[offset..offset + first].copy_from_slice(&src[..first]);
        if first < src.len() {
            let rem = src.len() - first;
            self.data[0..rem].copy_from_slice(&src[first..]);
        }
    }

    fn read_wrap(&self, offset: usize, dst: &mut [u8]) {
        let cap = self.data.len();
        let first = (cap - offset).min(dst.len());
        dst[..first].copy_from_slice(&self.data[offset..offset + first]);
        if first < dst.len() {
            let rem = dst.len() - first;
            dst[first..].copy_from_slice(&self.data[0..rem]);
        }
    }
}

#[cfg(windows)]
pub mod win_ipc {
    use crate::self_protect::SYSTEM_ONLY_SDDL;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL, INVALID_HANDLE_VALUE};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Memory::{
        CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
        MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    /// Creates a Windows Named Pipe (`\\.\pipe\ClassGrid_IPC_<SessionId>`) locked with
    /// `D:(A;;GA;;;SY)` so ONLY `NT AUTHORITY\SYSTEM` processes (Service & SessionHost) can open it.
    pub struct SecuredNamedPipeServer {
        handle: HANDLE,
    }

    impl SecuredNamedPipeServer {
        pub fn create(pipe_name: &str) -> Result<Self, String> {
            let name_w: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
            let sddl_w: Vec<u16> = SYSTEM_ONLY_SDDL
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            unsafe {
                let mut sd = PSECURITY_DESCRIPTOR::default();
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(sddl_w.as_ptr()),
                    SDDL_REVISION_1,
                    &mut sd,
                    None,
                )
                .map_err(|e| format!("SDDL conversion failed: {e}"))?;

                let sa = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0,
                    bInheritHandle: false.into(),
                };

                let handle = CreateNamedPipeW(
                    PCWSTR(name_w.as_ptr()),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    4,
                    65536,
                    65536,
                    0,
                    Some(&sa),
                );
                let _ = LocalFree(HLOCAL(sd.0));

                if handle == INVALID_HANDLE_VALUE {
                    return Err("CreateNamedPipeW returned INVALID_HANDLE_VALUE".into());
                }
                Ok(Self { handle })
            }
        }

        /// Waits for a client connection and returns the verified Windows PID of the peer process.
        pub fn accept_and_verify_pid(&self) -> Result<u32, String> {
            unsafe {
                ConnectNamedPipe(self.handle, None)
                    .map_err(|e| format!("ConnectNamedPipe failed: {e}"))?;
                let mut client_pid = 0u32;
                GetNamedPipeClientProcessId(self.handle, &mut client_pid)
                    .map_err(|e| format!("GetNamedPipeClientProcessId failed: {e}"))?;
                Ok(client_pid)
            }
        }
    }

    impl Drop for SecuredNamedPipeServer {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }

    /// Windows Shared Memory mapping (`CreateFileMappingW` + `MapViewOfFile`) backed by pagefile
    /// with `SYSTEM`-only SDDL protection for zero-copy Session 0 <-> User Session frame transfer.
    pub struct WinSharedMemory {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
        size: usize,
    }

    impl WinSharedMemory {
        pub fn create(name: &str, size_bytes: usize) -> Result<Self, String> {
            let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let sddl_w: Vec<u16> = SYSTEM_ONLY_SDDL
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            unsafe {
                let mut sd = PSECURITY_DESCRIPTOR::default();
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(sddl_w.as_ptr()),
                    SDDL_REVISION_1,
                    &mut sd,
                    None,
                )
                .map_err(|e| format!("SDDL conversion failed: {e}"))?;

                let sa = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0,
                    bInheritHandle: false.into(),
                };

                let handle = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    Some(&sa),
                    PAGE_READWRITE,
                    ((size_bytes as u64) >> 32) as u32,
                    size_bytes as u32,
                    PCWSTR(name_w.as_ptr()),
                );
                let _ = LocalFree(HLOCAL(sd.0));

                let handle = handle.map_err(|e| format!("CreateFileMappingW failed: {e}"))?;
                let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size_bytes);
                if view.Value.is_null() {
                    let _ = CloseHandle(handle);
                    return Err("MapViewOfFile returned NULL".into());
                }

                Ok(Self {
                    handle,
                    view,
                    size: size_bytes,
                })
            }
        }

        pub fn as_mut_slice(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.view.Value as *mut u8, self.size) }
        }
    }

    impl Drop for WinSharedMemory {
        fn drop(&mut self) {
            unsafe {
                let _ = UnmapViewOfFile(self.view);
                let _ = CloseHandle(self.handle);
            }
        }
    }
}
