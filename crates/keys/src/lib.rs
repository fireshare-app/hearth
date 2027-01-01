//! Hotkeys in games that run as administrator. Windows hides most keys from ordinary programs there, so
//! whoever wants them turns on `hearth-keys.exe`, a small program that runs as administrator too.
//!
//! It is kept as small as it can be, because of those rights:
//! - It looks at the keys the app names, and only says that one of them was pressed.
//! - It refuses any that someone types with, whatever asks for them: a program of the same person
//!   could talk to it as well, and mustn't get to read along in an administrator's window.
//! - It takes nothing else, opens no window or connection, and ends with the app.
//! - It lies in Program Files, where only an administrator can put something else in its place.
use serde::{Deserialize, Serialize};

#[cfg(windows)]
pub mod link;
#[cfg(windows)]
pub mod pipe;
#[cfg(windows)]
pub mod place;
#[cfg(windows)]
pub mod serve;

/// Raised when what the two say to each other changes, and the one that is installed has to be replaced.
pub const VERSION: u32 = 1;

/// Whether Ctrl, Alt and Shift are held, and the key's number.
pub type Keyed = (bool, bool, bool, u16);

/// What the app asks for. Each time it's the whole of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub keys: Vec<Keyed>,
    /// Push to talk's key during a call, and 0 otherwise.
    pub talk: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    Hello(u32),
    Pressed(Keyed),
    Talk(bool),
}

/// More than the app has.
const MOST: usize = 8;

/// The function keys and a few others, and a mouse's side buttons: nobody types with those.
fn is_silent(key: u16) -> bool {
    matches!(key, 0x70..=0x87 | 0x13 | 0x91 | 0x2D | 0x24 | 0x23 | 0x21 | 0x22 | 0x05 | 0x06)
}

/// Whether the helper looks at this one.
pub fn may(key: Keyed) -> bool {
    (1..=254).contains(&key.3) && (key.0 || key.1 || is_silent(key.3))
}

/// The same for push to talk, which may also be one that is only held: the middle mouse button, Shift, Ctrl, Alt or Caps Lock.
pub fn may_talk(key: u16) -> bool {
    is_silent(key) || matches!(key, 0x04 | 0x10..=0x12 | 0x14 | 0xA0..=0xA5)
}

impl Watch {
    /// What is left of it once the helper has refused the rest.
    pub fn allowed(mut self) -> Watch {
        self.keys.retain(|k| may(*k));
        self.keys.truncate(MOST);
        if !may_talk(self.talk) {
            self.talk = 0;
        }
        self
    }
}

/// Which of them was just pressed. Shift may be down for the game, so what is held besides
/// is no matter, unless another combination is made of it.
pub fn pressed<T: Copy>(keys: &[(T, Keyed)], was: &mut Vec<u16>, down: impl Fn(u16) -> bool) -> Option<T> {
    let (ctrl, alt, shift) = (down(0x11), down(0x12), down(0x10));
    let is: Vec<u16> = keys.iter().map(|k| k.1.3).filter(|k| down(*k)).collect();
    let new = keys.iter().filter(|(_, (c, a, s, key))| is.contains(key) && !was.contains(key) && (ctrl || !c) && (alt || !a) && (shift || !s));
    let hit = new.max_by_key(|(_, (c, a, s, _))| *c as u8 + *a as u8 + *s as u8).map(|k| k.0);
    *was = is;
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_once() {
        let keys = [("rec", (true, true, false, 0x78)), ("mark", (false, false, false, 0x78)), ("clip", (false, false, false, 0x79))];
        let mut was = vec![];
        let mut press = |held: &[u16]| pressed(&keys, &mut was, |k| held.contains(&k));
        assert_eq!(press(&[0x11, 0x12]), None);
        assert_eq!(press(&[0x11, 0x12, 0x78]), Some("rec"));
        assert_eq!(press(&[0x11, 0x12, 0x78]), None);
        // Letting go of Ctrl first doesn't make it another one.
        assert_eq!(press(&[0x78]), None);
        assert_eq!(press(&[]), None);
        assert_eq!(press(&[0x78]), Some("mark"));
        assert_eq!(press(&[0x10, 0x79]), Some("clip"));
    }

    #[test]
    fn nothing_anyone_types() {
        let plain = |k| (false, false, false, k);
        // Letters, digits, those of the number pad, Space, Enter, Backspace, signs. Shift makes no difference.
        for key in (0x41..=0x5A).chain(0x30..=0x39).chain(0x60..=0x6F).chain([0x20, 0x0D, 0x08, 0x09, 0xBA, 0xBD, 0xDE, 0, 255, 999]) {
            assert!(!may(plain(key)) && !may((false, false, true, key)) && !may_talk(key), "{key}");
        }
        assert!(may(plain(0x77)) && may(plain(0x05)) && may((true, false, false, 0x41)));
        assert!(may_talk(0x05) && may_talk(0xA2) && may_talk(0x77));
        let asked = Watch { keys: [vec![plain(0x41); 50], vec![plain(0x77); 50]].concat(), talk: 0x56 };
        assert_eq!(asked.allowed(), Watch { keys: vec![plain(0x77); MOST], talk: 0 });
    }
}
