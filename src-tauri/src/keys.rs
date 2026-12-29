//! Push to talk, in any game. Windows is asked whether the one chosen key is down, a hundred
//! times a second and only during a call. No keyboard hook, which would see every key typed
//! and is what anti-cheat programs look for.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Default)]
struct State {
    /// The chosen key's number, and 0 for none.
    key: AtomicU32,
    in_voice: AtomicBool,
    changed: (Mutex<()>, Condvar),
}

pub struct Keys(Arc<State>);

impl Keys {
    pub fn new(app: AppHandle) -> Keys {
        let state = Arc::new(State::default());
        let mine = state.clone();
        std::thread::spawn(move || {
            let mut was = false;
            loop {
                let key = mine.key.load(Ordering::Relaxed);
                let looking = key != 0 && mine.in_voice.load(Ordering::Relaxed);
                let is = looking && down(key as i32);
                if is != was {
                    was = is;
                    let _ = app.emit_to("main", "talk", is);
                }
                if looking {
                    std::thread::sleep(Duration::from_millis(10));
                } else {
                    let guard = mine.changed.0.lock().unwrap();
                    let _ = mine.changed.1.wait_timeout(guard, Duration::from_secs(5));
                }
            }
        });
        Keys(state)
    }

    pub fn set(&self, key: Option<u16>) {
        // Up to 254: the numbers Windows gives keys and mouse buttons.
        self.0.key.store(key.filter(|k| (1..=254).contains(k)).unwrap_or(0) as u32, Ordering::Relaxed);
        self.0.changed.1.notify_all();
    }

    pub fn in_voice(&self, on: bool) {
        self.0.in_voice.store(on, Ordering::Relaxed);
        self.0.changed.1.notify_all();
    }
}

#[cfg(windows)]
fn down(key: i32) -> bool {
    unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn down(_key: i32) -> bool {
    false
}
