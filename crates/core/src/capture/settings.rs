//! How game capture is set up on this PC, in `capture.json`. What is read from it, or sent by the
//! interface, is put within bounds before it's used: a file can be edited, and one day it
//! comes from a server.
use fireshare_share::protocol::{Codec, Heard, Rate, Stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// What to do when a game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Begin {
    All,
    Replay,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    Mix,
    Own,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddedGame {
    pub name: String,
    pub program: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// None: "Hearth" among this account's videos.
    pub folder: Option<String>,
    pub start: Begin,
    pub height: u32,
    pub fps: u32,
    pub mbps: u32,
    /// Set by hand rather than one of the presets. Only the interface looks at it, as at `clip_custom`.
    pub custom: bool,
    pub rate: Rate,
    /// The highest bitrate, in Mbps. 0 for half as much again as `mbps`.
    pub most: u32,
    /// The constant quality: lower is sharper.
    pub level: u32,
    pub codec: Codec,
    /// Keep the colours of a screen in HDR. Not with H.264.
    pub hdr: bool,
    pub processor: bool,
    pub replay_on: bool,
    pub replay: u32,
    /// Record the screen while a game has it to itself.
    pub exclusive: bool,
    pub all_audio: bool,
    pub game_sound: bool,
    pub game_loud: u32,
    pub comm_sound: bool,
    pub comm_loud: u32,
    pub comm_track: Track,
    pub comm_device: Option<String>,
    pub mic_sound: bool,
    pub mic_loud: u32,
    pub mic_track: Track,
    /// The microphone's name. None: Windows' default.
    pub mic_device: Option<String>,
    /// The same one as in voice rooms, whose name the interface keeps in `mic_device`.
    pub mic_as_voice: bool,
    pub clean: bool,
    pub voice_sound: bool,
    pub voice_loud: u32,
    pub voice_track: Track,
    pub make_room: bool,
    /// In GB, as the next.
    pub reserve: u32,
    /// 0 for no limit.
    pub limit: u32,
    pub note: bool,
    /// Show on the Capture page what is recorded.
    pub preview: bool,
    pub screen: Option<String>,
    /// What to do for one game, by its name, when that isn't `start`.
    pub rules: BTreeMap<String, Begin>,
    pub added: Vec<AddedGame>,
    pub keys: Keys,
    /// Clips have the session's quality, or the one below.
    pub clip_same: bool,
    pub clip_height: u32,
    pub clip_fps: u32,
    pub clip_mbps: u32,
    pub clip_codec: Codec,
    pub clip_custom: bool,
    /// By `clip_level` instead of `clip_mbps`.
    pub clip_constant: bool,
    pub clip_level: u32,
    pub clip_processor: bool,
    pub clip_speed: Speed,
    /// In kilobits a second.
    pub clip_sound: u32,
    /// Give instant replays that quality too.
    pub clip_replays: bool,
    /// The server uploads go to. None: the home server.
    pub upload_to: Option<String>,
    pub up_clips: bool,
    pub up_sessions: bool,
    /// Put them in a folder of the game's name on the server, where none was named for them.
    pub game_folders: bool,
    /// Only for the one who uploads, rather than on the public feed.
    pub private: bool,
    pub playing: WhilePlaying,
    /// Move clips to the recycle bin once a server has them.
    pub delete_sent: bool,
    /// By the folder's name.
    pub folders: BTreeMap<String, Folder>,
}

/// How long an encoder may think about a clip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    Fast,
    #[default]
    Medium,
    Slow,
}

/// What uploads do while a game is in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhilePlaying {
    Wait,
    Slow,
    CarryOn,
}

/// What someone set for one folder. What is None is as it is for all of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    /// The game's name on the home server. Empty for no game at all.
    pub game: Option<String>,
    pub clips: Option<bool>,
    pub sessions: Option<bool>,
    pub to: Option<String>,
    /// The folder on the server.
    pub remote: Option<String>,
    /// By name: each server has its own numbers for them.
    pub tags: Vec<String>,
}

/// By what each does. Empty for none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub rec: String,
    pub screen: String,
    pub clip: String,
    pub mark: String,
    pub mic: String,
}

impl Default for Keys {
    fn default() -> Keys {
        Keys { rec: "Ctrl Alt F9".into(), screen: "Ctrl Alt F8".into(), clip: "Ctrl Alt F10".into(), mark: "Ctrl Alt F11".into(), mic: String::new() }
    }
}

