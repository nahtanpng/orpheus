//! The release build has no console, so `orpheus ls` typed in a terminal would
//! print nowhere. This joins the terminal that started it.

use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE, SetStdHandle,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Redirected streams (a pipe or a file) are kept as they are.
pub fn attach_to_parent() {
    // SAFETY: plain Win32 calls with handles owned by this process.
    unsafe {
        // Started by a `.cmd`, as the hooks are, attaching swaps the inherited
        // pipes for the console, and reading stdin never ends.
        let redirected = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|stream| {
            let handle = GetStdHandle(stream);
            let kept = matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE);
            (stream, kept.then_some(handle))
        });
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (stream, handle) in redirected {
            if let Some(handle) = handle {
                SetStdHandle(stream, handle);
            }
        }
        for (stream, device, access) in [
            (STD_INPUT_HANDLE, "CONIN$", GENERIC_READ),
            (STD_OUTPUT_HANDLE, "CONOUT$", GENERIC_WRITE),
            (STD_ERROR_HANDLE, "CONOUT$", GENERIC_WRITE),
        ] {
            let current = GetStdHandle(stream);
            if !current.is_null() && current != INVALID_HANDLE_VALUE {
                continue;
            }
            let handle = CreateFileW(
                wide(device).as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if handle != INVALID_HANDLE_VALUE {
                SetStdHandle(stream, handle);
            }
        }
    }
}
