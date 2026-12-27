use std::{io, ptr, time::Duration};

use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            FindWindowExW, GetPropW, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
        },
    },
    core::w,
};

#[cfg(not(test))]
pub(super) const MARKER: *const u16 = w!("NightwavePlaza.Native.Main.1");
#[cfg(test)]
pub(super) const MARKER: *const u16 = w!("NightwavePlaza.Native.Test.Main.1");

#[cfg(not(test))]
const INSTANCE: *const u16 = w!("Local\\NightwavePlaza.Native.1");
#[cfg(test)]
const INSTANCE: *const u16 = w!("Local\\NightwavePlaza.Native.Test.1");

pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire() -> io::Result<Option<Self>> {
        // The lifetime of the kernel object, not ownership of a lock, is the guard.
        let (handle, code) = unsafe {
            let h = CreateMutexW(ptr::null(), 0, INSTANCE);
            (h, GetLastError())
        };
        if handle.is_null() {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        let guard = Self(handle);
        if code != ERROR_ALREADY_EXISTS {
            return Ok(Some(guard));
        }
        // Allow the first process to finish GPU initialization. Never target a
        // browser or a legacy client merely because its window title matches.
        for _ in 0..80 {
            let mut hwnd = ptr::null_mut();
            loop {
                // SAFETY: user32 validates the top-level handles and the strings are static.
                unsafe {
                    hwnd = FindWindowExW(ptr::null_mut(), hwnd, ptr::null(), w!("Nightwave Plaza"));
                    if hwnd.is_null() {
                        break;
                    }
                    if !GetPropW(hwnd, MARKER).is_null() {
                        ShowWindowAsync(hwnd, SW_RESTORE);
                        SetForegroundWindow(hwnd);
                        super::post(hwnd, super::SHOW);
                        return Ok(None);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(None)
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: this instance owns exactly one successful CreateMutexW handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
