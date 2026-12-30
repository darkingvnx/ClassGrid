//! Windows Session 0 Isolation bridge, WFP Dynamic Net Blocker, LockDesktop, and SendInput.
//!
//! Compiled natively when targeting Windows (`x86_64-pc-windows-msvc` / `x86_64-pc-windows-gnu`).

#[cfg(windows)]
pub mod win_native {
    use classgrid_proto::control::RemoteInputEvent;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
        FwpmEngineClose0, FwpmEngineOpen0, FWPM_SESSION0, FWPM_SESSION_FLAG_DYNAMIC,
    };
    use windows::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TokenPrimary,
        TokenSessionId, TOKEN_ALL_ACCESS,
    };
    use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, CreateDesktopW, GetThreadDesktop, SwitchDesktop, DESKTOP_CONTROL_FLAGS,
        HDESK,
    };
    use windows::Win32::System::Threading::{
        CreateProcessAsUserW, GetCurrentProcess, GetCurrentThreadId, OpenProcessToken,
        CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    };

    /// Spawns `ClassGrid.SessionHost.exe` from Session 0 (`NT AUTHORITY\SYSTEM`)
    /// directly into the active interactive user's console session while retaining
    /// the `SYSTEM` token (preventing students from killing it via Task Manager).
    pub fn spawn_session_host_in_active_session(exe_path: &str) -> Result<u32, String> {
        unsafe {
            let active_session = WTSGetActiveConsoleSessionId();
            if active_session == 0xFFFF_FFFF {
                return Err("no active interactive console session".into());
            }

            let mut current_token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut current_token)
                .map_err(|e| format!("OpenProcessToken failed: {e}"))?;

            let mut dup_token = HANDLE::default();
            let dup_res = DuplicateTokenEx(
                current_token,
                TOKEN_ALL_ACCESS,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &mut dup_token,
            );
            let _ = CloseHandle(current_token);
            dup_res.map_err(|e| format!("DuplicateTokenEx failed: {e}"))?;

            let set_res = SetTokenInformation(
                dup_token,
                TokenSessionId,
                (&active_session as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            if let Err(e) = set_res {
                let _ = CloseHandle(dup_token);
                return Err(format!("SetTokenInformation(TokenSessionId) failed: {e}"));
            }

            let mut desktop: Vec<u16> = "winsta0\\default\0".encode_utf16().collect();
            let mut cmdline: Vec<u16> = format!("\"{exe_path}\" --session-id {active_session}\0")
                .encode_utf16()
                .collect();

            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                lpDesktop: PWSTR(desktop.as_mut_ptr()),
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();

            let create_res = CreateProcessAsUserW(
                dup_token,
                PCWSTR::null(),
                PWSTR(cmdline.as_mut_ptr()),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                PCWSTR::null(),
                &si,
                &mut pi,
            );
            let _ = CloseHandle(dup_token);

            create_res.map_err(|e| format!("CreateProcessAsUserW failed: {e}"))?;
            let pid = pi.dwProcessId;
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
            Ok(pid)
        }
    }

    /// Injects normalized remote mouse/keyboard events using `SendInput`
    /// (`MOUSEEVENTF_VIRTUALDESK` + `KEYEVENTF_SCANCODE` for multi-monitor & UniKey compatibility).
    pub fn inject_remote_input(event: &RemoteInputEvent) -> Result<(), String> {
        let input = match *event {
            RemoteInputEvent::MouseMove { x_norm, y_norm } => INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: (x_norm.clamp(0.0, 1.0) * 65535.0) as i32,
                        dy: (y_norm.clamp(0.0, 1.0) * 65535.0) as i32,
                        mouseData: 0,
                        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            RemoteInputEvent::MouseButton { button, pressed } => {
                let flags = match (button, pressed) {
                    (0, true) => MOUSEEVENTF_LEFTDOWN,
                    (0, false) => MOUSEEVENTF_LEFTUP,
                    (1, true) => MOUSEEVENTF_RIGHTDOWN,
                    (1, false) => MOUSEEVENTF_RIGHTUP,
                    _ => return Ok(()),
                };
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: 0,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                }
            }
            RemoteInputEvent::MouseWheel { delta_y } => INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: delta_y as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            RemoteInputEvent::KeyScanCode {
                scan_code,
                extended,
                pressed,
            } => {
                let mut flags = KEYEVENTF_SCANCODE;
                if extended {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                if !pressed {
                    flags |= KEYEVENTF_KEYUP;
                }
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: Default::default(),
                            wScan: scan_code,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                }
            }
            RemoteInputEvent::SendCtrlAltDel => {
                // Delegated to Session 0 Service via `SendSAS(FALSE)`
                return Ok(());
            }
        };

        let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err("SendInput returned 0".into());
        }
        Ok(())
    }

    /// RAII guard for an isolated Windows Lock Desktop (`CreateDesktopW` + `SwitchDesktop`).
    /// Dropping this guard (or hitting Dead-man's Switch timeout) automatically restores
    /// the original `Default` desktop so student PCs never freeze permanently.
    pub struct IsolatedLockDesktop {
        original: HDESK,
        lock_desk: HDESK,
    }

    impl IsolatedLockDesktop {
        pub fn enter() -> Result<Self, String> {
            unsafe {
                let original = GetThreadDesktop(GetCurrentThreadId())
                    .map_err(|e| format!("GetThreadDesktop failed: {e}"))?;
                let name: Vec<u16> = "ClassGrid_LockDesktop\0".encode_utf16().collect();
                let lock_desk = CreateDesktopW(
                    PCWSTR(name.as_ptr()),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    0x01FF, // GENERIC_ALL / DESKTOP_ALL_ACCESS
                    None,
                )
                .map_err(|e| format!("CreateDesktopW failed: {e}"))?;

                if let Err(e) = SwitchDesktop(lock_desk) {
                    let _ = CloseDesktop(lock_desk);
                    return Err(format!("SwitchDesktop failed: {e}"));
                }
                Ok(Self {
                    original,
                    lock_desk,
                })
            }
        }
    }

    impl Drop for IsolatedLockDesktop {
        fn drop(&mut self) {
            unsafe {
                let _ = SwitchDesktop(self.original);
                let _ = CloseDesktop(self.lock_desk);
            }
        }
    }

    /// RAII Dynamic Windows Filtering Platform (WFP) session (`FWPM_SESSION_FLAG_DYNAMIC`).
    /// Because the session is dynamic, if `ClassGrid.Service.exe` crashes or is stopped,
    /// Windows BFE automatically removes all Internet-block filters (zero risk of bricked LAN).
    pub struct DynamicWfpSession {
        engine_handle: HANDLE,
    }

    impl DynamicWfpSession {
        pub fn open() -> Result<Self, String> {
            unsafe {
                let mut session = FWPM_SESSION0::default();
                session.flags = FWPM_SESSION_FLAG_DYNAMIC;
                let mut handle = HANDLE::default();
                let status = FwpmEngineOpen0(
                    PCWSTR::null(),
                    10, // RPC_C_AUTHN_WINNT
                    None,
                    Some(&session),
                    &mut handle,
                );
                if status != 0 {
                    return Err(format!("FwpmEngineOpen0 failed with code {status:#x}"));
                }
                Ok(Self {
                    engine_handle: handle,
                })
            }
        }
    }

    impl Drop for DynamicWfpSession {
        fn drop(&mut self) {
            unsafe {
                let _ = FwpmEngineClose0(self.engine_handle);
            }
        }
    }
}
