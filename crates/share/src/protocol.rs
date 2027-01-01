//! One JSON object a line: requests on the helper's stdin, events on its stdout.
//!
//! The share token comes in on stdin and never on the command line, where other programs
//! could read it. When stdin closes, because the app stopped or crashed, the share ends.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Request {
    /// What there is to share. Answered with `Event::Sources`.
    List,
    /// A small picture of one of them. Answered with `Event::Preview`.
    Preview { source: Source },
    /// The icon of a window's app. Answered with `Event::Icon`.
    Icon { handle: i64 },
    Start(Box<Start>),
    SetBitrate { kbps: u32 },
    Stop,
    /// What records: to a file on this PC, never to an address. Ends the program, as a share does.
    Record(Box<Record>),
    /// Writes a file as well while the last moments are kept ready, or with none ends that file.
    Keep { file: Option<String> },
    SaveReplay,
    Mark,
    /// What goes in the recording from now on. The tracks stay as they were at its start.
    Hear { streams: Vec<Stream> },
    /// Pictures of it all the while, for someone who has the preview open.
    Watch { on: bool },
    /// The kinds of video this PC can make. Answered with `Event::Formats`, and the program ends.
    Formats,
    /// Answered with `Event::Devices`.
    Devices,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// One window, by its handle.
    Window { handle: i64 },
    /// A whole screen and whatever is on it, by Windows' name for the display.
    Screen { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    /// Only the shared window's program.
    Program,
    /// Every program that makes a sound, but not this app: friends don't hear themselves.
    Everything,
    None,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub source: Source,
    pub sound: Sound,
    /// The most lines, frames a second and kilobits a second to send.
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    pub cursor: bool,
    /// The server's WHIP address, and the token that lets one share start there.
    pub url: String,
    pub token: String,
    /// The app's process: its own sound is left out.
    pub app_pid: u32,
}

impl std::fmt::Debug for Start {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Start").field("source", &self.source).field("height", &self.height).finish_non_exhaustive()
    }
}

/// A recording to a file, the last moments kept ready, or both from one encoder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub source: Source,
    /// The game's process, for a window: the recording ends with it, not with its window.
    pub pid: Option<u32>,
    /// Record the screen while the game has it to itself, which its window doesn't show.
    pub screen_too: bool,
    /// The game had the screen to itself last time: start with that.
    pub exclusive: bool,
    pub file: Option<String>,
    pub replay: Option<Replay>,
    pub codec: Codec,
    /// On the processor instead of the graphics card. Only H.264.
    pub processor: bool,
    pub height: u32,
    pub fps: u32,
    pub rate: Rate,
    pub kbps: u32,
    /// The highest it may get, for `Rate::Vbr`. 0 for half as much again.
    pub most: u32,
    /// For `Rate::Cqp`: lower is sharper, and larger.
    pub level: u32,
    /// Keep the colours of a screen that is in HDR. Not with H.264.
    pub hdr: bool,
    /// The game showed HDR last time: turn that into normal colours from the start.
    pub was_hdr: bool,
    pub cursor: bool,
    pub streams: Vec<Stream>,
    pub app_pid: u32,
}

/// How an encoder decides what each second may take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rate {
    /// Always the same.
    Cbr,
    /// More for busy scenes, less for quiet ones.
    #[default]
    Vbr,
    /// Whatever the same quality takes.
    Cqp,
}

