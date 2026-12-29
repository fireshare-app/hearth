//! Files that were copied, in Explorer say, for pasting into a room. Only looked at when
//! someone pastes. A copied picture that is no file comes from the interface instead.
use std::path::PathBuf;

#[cfg(windows)]
pub fn files() -> Vec<PathBuf> {
    use ::windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use ::windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use std::os::windows::ffi::OsStringExt;
    /// Windows' number for a list of files.
    const CF_HDROP: u32 = 15;

    // One program has it at a time, and never for long.
    let open = (0..10).any(|n| {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        unsafe { OpenClipboard(None) }.is_ok()
    });
    if !open {
        return Vec::new();
    }
    // The list is the clipboard's own: it is good until that is closed, and not ours to free.
    let found = match unsafe { GetClipboardData(CF_HDROP) } {
        Ok(list) => {
            let list = HDROP(list.0);
            let count = unsafe { DragQueryFileW(list, u32::MAX, None) };
            (0..count).map(|n| {
                // Its length comes without the zero at the end, which there has to be room for.
                let mut name = vec![0u16; unsafe { DragQueryFileW(list, n, None) } as usize + 1];
                let length = unsafe { DragQueryFileW(list, n, Some(&mut name)) } as usize;
                PathBuf::from(std::ffi::OsString::from_wide(&name[..length]))
            }).collect()
        }
        Err(_) => Vec::new(),
    };
    let _ = unsafe { CloseClipboard() };
    found
}

#[cfg(not(windows))]
pub fn files() -> Vec<PathBuf> {
    Vec::new()
}