impl Keys {
    fn all(&mut self) -> [&mut String; 5] {
        [&mut self.rec, &mut self.screen, &mut self.clip, &mut self.mark, &mut self.mic]
    }

    pub fn list(&self) -> [(&'static str, &str); 5] {
        [("rec", &self.rec), ("screen", &self.screen), ("clip", &self.clip), ("mark", &self.mark), ("mic", &self.mic)]
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            folder: None, start: Begin::All, height: 1440, fps: 60, mbps: 40, custom: false, rate: Rate::Vbr, most: 0, level: 20, codec: Codec::H264, hdr: false, processor: false, replay_on: true, replay: 30,
            exclusive: true, all_audio: false, game_sound: true, game_loud: 100, comm_sound: true, comm_loud: 90, comm_track: Track::Mix, comm_device: None,
            mic_sound: true, mic_loud: 85, mic_track: Track::Own, mic_device: None, mic_as_voice: true, clean: true, voice_sound: false, voice_loud: 70,
            voice_track: Track::Mix, make_room: true, reserve: 20, limit: 150, note: true, preview: false, screen: None, rules: BTreeMap::new(), added: vec![], keys: Keys::default(),
            clip_same: false, clip_height: 1080, clip_fps: 60, clip_mbps: 12, clip_codec: Codec::H264, clip_replays: true,
            clip_custom: false, clip_constant: false, clip_level: 23, clip_processor: false, clip_speed: Speed::Medium, clip_sound: 192,
            upload_to: None, up_clips: true, up_sessions: false, game_folders: true, private: false, playing: WhilePlaying::Wait, delete_sent: false, folders: BTreeMap::new(),
        }
    }
}

fn short(text: &mut Option<String>, most: usize) {
    if text.as_ref().is_some_and(|t| t.is_empty() || t.len() > most || t.chars().any(char::is_control)) {
        *text = None;
    }
}

impl Settings {
    /// Each thing by itself: one that makes no sense is as it was at first, and the rest stays.
    pub fn read(value: &Value) -> Settings {
        let mut all = serde_json::to_value(Settings::default()).unwrap_or_default();
        for (name, v) in value.as_object().into_iter().flatten() {
            if all.get(name).is_some() {
                let before = all[name].replace_with(v.clone());
                if serde_json::from_value::<Settings>(all.clone()).is_err() {
                    all[name] = before;
                }
            }
        }
        let mut s: Settings = serde_json::from_value(all).unwrap_or_default();
        s.height = s.height.clamp(480, 2160);
        s.fps = s.fps.clamp(30, 120);
        s.mbps = s.mbps.clamp(2, 120);
        s.replay = s.replay.clamp(15, 300);
        s.clip_height = s.clip_height.clamp(240, 2160);
        s.clip_fps = s.clip_fps.clamp(24, 120);
        s.clip_mbps = s.clip_mbps.clamp(1, 120);
        s.processor &= s.codec == Codec::H264;
        s.hdr &= s.codec != Codec::H264;
        s.most = if s.most == 0 { 0 } else { s.most.clamp(s.mbps, 200) };
        s.level = s.level.clamp(10, 40);
        s.clip_level = s.clip_level.clamp(10, 40);
        s.clip_sound = s.clip_sound.clamp(64, 320);
        for loud in [&mut s.game_loud, &mut s.comm_loud, &mut s.mic_loud, &mut s.voice_loud] {
            *loud = (*loud).min(100);
        }
        // Never nothing: a full drive is what this is there to prevent.
        s.reserve = s.reserve.clamp(5, 1000);
        s.limit = if s.limit == 0 { 0 } else { s.limit.clamp(10, 100_000) };
        short(&mut s.folder, 400);
        for text in [&mut s.comm_device, &mut s.mic_device, &mut s.screen, &mut s.upload_to] {
            short(text, 300);
        }
        s.rules = std::mem::take(&mut s.rules).into_iter().filter(|(name, _)| name.len() <= 200).take(1000).collect();
        s.folders = std::mem::take(&mut s.folders).into_iter().filter(|(name, _)| name.len() <= 400).take(1000).collect();
        for f in s.folders.values_mut() {
            for text in [&mut f.to, &mut f.remote] {
                short(text, 300);
            }
            f.tags.retain(|t| !t.is_empty() && t.len() <= 100);
            f.tags.truncate(20);
            if f.game.as_ref().is_some_and(|g| g.len() > 300) {
                f.game = None;
            }
        }
        s.added.retain(|g| !g.name.trim().is_empty() && g.name.len() <= 200 && g.program.len() <= 1000);
        s.added.truncate(500);
        let mut seen = Vec::new();
        for key in s.keys.all() {
            if !allowed(key) || seen.contains(key) {
                key.clear();
            } else if !key.is_empty() {
                seen.push(key.clone());
            }
        }
        s
    }