/// About what a second takes at a constant quality, in kilobits: only known afterwards, and a
/// busy game takes a few times what a quiet one does. The interface has the same (`guess`).
pub fn guess(width: u32, height: u32, fps: u32, codec: Codec, level: u32) -> u32 {
    let one = if codec == Codec::H264 { 0.25 } else { 0.16 };
    (width as f64 * height as f64 * fps as f64 * one * 2f64.powf((20.0 - level as f64) / 6.0) / 1000.0) as u32
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub seconds: u32,
    pub folder: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stream {
    pub heard: Heard,
    /// In percent.
    pub loud: u32,
    /// Counted from 0.
    pub track: u32,
    /// Take the noise out.
    #[serde(default)]
    pub clean: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Heard {
    /// The game's own program.
    Game,
    /// Everything that plays on Windows' usual speakers.
    Everything,
    /// The voices of other apps: what plays on this device, or Windows' one for communication.
    Chat { device: Option<String> },
    /// By its id, by the name a browser gives it, or Windows' usual one.
    Microphone { device: Option<String> },
    /// This app's own sound.
    App,
}

/// The most tracks a file has. The one after them holds all of it, for clips.
pub const TRACKS: u32 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Sources { windows: Vec<Window>, screens: Vec<Screen> },
    /// `image` is empty when it can't be pictured, as here below when it has no icon.
    Preview { source: Source, image: String },
    Icon { handle: i64, image: String },
    /// OBS is set up and connecting.
    Starting { encoder: String },
    Live { width: u32, height: u32, fps: u32, encoder: String },
    /// Once a second while live.
    Stats { kbps: u32, frames: u32, dropped: u32 },
    Stopped { reason: Stopped, text: String },
    Log { text: String },
    /// The last moments are being kept, and with `file` everything is written too.
    Recording { width: u32, height: u32, fps: u32, encoder: String, codec: Codec, hdr: bool, file: bool },
    /// The file, or the last moments, are saved and can be opened.
    Saved { file: String, replay: bool, seconds: f64, image: Option<String> },
    ReplayFailed,
    Marked { seconds: f64 },
    /// Once a second: how long the file is, how many frames there were, and how many of them
    /// the graphics card or the encoder had no time for.
    Going { seconds: f64, frames: u32, missed: u32 },
    /// A JPEG, as an address an <img> takes.
    Picture { image: String },
    /// Nothing has been seen of the game for a while, or it can be seen again.
    Black { on: bool },
    /// The screen is recorded from now on, or the game's window again.
    Shown { screen: bool },
    /// The game shows HDR, which is turned into normal colours, or doesn't any more.
    Hdr { on: bool },
    Formats { codecs: Vec<Codec>, processor: bool },
    Devices { microphones: Vec<Device>, speakers: Vec<Device>, one_for_both: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stopped {
    Asked,
    /// The shared window was closed. The share never moves to another one by itself.
    SourceClosed,
    Disconnected,
    /// The server or something on the way refused it.
    CouldNotConnect,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub handle: i64,
    pub title: String,
    /// The name people know it by, or its file's when it says none.
    pub program: String,
    pub minimized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// The picture's size: the source's shape, no taller than `height`, never made larger, and
/// even both ways, as the encoders need.
pub fn fit(source: (u32, u32), height: u32) -> (u32, u32) {
    let (w, h) = (source.0.max(2) as u64, source.1.max(2) as u64);
    // Sideways screens and wide ones are held to the same number of pixels as 16:9.
    let most = height as u64 * height as u64 * 16 / 9;
    let mut scale = f64::min(1.0, height as f64 / h as f64);
    let pixels = w as f64 * h as f64 * scale * scale;
    if pixels > most as f64 {
        scale *= (most as f64 / pixels).sqrt();
    }
    let even = |v: u64| (((v as f64 * scale) / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// The most lines a picture may have when nothing limits it: as large as the source is.
pub const ANY_HEIGHT: u32 = 4320;

/// The size in H.264: as `fit` has it, and no wider than graphics cards encode that. Only a
/// screen wider than 16:9 gets there, at 4K or as it is.
pub fn fit_h264(source: (u32, u32), height: u32) -> (u32, u32) {
    let (w, h) = fit(source, height);
    if w <= 4096 { (w, h) } else { (4096, ((h as f64 * 2048.0 / w as f64).round() as u32 * 2).max(2)) }
}

/// A recording's size. HEVC and AV1 have room for twice the width of H.264.
pub fn fit_codec(source: (u32, u32), height: u32, codec: Codec) -> (u32, u32) {
    if codec == Codec::H264 { fit_h264(source, height) } else { fit(source, height) }
}

/// Kilobits a second for a picture of games: about 6 Mbps at 1080p30 and 9 at 60.
pub fn bitrate(height: u32, fps: u32) -> u32 {
    let base = match height { 0..=720 => 3000, 721..=1080 => 6000, 1081..=1440 => 10000, _ => 16000 };
    if fps > 30 { base * 3 / 2 } else { base }
}

/// What a share sends once its picture's size is known. Asked for more than 1440 lines, which
/// "as large as it is" does, a smaller source doesn't take what a 4K one would.
pub fn shared_bitrate(asked: u32, size: (u32, u32), height: u32, fps: u32) -> u32 {
    if height <= 1440 {
        return asked;
    }
    // The lines of a 16:9 picture with as many pixels, give or take what `fit` rounded.
    let lines = (size.0 as f64 * size.1 as f64 * 9.0 / 16.0).sqrt() as u32;
    asked.min(bitrate(lines.saturating_sub(8).max(1080), fps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_large_as_it_is() {
        assert_eq!(fit_h264((3840, 2160), ANY_HEIGHT), (3840, 2160));
        assert_eq!(fit_h264((1920, 1080), ANY_HEIGHT), (1920, 1080));
        assert_eq!(fit_h264((2560, 1440), 1080), (1920, 1080));
        for wide in [(5120, 1440), (7680, 4320), (7680, 2160)] {
            let (w, h) = fit_h264(wide, ANY_HEIGHT);
            assert!(w == 4096 && h % 2 == 0, "{w}x{h}");
            assert!((w as f32 / h as f32 - wide.0 as f32 / wide.1 as f32).abs() < 0.02, "{w}x{h}");
        }
        assert_eq!(shared_bitrate(24_000, (3840, 2160), ANY_HEIGHT, 60), 24_000);
        assert_eq!(shared_bitrate(24_000, (2560, 1440), ANY_HEIGHT, 60), 15_000);
        assert_eq!(shared_bitrate(24_000, (1920, 1080), ANY_HEIGHT, 60), 9_000);
        assert_eq!(shared_bitrate(8_000, (3840, 2160), ANY_HEIGHT, 60), 8_000);
        assert_eq!(shared_bitrate(15_000, (1920, 1080), 1440, 60), 15_000);
    }

    #[test]
    fn sizes() {
        assert_eq!(fit((2560, 1440), 1080), (1920, 1080));
        assert_eq!(fit((1280, 720), 1080), (1280, 720));
        assert_eq!(fit((1079, 607), 1080), (1080, 608));
        assert_eq!(fit((3840, 2160), 720), (1280, 720));
        let (w, h) = fit((5120, 1440), 1080); // an ultrawide keeps its shape and the pixel count
        assert!(w * h <= 1920 * 1080 + 4000 && (w as f32 / h as f32 - 3.555).abs() < 0.02, "{w}x{h}");
        assert_eq!(fit((0, 0), 1080), (2, 2));
        let (w, h) = fit((1440, 2560), 1080);
        assert!(h <= 1080 && w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn a_wide_screen_fits_the_encoder() {
        // At 4K it has fewer pixels than 16:9 and is still wider than H.264 goes.
        assert_eq!(fit_codec((5120, 2160), 2160, Codec::H264), (4096, 1728));
        assert_eq!(fit_codec((5120, 1440), 2160, Codec::H264), (4096, 1152));
        for codec in [Codec::Hevc, Codec::Av1] {
            assert_eq!(fit_codec((5120, 2160), 2160, codec), fit((5120, 2160), 2160));
            assert!(fit_codec((5120, 2160), 2160, codec).0 > 4096);
        }
        for codec in [Codec::H264, Codec::Hevc] {
            assert_eq!(fit_codec((3840, 2160), 2160, codec), (3840, 2160));
            assert_eq!(fit_codec((5120, 2160), 1440, codec), fit((5120, 2160), 1440));
        }
    }

    #[test]
    fn the_token_stays_out_of_debug_output() {
        let s = Start { source: Source::Window { handle: 1 }, sound: Sound::None, height: 1, fps: 1, kbps: 1, cursor: true,
                        url: "https://x".into(), token: "SECRET".into(), app_pid: 1 };
        assert!(!format!("{:?}", Request::Start(Box::new(s))).contains("SECRET"));
    }

    #[test]
    fn the_wire() {
        let r: Request = serde_json::from_str(r#"{"do":"preview","source":{"kind":"screen","id":"x"}}"#).unwrap();
        assert_eq!(r, Request::Preview { source: Source::Screen { id: "x".into() } });
        assert_eq!(serde_json::to_string(&Event::Stopped { reason: Stopped::SourceClosed, text: "".into() }).unwrap(),
                   r#"{"event":"stopped","reason":"source_closed","text":""}"#);
    }
}
