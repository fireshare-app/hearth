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
    /// A small picture of one of them. Answered with `Event::Preview`, or nothing.
    Preview { source: Source },
    Start(Box<Start>),
    SetBitrate { kbps: u32 },
    Stop,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Sources { windows: Vec<Window>, screens: Vec<Screen> },
    Preview { source: Source, image: String },
    /// OBS is set up and connecting.
    Starting { encoder: String },
    Live { width: u32, height: u32, fps: u32, encoder: String },
    /// Once a second while live.
    Stats { kbps: u32, frames: u32, dropped: u32 },
    Stopped { reason: Stopped, text: String },
    Log { text: String },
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

#[cfg(test)]
mod tests {
    use super::*;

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