    /// With some of it changed, as the interface sends it.
    pub fn with(&self, change: &Value) -> Settings {
        let mut all = serde_json::to_value(self).unwrap_or_default();
        if let (Some(all), Some(change)) = (all.as_object_mut(), change.as_object()) {
            for (k, v) in change.iter().filter(|(k, _)| *k != "folder") {
                all.insert(k.clone(), v.clone());
            }
        }
        Settings::read(&all)
    }

    /// The one that Windows' own dialog gave.
    pub fn with_folder(&self, folder: &std::path::Path) -> Settings {
        Settings { folder: Some(folder.to_string_lossy().into_owned()), ..self.clone() }
    }

    pub fn rule(&self, game: &str) -> Begin {
        self.rules.get(game).copied().unwrap_or(self.start)
    }

    /// What is heard, each on its track. A track that nothing is on isn't made.
    pub fn streams(&self) -> Vec<Stream> {
        let mut out = Vec::new();
        let game = if self.all_audio { Heard::Everything } else { Heard::Game };
        let comm = Heard::Chat { device: self.comm_device.clone() };
        let microphone = Heard::Microphone { device: self.mic_device.clone() };
        // All of the system's sound has this app's voices in it already.
        let voice = self.voice_sound && !(self.all_audio && self.game_sound);
        let list = [(self.game_sound, game, self.game_loud, Track::Mix, false), (self.comm_sound, comm, self.comm_loud, self.comm_track, false),
                    (self.mic_sound, microphone, self.mic_loud, self.mic_track, self.clean), (voice, Heard::App, self.voice_loud, self.voice_track, false)];
        let mixed = list.iter().any(|(on, _, _, track, _)| *on && *track == Track::Mix);
        let mut next = u32::from(mixed);
        for (_, heard, loud, track, clean) in list.into_iter().filter(|l| l.0) {
            let track = if track == Track::Mix { 0 } else { next += 1; next - 1 };
            out.push(Stream { heard, loud, track, clean });
        }
        out
    }
}

trait Replace {
    fn replace_with(&mut self, new: Value) -> Value;
}
impl Replace for Value {
    fn replace_with(&mut self, new: Value) -> Value {
        std::mem::replace(self, new)
    }
}

/// The keys by name, with the numbers Windows has for them.
pub fn number(name: &str) -> Option<u16> {
    let fixed = [("Pause", 0x13), ("ScrollLock", 0x91), ("Insert", 0x2D), ("Delete", 0x2E), ("Home", 0x24), ("End", 0x23), ("PageUp", 0x21), ("PageDown", 0x22),
                 ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28), ("Space", 0x20), ("Tab", 0x09), ("Enter", 0x0D), ("PrintScreen", 0x2C),
                 ("Mouse 4", 0x05), ("Mouse 5", 0x06), ("Minus", 0xBD), ("Equal", 0xBB), ("Comma", 0xBC), ("Period", 0xBE), ("Slash", 0xBF), ("Semicolon", 0xBA),
                 ("Quote", 0xDE), ("BracketLeft", 0xDB), ("BracketRight", 0xDD), ("Backslash", 0xDC), ("Backquote", 0xC0),
                 ("Num Add", 0x6B), ("Num Subtract", 0x6D), ("Num Multiply", 0x6A), ("Num Divide", 0x6F), ("Num Decimal", 0x6E)];
    if let Some((_, n)) = fixed.iter().find(|(f, _)| *f == name) {
        return Some(*n);
    }
    if let Some(n) = name.strip_prefix("Num ").and_then(|n| n.parse::<u16>().ok()).filter(|n| *n <= 9) {
        return Some(0x60 + n);
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x6F + n);
    }
    match name.as_bytes() {
        [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(*c as u16),
        _ => None,
    }
}

/// Whether Ctrl, Alt and Shift are held, and the key's number.
pub type Keyed = (bool, bool, bool, u16);

