//! Push to talk and the keys of game capture, in any game. Windows is asked whether the chosen
//! keys are down, a hundred times a second during a call and fifty while only a recording's
//! keys could do something. No keyboard hook, which would see every key typed and is what
//! anti-cheat programs look for. Where Windows won't say, over a program that runs as
//! administrator, its own hotkeys stand in for the recording's keys, those with Ctrl or Alt:
//! Windows doesn't tell of a key alone there. Push to talk has no such
//! way there: they don't tell when a key is let go.
//!
//! Someone who turned on the key helper (`crates/keys`) has none of those limits. While it's there, it alone
//! looks at the keys, so that none counts twice.
use crate::{Core, helper};
use fireshare_keys::{Heard, Watch, may_talk, pressed};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
struct State {
    /// The chosen key's number, and 0 for none.
    key: AtomicU32,
    in_voice: AtomicBool,
    helper: Arc<helper::Helper>,
    changed: (Mutex<()>, Condvar),
}

pub struct Keys(Arc<State>);

/// Ctrl, Alt, Shift and a key, and what they do.
type Combination = (&'static str, (bool, bool, bool, u16));

impl Keys {
    pub fn new(app: AppHandle) -> Keys {
        let state = Arc::new(State::default());
        let mine = state.clone();
        std::thread::spawn(move || {
            let (mut talking, mut held) = (false, Vec::new());
            let (mut capture, mut asked): (Vec<Combination>, Option<Instant>) = (vec![], None);
            let mut windows_own = above::Keys::default();
            let (mut link, mut far_talk) = (helper::Link::default(), false);
            loop {
                let key = mine.key.load(Ordering::Relaxed);
                let looking = key != 0 && mine.in_voice.load(Ordering::Relaxed);
                // Which of them do anything changes with what runs.
                if asked.is_none_or(|a| a.elapsed() > Duration::from_millis(500)) {
                    asked = Some(Instant::now());
                    capture = app.try_state::<Core>().map(|c| c.capture.keys()).unwrap_or_default();
                }
                let watch = Watch { keys: capture.iter().map(|k| k.1).collect(), talk: if looking && may_talk(key as u16) { key as u16 } else { 0 } };
                let heard = link.follow(&mine.helper, &watch);
                far_talk &= heard.is_some() && watch.talk != 0;
                let mut hits = Vec::new();
                if let Some(heard) = &heard {
                    windows_own.rest();
                    for h in heard {
                        match h {
                            // What it does may have changed since, or it may do nothing now.
                            Heard::Pressed(k) => {
                                held = vec![k.3];
                                hits.extend(capture.iter().find(|c| c.1 == *k).map(|c| c.0));
                            }
                            Heard::Talk(on) => far_talk = *on && watch.talk != 0,
                            Heard::Hello(_) => {}
                        }
                    }
                // Over a program that runs as administrator, Windows shows this one no keys.
                } else if windows_own.follow(&capture) {
                    hits.extend(windows_own.pressed().map(|(what, keys)| {
                        // It may still be held when another window comes to the front.
                        held = vec![keys.3];
                        what
                    }));
                } else {
                    hits.extend(pressed(&capture, &mut held, down));
                }
                // The helper doesn't look at a key that types, which then works as it does without.
                let is = looking && if heard.is_some() && watch.talk != 0 { far_talk } else { down(key as u16) };
                if is != talking {
                    talking = is;
                    let _ = app.emit_to("main", "talk", is);
                }
                for what in hits {
                    // A recording starts tasks of its own, which takes the runtime this thread isn't in.
                    if let Some(Err(e)) = app.try_state::<Core>().map(|c| tauri::async_runtime::block_on(async { c.capture.press(what) })) {
                        crate::windows::failed(&app, &e);
                    }
                    asked = None;
                }
                let wait = Duration::from_millis(if looking { 10 } else if !capture.is_empty() { 20 } else if link.is_starting(&mine.helper) { 100 } else { 1000 });
                let guard = mine.changed.0.lock().unwrap();
                let _ = mine.changed.1.wait_timeout(guard, wait);
            }
        });
        state.helper.begin();
        Keys(state)
    }

    pub fn helper(&self) -> Arc<helper::Helper> {
        self.0.helper.clone()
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
fn down(key: u16) -> bool {
    unsafe { ::windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn down(_key: u16) -> bool {
    false
}

/// Windows' own hotkeys, for while a program that runs as administrator is in front: a game
/// started by such a Steam is one too. Windows hides from the rest which keys are down there,
/// but tells of these. Not used otherwise, because no other program gets the keys then.
#[cfg(windows)]
mod above {
    use super::Combination;
    use std::time::{Duration, Instant};
    use ::windows::Win32::Foundation::{CloseHandle, HANDLE};
    use ::windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use ::windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey};
    use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};

    /// They belong to the thread that asked for them, which has to be the one that looks.
    #[derive(Default)]
    pub struct Keys {
        front: u32,
        above: bool,
        ours: Option<bool>,
        /// What Windows has now, by the number it was given for each.
        asked: Vec<(i32, Combination)>,
        count: i32,
        last: Option<(&'static str, Instant)>,
    }

    /// A key that is held repeats, which `MOD_NOREPEAT` doesn't always keep from us, and would
    /// stop the recording it just started. So the same one counts again after this long without.
    const APART: Duration = Duration::from_millis(700);

    /// Each as it is, and with Shift held besides, as it often is in a game. Not where that is
    /// another one's own, and none without Ctrl or Alt, which Windows would take and never tell of.
    pub fn both(list: &[Combination]) -> Vec<Combination> {
        let shifted = list.iter().map(|&(what, (c, a, _, key))| (what, (c, a, true, key))).filter(|s| !list.iter().any(|k| k.1 == s.1));
        list.iter().copied().chain(shifted).filter(|(_, (c, a, _, _))| *c || *a).collect()
    }

    impl Keys {
        /// Whether it's these that count now.
        pub fn follow(&mut self, list: &[Combination]) -> bool {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
            // Between two windows there is none in front.
            if pid != 0 && pid != self.front {
                self.front = pid;
                let ours = *self.ours.get_or_insert_with(|| elevated(unsafe { GetCurrentProcess() }));
                self.above = !ours && runs_above(pid);
            }
            self.ask(if self.above { both(list) } else { vec![] });
            self.above
        }

        /// None of them, for when something else looks.
        pub fn rest(&mut self) {
            self.ask(vec![]);
        }

        pub fn ask(&mut self, wanted: Vec<Combination>) {
            self.asked.retain(|(id, k)| wanted.contains(k) || unsafe { UnregisterHotKey(None, *id) }.is_err());
            for k in wanted {
                if self.asked.iter().any(|(_, a)| *a == k) {
                    continue;
                }
                let (ctrl, alt, shift, key) = k.1;
                let with = [(ctrl, MOD_CONTROL), (alt, MOD_ALT), (shift, MOD_SHIFT)].into_iter().filter(|m| m.0).fold(MOD_NOREPEAT, |all, m| HOT_KEY_MODIFIERS(all.0 | m.1.0));
                // A number of its own each time, so that a late press isn't taken for another's.
                self.count = self.count % 0xBFFF + 1;
                // Err when another program has it.
                if unsafe { RegisterHotKey(None, self.count, with, key as u32) }.is_ok() {
                    self.asked.push((self.count, k));
                }
            }
        }

        pub fn pressed(&mut self) -> Option<Combination> {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
                if let Some((_, k)) = self.asked.iter().find(|(id, _)| *id == m.wParam.0 as i32) {
                    let held = self.last.is_some_and(|(what, at)| what == k.0 && at.elapsed() < APART);
                    self.last = Some((k.0, Instant::now()));
                    if !held {
                        return Some(*k);
                    }
                }
            }
            None
        }
    }

    fn elevated(process: HANDLE) -> bool {
        let (mut token, mut is, mut size) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
        unsafe {
            if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
                return true;
            }
            let known = GetTokenInformation(token, TokenElevation, Some((&raw mut is).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut size);
            let _ = CloseHandle(token);
            known.is_ok() && is.TokenIsElevated != 0
        }
    }

    /// One that can't even be asked is taken for one too.
    fn runs_above(pid: u32) -> bool {
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return true };
        let is = elevated(process);
        let _ = unsafe { CloseHandle(process) };
        is
    }
}

#[cfg(not(windows))]
mod above {
    #[derive(Default)]
    pub struct Keys;
    impl Keys {
        pub fn follow(&mut self, _: &[super::Combination]) -> bool {
            false
        }
        pub fn rest(&mut self) {}
        pub fn pressed(&mut self) -> Option<super::Combination> {
            None
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn with_shift_as_well() {
        let (rec, mark): (Combination, Combination) = (("rec", (true, true, false, 0x78)), ("mark", (true, true, true, 0x78)));
        assert_eq!(above::both(&[rec]), [rec, ("rec", (true, true, true, 0x78))]);
        assert_eq!(above::both(&[rec, mark]), [rec, mark]);
        assert_eq!(above::both(&[("mark", (false, false, false, 0x77)), ("clip", (false, false, true, 0x78))]), []);
    }
}
