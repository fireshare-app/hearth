//! How long nobody has touched this PC, so that they can be shown as away. Windows is asked when
//! the last input was, and never what it was. It leaves controllers out of that, so those are
//! looked at here, or someone who plays with one would seem to be gone.
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// How often it's looked at, which is also how soon someone is back.
const EACH: Duration = Duration::from_secs(2);
/// Shorter than this is no matter to anyone, and isn't told.
const LEAST: Duration = Duration::from_secs(60);

/// Tells the interface for how many seconds, again and again while it lasts, and 0 once it's over.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let (mut played, mut told) = (None::<Instant>, false);
        loop {
            std::thread::sleep(EACH);
            let mut idle = untouched();
            // Looking for controllers costs more, and says nothing new while there is other input.
            if idle > EACH * 5 {
                if playing() {
                    played = Some(Instant::now());
                }
                idle = played.map_or(idle, |p| idle.min(p.elapsed()));
            }
            let is = idle >= LEAST;
            if is || told {
                let _ = app.emit_to("main", "idle", if is { idle.as_secs() } else { 0 });
            }
            told = is;
        }
    });
}

/// Between two of Windows' 32-bit counts of milliseconds, which begin again after 49 days.
#[cfg(any(windows, test))]
fn between(then: u32, now: u32) -> Duration {
    Duration::from_millis(now.wrapping_sub(then).into())
}

#[cfg(windows)]
fn untouched() -> Duration {
    use ::windows::Win32::System::SystemInformation::GetTickCount;
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    between(last.dwTime, unsafe { GetTickCount() })
}

#[cfg(not(windows))]
fn untouched() -> Duration {
    Duration::ZERO
}

/// Whether a controller is being used at this moment. One that lies on the desk isn't: its
/// sticks are never quite still, which is what the dead zones are for.
#[cfg(windows)]
fn playing() -> bool {
    use ::windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    (0..4).any(|n| {
        let mut state = XINPUT_STATE::default();
        if unsafe { XInputGetState(n, &mut state) } != 0 {
            return false;
        }
        let pad = state.Gamepad;
        used(pad.wButtons.0, [pad.bLeftTrigger, pad.bRightTrigger], [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY])
    })
}

#[cfg(not(windows))]
fn playing() -> bool {
    false
}

#[cfg(any(windows, test))]
fn used(buttons: u16, triggers: [u8; 2], sticks: [i16; 4]) -> bool {
    // About a third of the way, more than Microsoft's own dead zones, for worn sticks.
    buttons != 0 || triggers.iter().any(|t| *t > 60) || sticks.iter().any(|s| s.unsigned_abs() > 11_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_begins_again() {
        assert_eq!(between(1_000, 61_000), Duration::from_secs(60));
        assert_eq!(between(u32::MAX - 999, 1_000), Duration::from_secs(2));
    }

    #[test]
    fn a_controller_on_the_desk_is_not_used() {
        assert!(!used(0, [0, 12], [2_400, -3_100, 0, 7_800]));
        assert!(used(0x1000, [0, 0], [0; 4]));
        assert!(used(0, [0, 200], [0; 4]));
        assert!(used(0, [0, 0], [0, i16::MIN, 0, 0]));
    }
}