/// What "Ctrl Alt F9" stands for.
pub fn combination(text: &str) -> Option<Keyed> {
    let (mut rest, mut held) = (text, [false; 3]);
    for (i, name) in ["Ctrl ", "Alt ", "Shift "].iter().enumerate() {
        if let Some(r) = rest.strip_prefix(name) {
            (rest, held[i]) = (r, true);
        }
    }
    number(rest).map(|n| (held[0], held[1], held[2], n))
}

/// Alone only keys nobody types with. The others need Ctrl or Alt.
fn allowed(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    let Some((ctrl, alt, _, n)) = combination(text) else { return false };
    let alone = matches!(n, 0x70..=0x87 | 0x13 | 0x91 | 0x2D | 0x24 | 0x23 | 0x21 | 0x22 | 0x05 | 0x06);
    ctrl || alt || alone
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nonsense_is_left_out_and_the_rest_kept() {
        let s = Settings::read(&json!({"height": 99999, "fps": "fast", "mbps": 25, "reserve": 0, "limit": 3, "codec": "vp9", "start": "replay", "folder": "",
                                       "rules": {"Valheim": "none"}, "unknown": [1], "mic_device": "a\nb", "game_loud": 4000, "keys": {"rec": "Ctrl Alt F9", "clip": "Ctrl Alt F9", "mark": "A", "mic": "Ctrl Alt Nope"}}));
        let d = Settings::default();
        assert_eq!((s.height, s.fps, s.mbps, s.reserve, s.limit, s.codec, s.start, s.game_loud), (2160, 60, 25, 5, 10, Codec::H264, Begin::Replay, 100));
        assert_eq!((s.folder.clone(), s.mic_device.clone()), (None, None));
        // No HDR in H.264, and no highest bitrate below the usual one.
        let o = Settings::read(&json!({"hdr": true, "mbps": 60, "most": 20, "level": 0, "rate": "cqp", "clip_speed": "warp", "clip_sound": 9000}));
        assert_eq!((o.hdr, o.most, o.level, o.rate, o.clip_speed, o.clip_sound), (false, 60, 10, Rate::Cqp, Speed::Medium, 320));
        assert!(Settings::read(&json!({"hdr": true, "codec": "av1"})).hdr);
        assert_eq!((s.rule("Valheim"), s.rule("Other")), (Begin::None, Begin::Replay));
        assert_eq!(s.keys, Keys { rec: "Ctrl Alt F9".into(), screen: "Ctrl Alt F8".into(), clip: "".into(), mark: "".into(), mic: "".into() });
        for odd in [json!(null), json!([1]), json!("x")] {
            assert_eq!(Settings::read(&odd), d);
        }
        // The folder isn't the interface's to name, and the processor makes only H.264.
        let s = s.with(&json!({"folder": "C:\\Windows", "codec": "av1", "processor": true, "make_room": false}));
        assert_eq!((s.folder, s.codec, s.processor, s.make_room, s.mbps), (None, Codec::Av1, false, false, 25));
    }

    #[test]
    fn keys() {
        assert_eq!(combination("Ctrl Alt F9"), Some((true, true, false, 0x78)));
        assert_eq!(combination("Shift Num 4"), Some((false, false, true, 0x64)));
        for good in ["F5", "Pause", "Mouse 4", "Ctrl A", "Alt 7", "Ctrl Alt Shift Num Add", ""] {
            assert!(allowed(good), "{good}");
        }
        for bad in ["A", "Shift A", "7", "Space", "Ctrl", "F25", "Alt Ctrl A", "Enter"] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn tracks() {
        let track = |s: &Settings| s.streams().iter().map(|s| s.track).collect::<Vec<_>>();
        let mut s = Settings { voice_sound: true, ..Default::default() };
        assert_eq!(track(&s), [0, 0, 1, 0]);
        s.voice_track = Track::Own;
        assert_eq!(track(&s), [0, 0, 1, 2]);
        // With nothing on the shared track, the first one is somebody's own.
        (s.game_sound, s.comm_sound) = (false, false);
        assert_eq!(track(&s), [0, 1]);
        // Everything has the voices of this app in it already.
        let s = Settings { voice_sound: true, all_audio: true, ..Default::default() };
        assert_eq!(s.streams().iter().filter(|s| s.heard == Heard::App).count(), 0);
        assert_eq!(s.streams()[0].heard, Heard::Everything);
    }
}
