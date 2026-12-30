//! Windows Service Control Manager (SCM), Service DACL Hardening, Session Change Handler,
//! and Software SAS (`Ctrl+Alt+Del`) policy enabler.

pub const SERVICE_NAME: &str = "ClassGridService";

/// SDDL applied to `ClassGridService` during normal operation:
/// - `SY` (SYSTEM): Full control (`GA`)
/// - `BA` (Built-in Administrators): Read/Query only (`GR`) — prevents casual `sc stop` / `net stop`
/// - `AU` (Authenticated Users): Query status only (`LC` / `RP`)
pub const HARDENED_SERVICE_SDDL: &str = "D:(A;;GA;;;SY)(A;;CCLCSWRPLORC;;;BA)(A;;CCLCSWRPRC;;;AU)";

/// SDDL temporarily restored for 60 seconds after the MSI Custom Action verifies the
/// Argon2id Uninstall Password so Windows Installer can cleanly stop & remove the service.
pub const UNLOCKED_SERVICE_SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;CCLCSWRPRC;;;AU)";

#[cfg(windows)]
pub mod win_scm {
    use super::{HARDENED_SERVICE_SDDL, SERVICE_NAME, UNLOCKED_SERVICE_SDDL};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL, NO_ERROR};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE,
        REG_DWORD,
    };
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, RegisterServiceCtrlHandlerExW,
        SetServiceObjectSecurity, SetServiceStatus, SC_MANAGER_CONNECT, SERVICE_ACCEPT_SESSIONCHANGE,
        SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
        SERVICE_CONTROL_SESSIONCHANGE, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP,
        SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STATUS_HANDLE,
        SERVICE_STOPPED, SERVICE_WIN32_OWN_PROCESS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        WTS_CONSOLE_CONNECT, WTS_SESSION_LOGOFF, WTS_SESSION_LOGON,
    };

    const WRITE_DAC_RIGHT: u32 = 0x0004_0000;

    static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
    static LATEST_ACTIVE_SESSION: AtomicU32 = AtomicU32::new(0);
    static STATUS_HANDLE_RAW: AtomicU32 = AtomicU32::new(0);

    pub fn is_stop_requested() -> bool {
        STOP_REQUESTED.load(Ordering::Acquire)
    }

    pub fn latest_active_session_id() -> u32 {
        LATEST_ACTIVE_SESSION.load(Ordering::Acquire)
    }

    /// Applies DACL hardening on the Windows Service object so neither students nor
    /// unauthorized `sc stop` commands can stop or delete `ClassGridService`.
    pub fn apply_service_dacl(unlock_for_uninstall: bool) -> Result<(), String> {
        let sddl = if unlock_for_uninstall {
            UNLOCKED_SERVICE_SDDL
        } else {
            HARDENED_SERVICE_SDDL
        };
        let svc_w: Vec<u16> = SERVICE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let sddl_w: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();

        unsafe {
            let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
                .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
            let svc = OpenServiceW(scm, PCWSTR(svc_w.as_ptr()), WRITE_DAC_RIGHT);
            let svc = match svc {
                Ok(h) => h,
                Err(e) => {
                    let _ = CloseServiceHandle(scm);
                    return Err(format!("OpenServiceW failed: {e}"));
                }
            };

            let mut sd = PSECURITY_DESCRIPTOR::default();
            let conv = ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl_w.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            );
            let res = match conv {
                Ok(()) => {
                    let r = SetServiceObjectSecurity(svc, DACL_SECURITY_INFORMATION, sd);
                    let _ = LocalFree(HLOCAL(sd.0));
                    r.map_err(|e| format!("SetServiceObjectSecurity failed: {e}"))
                }
                Err(e) => Err(format!("SDDL convert failed: {e}")),
            };

            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            res
        }
    }

    /// Enables Windows `SoftwareSASGeneration = 1` (Services) so `ClassGrid.Service.exe`
    /// can inject remote `Ctrl+Alt+Del` (`SendSAS(FALSE)`) during Remote Control.
    pub fn enable_software_sas_policy() -> Result<(), String> {
        let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System\0"
            .encode_utf16()
            .collect();
        let value_name: Vec<u16> = "SoftwareSASGeneration\0".encode_utf16().collect();
        let val: u32 = 1; // 1 = Services only

        unsafe {
            let mut hkey = HKEY::default();
            let open_res = RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if open_res.is_err() {
                return Err(format!("RegOpenKeyExW failed: {:?}", open_res));
            }
            let bytes = val.to_le_bytes();
            let set_res = RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_DWORD,
                Some(&bytes),
            );
            let _ = RegCloseKey(hkey);
            if set_res.is_err() {
                return Err(format!("RegSetValueExW failed: {:?}", set_res));
            }
            Ok(())
        }
    }

    /// Registers the SCM control handler supporting `SERVICE_CONTROL_SESSIONCHANGE`
    /// (automatic respawn of `SessionHost` on user logon / Fast User Switching).
    pub fn register_scm_handler() -> Result<SERVICE_STATUS_HANDLE, String> {
        let svc_w: Vec<u16> = SERVICE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let handle = RegisterServiceCtrlHandlerExW(
                PCWSTR(svc_w.as_ptr()),
                Some(service_ctrl_handler_ex),
                None,
            )
            .map_err(|e| format!("RegisterServiceCtrlHandlerExW failed: {e}"))?;
            STATUS_HANDLE_RAW.store(handle.0 as usize as u32, Ordering::Release);
            report_service_status(handle, SERVICE_START_PENDING.0, 0);
            Ok(handle)
        }
    }

    pub fn report_running(handle: SERVICE_STATUS_HANDLE) {
        report_service_status(handle, SERVICE_RUNNING.0, 0);
    }

    pub fn report_stopped(handle: SERVICE_STATUS_HANDLE, exit_code: u32) {
        report_service_status(handle, SERVICE_STOPPED.0, exit_code);
    }

    fn report_service_status(handle: SERVICE_STATUS_HANDLE, current_state: u32, exit_code: u32) {
        let controls = if current_state == SERVICE_RUNNING.0 {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN | SERVICE_ACCEPT_SESSIONCHANGE
        } else {
            0
        };
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE(
                current_state,
            ),
            dwControlsAccepted: controls,
            dwWin32ExitCode: exit_code,
            dwServiceSpecificExitCode: 0,
            dwCheckPoint: 0,
            dwWaitHint: 3000,
        };
        unsafe {
            let _ = SetServiceStatus(handle, &status);
        }
    }

    unsafe extern "system" fn service_ctrl_handler_ex(
        control: u32,
        event_type: u32,
        event_data: *mut core::ffi::c_void,
        _context: *mut core::ffi::c_void,
    ) -> u32 {
        match control {
            SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
                STOP_REQUESTED.store(true, Ordering::Release);
                NO_ERROR.0
            }
            SERVICE_CONTROL_SESSIONCHANGE => {
                if !event_data.is_null() {
                    // WTSSESSION_NOTIFICATION layout: { cbSize: u32, dwSessionId: u32 }
                    let session_id = *(event_data as *const u32).add(1);
                    if event_type == WTS_SESSION_LOGON
                        || event_type == WTS_CONSOLE_CONNECT
                    {
                        LATEST_ACTIVE_SESSION.store(session_id, Ordering::Release);
                    } else if event_type == WTS_SESSION_LOGOFF {
                        LATEST_ACTIVE_SESSION.store(0, Ordering::Release);
                    }
                }
                NO_ERROR.0
            }
            SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
            _ => NO_ERROR.0,
        }
    }

    static SERVICE_WORKER: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> =
        std::sync::OnceLock::new();

    unsafe extern "system" fn service_main_entry(_argc: u32, _argv: *mut windows::core::PWSTR) {
        let Ok(handle) = register_scm_handler() else {
            return;
        };
        let _ = apply_service_dacl(false);
        let _ = enable_software_sas_policy();
        report_running(handle);
        if let Some(worker) = SERVICE_WORKER.get() {
            worker();
        }
        report_stopped(handle, 0);
    }

    /// Starts the official Windows Service Control Manager (SCM) dispatcher.
    /// Blocks until SCM stops `ClassGridService`.
    pub fn run_windows_service<F>(worker: F) -> Result<(), String>
    where
        F: Fn() + Send + Sync + 'static,
    {
        use windows::core::PWSTR;
        use windows::Win32::System::Services::{
            StartServiceCtrlDispatcherW, SERVICE_TABLE_ENTRYW,
        };

        let _ = SERVICE_WORKER.set(Box::new(worker));
        let mut name_w: Vec<u16> = SERVICE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let table = [
            SERVICE_TABLE_ENTRYW {
                lpServiceName: PWSTR(name_w.as_mut_ptr()),
                lpServiceProc: Some(service_main_entry),
            },
            SERVICE_TABLE_ENTRYW {
                lpServiceName: PWSTR::null(),
                lpServiceProc: None,
            },
        ];
        unsafe {
            StartServiceCtrlDispatcherW(table.as_ptr())
                .map_err(|e| format!("StartServiceCtrlDispatcherW failed: {e}"))
        }
    }
}
