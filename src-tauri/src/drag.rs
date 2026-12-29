//! Keeps windows without a frame of their own movable by their bar.
//!
//! tao (0.38) notes that a drag began, and takes no other until Windows says that one ended. A
//! click that is over before the page's call gets there begins none, so none ends, and the window
//! can't be moved until it's resized. The clicks of a double click are that quick.
//! https://github.com/tauri-apps/tao/issues/1470: once that is fixed, this can go.
use std::ffi::c_void;
use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use ::windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_EXITSIZEMOVE, WM_NCLBUTTONDOWN};

/// Only on the thread the window was made on, which is the main one.
pub fn keep(window: *mut c_void) {
    let _ = unsafe { SetWindowSubclass(HWND(window), Some(follow), 1, 0) };
}

unsafe extern "system" fn follow(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let result = DefSubclassProc(window, message, w, l);
        // Windows moves the window inside that call, so by now it's over or never began. Said
        // again after one that did, it changes nothing.
        if message == WM_NCLBUTTONDOWN {
            SendMessageW(window, WM_EXITSIZEMOVE, None, None);
        }
        result
    }
}
