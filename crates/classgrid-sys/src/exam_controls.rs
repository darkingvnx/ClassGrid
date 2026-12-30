//! Exam Hardware Isolation Controls (F10):
//! - **USB Mass Storage Block:** Disables `USBSTOR` driver start (`Start = 4`) while NEVER touching
//!   USB HID devices (keyboards & mice keep working 100% normally!).
//! - **Clipboard Wipe:** Empties the interactive session clipboard (`EmptyClipboard`) when entering
//!   Exam Mode so students cannot paste pre-copied cheat sheets.

pub const USBSTOR_REG_SUBKEY: &str = r"SYSTEM\CurrentControlSet\Services\USBSTOR";
pub const USBSTOR_START_MANUAL: u32 = 3;
pub const USBSTOR_START_DISABLED: u32 = 4;

#[cfg(windows)]
pub mod win_exam {
    use super::{USBSTOR_REG_SUBKEY, USBSTOR_START_DISABLED, USBSTOR_START_MANUAL};
    use windows::core::PCWSTR;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE,
        REG_DWORD,
    };

    /// Blocks or restores USB Mass Storage flash drives by setting `USBSTOR\Start`
    /// (`4` = blocked, `3` = manual default). USB keyboards/mice use `HIDUSB` and stay unaffected.
    pub fn set_usb_storage_blocked(blocked: bool) -> Result<(), String> {
        let subkey_w: Vec<u16> = USBSTOR_REG_SUBKEY
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let val_w: Vec<u16> = "Start\0".encode_utf16().collect();
        let start_val = if blocked {
            USBSTOR_START_DISABLED
        } else {
            USBSTOR_START_MANUAL
        };

        unsafe {
            let mut hkey = HKEY::default();
            let open_st = RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey_w.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if open_st.is_err() {
                return Err(format!("RegOpenKeyExW(USBSTOR) failed: {:?}", open_st));
            }
            let bytes = start_val.to_le_bytes();
            let set_st = RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), 0, REG_DWORD, Some(&bytes));
            let _ = RegCloseKey(hkey);
            if set_st.is_err() {
                return Err(format!("RegSetValueExW(USBSTOR\\Start) failed: {:?}", set_st));
            }
            Ok(())
        }
    }

    /// Clears the current user session's clipboard (`OpenClipboard` + `EmptyClipboard`).
    /// Must be invoked inside `ClassGrid.SessionHost.exe` (Interactive User Session).
    pub fn clear_system_clipboard() -> Result<(), String> {
        unsafe {
            OpenClipboard(None).map_err(|e| format!("OpenClipboard failed: {e}"))?;
            let res = EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"));
            let _ = CloseClipboard();
            res
        }
    }
}

#[cfg(not(windows))]
pub mod win_exam {
    pub fn set_usb_storage_blocked(_blocked: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn clear_system_clipboard() -> Result<(), String> {
        Ok(())
    }
}
