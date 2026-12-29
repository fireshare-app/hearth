//! Cutting clips with FFmpeg. It gets a list of arguments and never a command line, only
//! files out of the library, and may open nothing else.
use super::settings::Speed;
use crate::{Error, Result};
use fireshare_share::protocol::Codec;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

/// What is in a file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct About {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: Option<Codec>,
    pub tracks: usize,
    pub seconds: f64,
    pub hdr: bool,
}

/// A piece of a session, and what is done to it. Kept with the clip until it's made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub id: u64,
    pub from: f64,
    pub to: f64,
    #[serde(default = "one")]
    pub speed: f64,
    /// Width by height: "16:9", which is as it was recorded, "1:1" or "9:16".
    #[serde(default)]
    pub frame: String,
    /// There is a picture with text on it, to lay over the whole of it.
    #[serde(default)]
    pub text: bool,
    /// How loud each track is, in percent.
    #[serde(default)]
    pub loud: Vec<u32>,
    #[serde(default = "hundred")]
    pub bright: u32,
    #[serde(default = "hundred")]
    pub contrast: u32,
    #[serde(default = "hundred")]
    pub saturate: u32,
    #[serde(default)]
    pub quality: Pick,
}

fn one() -> f64 {
    1.0
}
fn hundred() -> u32 {
    100
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    #[default]
    Set,
    Same,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    pub height: u32,
    pub fps: u32,
    pub room: Room,
    pub codec: Codec,
    /// On the processor also where a graphics card could.
    pub processor: bool,
    pub speed: Speed,
    /// In kilobits a second.
    pub sound: u32,
}

/// What a second of it may take: so many kilobits, or whatever a constant quality takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Room {
    Kbps(u32),
    Level(u32),
}

impl Edit {
    pub fn whole(id: u64, seconds: f64) -> Edit {
        Edit { id, from: 0.0, to: seconds, speed: 1.0, frame: String::new(), text: false, loud: vec![], bright: 100, contrast: 100, saturate: 100, quality: Pick::Set }
    }

    /// Within what there is of the file.
    pub fn checked(mut self, seconds: f64) -> Result<Edit> {
        if ![self.from, self.to, self.speed].iter().all(|n| n.is_finite()) {
            return Err(Error::new("args", "That clip has no start or end."));
        }
        self.from = self.from.clamp(0.0, seconds.max(0.0));
        self.to = self.to.clamp(0.0, seconds.max(0.0));
        if self.to - self.from < 0.5 {
            return Err(Error::new("args", "That clip is too short."));
        }
        self.speed = self.speed.clamp(0.25, 4.0);
        self.loud.truncate(8);
        self.loud.iter_mut().for_each(|l| *l = (*l).min(200));
        self.bright = self.bright.min(200);
        self.contrast = self.contrast.min(200);
        self.saturate = self.saturate.min(300);
        if !["1:1", "9:16"].contains(&self.frame.as_str()) {
            self.frame = "16:9".into();
        }
        Ok(self)
    }

    /// Only a cut: the picture can be taken over as it is.
    fn only_cuts(&self) -> bool {
        self.speed == 1.0 && !self.text && !self.recolours() && !["1:1", "9:16"].contains(&self.frame.as_str())
    }

    fn recolours(&self) -> bool {
        (self.bright, self.contrast, self.saturate) != (100, 100, 100)
    }

    pub fn seconds(&self) -> f64 {
        (self.to - self.from) / self.speed
    }
}

/// An encoder of FFmpeg's, and what it's told.
pub type Encoder = (&'static str, Vec<String>);

/// The encoders of a kind of video: the graphics cards', and the processor's for when none of
/// those work or it was chosen. Each has names of its own for the same things.
pub fn encoders(q: &Quality) -> Vec<Encoder> {
    let names = match q.codec {
        Codec::H264 => ["h264_nvenc", "h264_amf", "h264_qsv", "libx264"],
        Codec::Hevc => ["hevc_nvenc", "hevc_amf", "hevc_qsv", "libx265"],
        Codec::Av1 => ["av1_nvenc", "av1_amf", "av1_qsv", "libaom-av1"],
    };
    let by = |fast, medium, slow| match q.speed { Speed::Fast => fast, Speed::Medium => medium, Speed::Slow => slow };
    let all = names.into_iter().enumerate().map(|(i, name)| {
        let mut a: Vec<String> = Vec::new();
        let mut add = |list: &[&str]| a.extend(list.iter().map(|s| s.to_string()));
        match (i, q.codec) {
            (0, _) => add(&["-preset", by("p3", "p5", "p7"), "-rc", "vbr"]),
            (1, _) => add(&["-quality", by("speed", "balanced", "quality")]),
            (2, _) => add(&["-preset", by("veryfast", "medium", "slower")]),
            (_, Codec::Av1) => add(&["-usage", "good", "-cpu-used", by("8", "6", "4"), "-row-mt", "1"]),
            _ => add(&["-preset", by("veryfast", "medium", "slow")]),
        }
        match q.room {
            Room::Kbps(n) => {
                if i == 1 {
                    add(&["-rc", "vbr_peak"]);
                }
                add(&["-b:v", &format!("{n}k"), "-maxrate", &format!("{}k", n * 3 / 2), "-bufsize", &format!("{}k", n * 2)]);
            }
            Room::Level(n) => {
                // AMD counts in quarters for AV1.
                let (level, qp) = (n.to_string(), if q.codec == Codec::Av1 { n * 4 } else { n }.to_string());
                match i {
                    0 => add(&["-cq", &level, "-b:v", "0"]),
                    1 => add(&["-rc", "cqp", "-qp_i", &qp, "-qp_p", &qp]),
                    2 => add(&["-global_quality", &level]),
                    _ => add(&["-crf", &level, "-b:v", "0"]),
                }
            }
        }
        (name, a)
    });
    all.skip(if q.processor { 3 } else { 0 }).collect()
}

/// The clip's size: the shape it's cut to, no taller than asked or than it was, and even.
pub fn size(about: &About, edit: &Edit, height: u32) -> (u32, u32) {
    let (w, h) = (about.width.max(2) as f64, about.height.max(2) as f64);
    let shape = match edit.frame.as_str() { "1:1" => 1.0, "9:16" => 9.0 / 16.0, _ => w / h };
    let (w, h) = if w / h > shape { (h * shape, h) } else { (w, w / shape) };
    let by = (height as f64 / h).min(1.0);
    let even = |n: f64| ((n * by / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// Changes the colours as the page's own preview does (CSS brightness, contrast and saturate).
fn colours(e: &Edit) -> String {
    let (b, c, s) = (e.bright as f64 / 100.0, e.contrast as f64 / 100.0, e.saturate as f64 / 100.0);
    let line = format!("clip((clip(val*{b:.3},0,255)-127.5)*{c:.3}+127.5,0,255)");
    let part = |own: f64, base: f64| format!("{:.5}", base + (own - base) * s);
    let (r, g, bl) = (0.213, 0.715, 0.072);
    let row = |out: &str, own: usize| {
        let at = |i: usize, base: f64| part(if own == i { 1.0 } else { 0.0 }, base);
        format!("{out}r={}:{out}g={}:{out}b={}", at(0, r), at(1, g), at(2, bl))
    };
    format!("format=gbrp,lutrgb=r='{line}':g='{line}':b='{line}',colorchannelmixer={}:{}:{}", row("r", 0), row("g", 1), row("b", 2))
}

/// HDR in normal colours, as a screen without it needs them: up to about paper (203 nits, which
/// comes out at 85%) nearly as it was, and what is brighter pressed together above that, up to
/// 1000 nits, instead of cut off.
const NORMAL: &str = "zscale=t=linear:npl=250,format=gbrpf32le,zscale=p=bt709,tonemap=mobius:param=0.5:desat=0:peak=4,zscale=t=iec61966-2-1:m=gbr:r=pc,format=gbrp,setparams=color_trc=bt709";

/// All of FFmpeg's arguments. `quality` None takes the picture over as it is, when it can.
pub fn command(source: &Path, about: &About, edit: &Edit, quality: Option<Quality>, encoder: &Encoder, text: Option<&Path>, out: &Path) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut add = |args: &[&str]| a.extend(args.iter().map(OsString::from));
    let length = edit.to - edit.from;
    add(&["-hide_banner", "-nostats", "-loglevel", "error", "-progress", "pipe:1", "-y", "-protocol_whitelist", "file,pipe", "-ss", &format!("{:.3}", edit.from), "-t", &format!("{length:.3}"), "-i"]);
    a.push(source.into());
    if let Some(text) = text {
        a.extend(["-protocol_whitelist", "file,pipe", "-i"].map(OsString::from));
        a.push(text.into());
    }
    let mut graph = Vec::new();
    if let Some(q) = quality {
        let (w, h) = size(about, edit, q.height);
        // Frames that aren't there can't be made up: only slowed down does one need all of them.
        let fps = (q.fps as f64).min((about.fps * edit.speed.max(1.0)).round().max(10.0));
        let mut chain = vec![format!("setpts=(PTS-STARTPTS)/{}", edit.speed), format!("fps={fps}")];
        if ["1:1", "9:16"].contains(&edit.frame.as_str()) {
            chain.push(format!("crop=w='min(iw,ih*{0:.6})':h='min(ih,iw/{0:.6})'", w as f64 / h as f64));
        }
        chain.push(format!("scale={w}:{h}:flags=bicubic,setsar=1"));
        if about.hdr {
            chain.push(NORMAL.into());
        }
        if edit.recolours() {
            chain.push(colours(edit));
        }
        let end = "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[v]";
        if text.is_some() {
            graph.push(format!("[0:v:0]{}[p]", chain.join(",")));
            graph.push(format!("[1:v]scale={w}:{h},format=rgba[t]"));
            graph.push(format!("[p][t]overlay=0:0:format=auto,{end}"));
        } else {
            graph.push(format!("[0:v:0]{},{end}", chain.join(",")));
        }
    }
    if about.tracks > 0 {
        let mut tempo = String::new();
        let mut left = edit.speed;
        while left < 0.5 {
            tempo += "atempo=0.5,";
            left /= 0.5;
        }
        if left != 1.0 {
            tempo += &format!("atempo={left},");
        }
        for i in 0..about.tracks {
            let loud = edit.loud.get(i).copied().unwrap_or(100) as f64 / 100.0;
            graph.push(format!("[0:a:{i}]aresample=48000:async=1:first_pts=0,aformat=channel_layouts=stereo,volume={loud}[a{i}]"));
        }
        let all: String = (0..about.tracks).map(|i| format!("[a{i}]")).collect();
        graph.push(format!("{all}amix=inputs={}:normalize=0:duration=longest,{tempo}apad,atrim=end={:.3}[a]", about.tracks, edit.seconds()));
    }
    let mut add = |args: &[&str]| a.extend(args.iter().map(OsString::from));
    if !graph.is_empty() {
        add(&["-filter_complex", &graph.join(";")]);
    }
    match quality {
        Some(q) => {
            add(&["-map", "[v]", "-c:v", encoder.0]);
            add(&encoder.1.iter().map(String::as_str).collect::<Vec<_>>());
            add(&["-g", &(q.fps * 2).to_string(), "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"]);
        }
        None => add(&["-map", "0:v:0", "-c:v", "copy"]),
    }
    if quality.map_or(about.codec, |q| Some(q.codec)) == Some(Codec::Hevc) {
        add(&["-tag:v", "hvc1"]);
    }
    if about.tracks > 0 {
        add(&["-map", "[a]", "-c:a", "aac", "-b:a", &format!("{}k", quality.map_or(192, |q| q.sound))]);
    }
    add(&["-map_metadata", "-1", "-map_chapters", "-1", "-movflags", "+faststart", "-f", "mp4"]);
    a.push(out.into());
    a
}

fn run(ffmpeg: &Path) -> Command {
    let mut c = Command::new(ffmpeg);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000 | 0x0000_4000); // no window, and behind what someone is doing
    c
}

fn wont_start(_: std::io::Error) -> Error {
    Error::new("clip", "The part of the app that cuts clips would not start. Security software may be holding it back.")
}

/// What FFmpeg says of a file.
fn read(said: &str) -> Option<About> {
    let mut lines = said.lines().map(str::trim);
    let time = said.lines().find_map(|l| l.trim().strip_prefix("Duration: "))?.split(',').next()?;
    let seconds = time.split(':').try_fold(0.0, |all, part| part.parse::<f64>().ok().map(|n| all * 60.0 + n))?;
    let video = lines.find(|l| l.starts_with("Stream #0:") && l.contains(": Video: ") && !l.contains("attached pic"))?;
    let what = video.split(": Video: ").nth(1)?;
    let (width, height) = what.split([',', ' ']).find_map(|p| p.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).filter(|(w, h)| *w >= 16 && *h >= 16))?;
    let fps = what.split(',').find_map(|p| p.trim().strip_suffix(" fps")?.parse().ok()).unwrap_or(30.0);
    let codec = match what.split([' ', ',']).next()? { "h264" => Some(Codec::H264), "hevc" => Some(Codec::Hevc), "av1" => Some(Codec::Av1), _ => None };
    let tracks = said.lines().filter(|l| l.trim().starts_with("Stream #0:") && l.contains(": Audio: ")).count();
    let hdr = ["smpte2084", "arib-std-b67"].iter().any(|t| what.contains(t));
    Some(About { width, height, fps, codec, tracks, seconds, hdr })
}

pub async fn about(ffmpeg: &Path, file: &Path) -> Result<About> {
    // Without anything to make of it, FFmpeg only says what it is.
    let out = run(ffmpeg).args(["-hide_banner", "-protocol_whitelist", "file,pipe", "-i"]).arg(file).output().await.map_err(wont_start)?;
    read(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| Error::new("clip", "That video can't be read. It may be damaged."))
}

/// Makes the clip. `progress` gets how much of it is done, up to 1.
#[allow(clippy::too_many_arguments)]
pub async fn make(ffmpeg: &Path, source: &Path, about: &About, edit: &Edit, quality: Quality, same: bool, text: Option<&Path>, out: &Path, progress: impl Fn(f64)) -> Result<()> {
    if same && edit.only_cuts() {
        return one_try(ffmpeg, command(source, about, edit, None, &("copy", vec![]), None, out), edit.seconds(), &progress).await;
    }
    let mut last = Error::new("clip", "The clip couldn't be made.");
    for encoder in &encoders(&quality) {
        match one_try(ffmpeg, command(source, about, edit, Some(quality), encoder, text, out), edit.seconds(), &progress).await {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn one_try(ffmpeg: &Path, args: Vec<OsString>, seconds: f64, progress: &impl Fn(f64)) -> Result<()> {
    let mut child = run(ffmpeg).args(args).spawn().map_err(wont_start)?;
    let (Some(output), Some(mut errors)) = (child.stdout.take(), child.stderr.take()) else { return Err(Error::new("clip", "The clip couldn't be made.")) };
    let why = tokio::spawn(async move {
        let mut text = Vec::new();
        let _ = errors.read_to_end(&mut text).await;
        String::from_utf8_lossy(&text).into_owned()
    });
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(at) = line.strip_prefix("out_time_us=").and_then(|t| t.parse::<f64>().ok()) {
            progress((at / 1e6 / seconds).clamp(0.0, 1.0));
        }
    }
    let ended = child.wait().await.map_err(wont_start)?;
    if ended.success() {
        return Ok(());
    }
    let why = why.await.unwrap_or_default();
    Err(Error::new("clip", if why.contains("No space left") { "The drive is full, so the clip couldn't be saved.".to_string() } else { "The clip couldn't be made.".into() }))
}

/// A picture from the video, near that time: the nearest whole one before it, which is quick.
pub async fn picture(ffmpeg: &Path, file: &Path, at: f64, height: u32, hdr: bool) -> Result<Vec<u8>> {
    let mut c = run(ffmpeg);
    let look = format!("scale=-2:{height}{}{}", if hdr { "," } else { "" }, if hdr { NORMAL } else { "" });
    c.args(["-hide_banner", "-loglevel", "error", "-protocol_whitelist", "file,pipe", "-skip_frame", "nokey", "-noaccurate_seek", "-ss", &format!("{:.2}", at.max(0.0)), "-i"]).arg(file)
        .args(["-map", "0:v:0", "-frames:v", "1", "-vf", &look, "-c:v", "mjpeg", "-q:v", "4", "-f", "image2pipe", "pipe:1"]);
    let out = tokio::time::timeout(Duration::from_secs(20), c.output()).await.map_err(|_| Error::new("clip", "That took too long."))?.map_err(wont_start)?;
    if out.stdout.is_empty() { Err(Error::new("gone", "There is no picture there.")) } else { Ok(out.stdout) }
}

/// How loud it is at `count` places along the file, each from 0 to 100. A long session isn't
/// read whole for it: a moment at each place will do.
pub async fn wave(ffmpeg: &Path, file: &Path, about: &About, count: usize) -> Vec<u8> {
    use futures_util::{StreamExt, stream};
    if about.tracks == 0 {
        return vec![0; count];
    }
    let step = about.seconds / count as f64;
    let one = |i: usize| async move {
        let at = i as f64 * step;
        let mut c = run(ffmpeg);
        c.args(["-hide_banner", "-loglevel", "error", "-protocol_whitelist", "file,pipe", "-ss", &format!("{at:.2}"), "-t", &format!("{:.2}", step.min(0.6)), "-i"]).arg(file)
            .args(["-map", "0:a:0", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"]);
        let out = tokio::time::timeout(Duration::from_secs(10), c.output()).await.ok().and_then(|o| o.ok()).map(|o| o.stdout).unwrap_or_default();
        loud(&out)
    };
    stream::iter((0..count).map(one)).buffered(4).collect().await
}

/// The same for a stretch short enough to read whole, so that each place is exactly its own time.
pub async fn wave_of(ffmpeg: &Path, file: &Path, about: &About, from: f64, seconds: f64, count: usize) -> Vec<u8> {
    if about.tracks == 0 {
        return vec![0; count];
    }
    let mut c = run(ffmpeg);
    // Sound that starts late or has gaps gets silence there, or all after it would be early.
    c.args(["-hide_banner", "-loglevel", "error", "-protocol_whitelist", "file,pipe", "-ss", &format!("{from:.3}"), "-t", &format!("{seconds:.3}"), "-i"]).arg(file)
        .args(["-map", "0:a:0", "-af", "aresample=8000:async=1:first_pts=0", "-ac", "1", "-f", "s16le", "pipe:1"]);
    let out = tokio::time::timeout(Duration::from_secs(20), c.output()).await.ok().and_then(|o| o.ok()).map(|o| o.stdout).unwrap_or_default();
    places(&out, (seconds * 8000.0) as usize, count)
}

/// `samples` is how many there should be: a file may have less sound than picture.
fn places(sound: &[u8], samples: usize, count: usize) -> Vec<u8> {
    let at = |i: usize| (samples * i / count * 2).min(sound.len());
    (0..count).map(|i| loud(&sound[at(i)..at(i + 1)])).collect()
}

fn loud(sound: &[u8]) -> u8 {
    let n = sound.len() / 2;
    if n == 0 {
        return 0;
    }
    let sum: f64 = sound.as_chunks::<2>().0.iter().map(|b| (i16::from_le_bytes(*b) as f64 / 32768.0).powi(2)).sum();
    // From -50 dB, which is next to silence.
    let db = 10.0 * (sum / n as f64).max(1e-9).log10();
    (((db + 50.0) / 45.0).clamp(0.0, 1.0) * 100.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_keeps_its_time() {
        // Four seconds of picture, and sound only in the second one of three.
        let mut sound = vec![0u8; 8000 * 3 * 2];
        sound[16000..32000].as_chunks_mut::<2>().0.iter_mut().for_each(|b| *b = 20000i16.to_le_bytes());
        let is: Vec<bool> = places(&sound, 32000, 8).iter().map(|l| *l > 50).collect();
        assert_eq!(is, [false, false, true, true, false, false, false, false]);
    }

    fn recording() -> About {
        About { width: 2560, height: 1440, fps: 60.0, codec: Some(Codec::H264), tracks: 2, seconds: 6130.0, hdr: false }
    }
    const CLIPS: Quality = Quality { height: 1080, fps: 60, room: Room::Kbps(12000), codec: Codec::H264, processor: false, speed: Speed::Medium, sound: 192 };
    fn args(edit: &Edit, quality: Option<Quality>, text: bool) -> String {
        command(Path::new("in.mp4"), &recording(), edit, quality, &encoders(&quality.unwrap_or(CLIPS))[0], text.then_some(Path::new("t.png")), Path::new("out.part"))
            .iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")
    }
    fn cut() -> Edit {
        Edit { from: 100.0, to: 130.0, ..Edit::whole(1, 0.0) }
    }

    #[test]
    fn what_ffmpeg_says() {
        let said = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'x.mp4':\n  Metadata:\n    encoder         : OBS\n  Duration: 01:42:10.50, start: 0.000000, bitrate: 40210 kb/s\n  Chapters:\n    Chapter #0:0: start 0.0, end 5.0\n\
            Stream #0:0[0x1](und): Video: hevc (Main) (hvc1 / 0x31637668), yuv420p(tv, bt709), 2560x1440 [SAR 1:1 DAR 16:9], 40000 kb/s, 60 fps, 60 tbr, 15360 tbn (default)\n\
            \x20 Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 160 kb/s (default)\n  Stream #0:2[0x3](und): Audio: aac (LC), 48000 Hz, stereo\nAt least one output file must be specified";
        assert_eq!(read(said), Some(About { width: 2560, height: 1440, fps: 60.0, codec: Some(Codec::Hevc), tracks: 2, seconds: 6130.5, hdr: false }));
        let bright = said.replace("hevc (Main)", "hevc (Main 10)").replace("yuv420p(tv, bt709)", "yuv420p10le(tv, bt2020nc/bt2020/smpte2084, progressive)");
        assert!(read(&bright).is_some_and(|a| a.hdr && (a.width, a.height, a.fps) == (2560, 1440, 60.0)));
        for bad in ["", "Duration: N/A, start", "x.mp4: Invalid data found when processing input"] {
            assert_eq!(read(bad), None);
        }
    }

    #[test]
    fn sizes() {
        let of = |frame: &str, height| size(&recording(), &Edit { frame: frame.into(), ..cut() }, height);
        assert_eq!((of("16:9", 1080), of("16:9", 2160), of("1:1", 1080), of("9:16", 1080), of("9:16", 2160)), ((1920, 1080), (2560, 1440), (1080, 1080), (608, 1080), (810, 1440)));
    }

    #[test]
    fn each_tool() {
        // Only cut, and at the session's quality: the picture is copied. The tracks are mixed into one.
        let same = args(&cut(), None, false);
        assert!(same.contains("-ss 100.000 -t 30.000 -i in.mp4") && same.contains("-c:v copy") && same.contains("amix=inputs=2:normalize=0") && !same.contains("[v]"), "{same}");
        let set = args(&cut(), Some(CLIPS), false);
        assert!(set.contains("scale=1920:1080") && set.contains("-c:v h264_nvenc") && set.contains("-b:v 12000k") && !set.contains("lutrgb") && !set.contains("crop="), "{set}");
        let slow = args(&Edit { speed: 0.25, ..cut() }, Some(CLIPS), false);
        assert!(slow.contains("setpts=(PTS-STARTPTS)/0.25") && slow.contains("atempo=0.5,atempo=0.5,") && slow.contains("atrim=end=120.000"), "{slow}");
        let tall = args(&Edit { frame: "9:16".into(), ..cut() }, Some(CLIPS), false);
        assert!(tall.contains("crop=") && tall.contains("scale=608:1080"), "{tall}");
        assert!(args(&cut(), Some(CLIPS), true).contains("[1:v]scale=1920:1080,format=rgba[t];[p][t]overlay=0:0"));
        let loud = args(&Edit { loud: vec![100, 0], ..cut() }, Some(CLIPS), false);
        assert!(loud.contains("volume=1[a0]") && loud.contains("volume=0[a1]"), "{loud}");
        let grey = args(&Edit { saturate: 0, bright: 120, ..cut() }, Some(CLIPS), false);
        assert!(grey.contains("val*1.200") && grey.contains("rr=0.21300:rg=0.71500:rb=0.07200"), "{grey}");
        // Each way to say how much room there is, and nothing left of the other.
        let own = Quality { room: Room::Level(20), speed: Speed::Slow, sound: 320, ..CLIPS };
        let constant = args(&cut(), Some(own), false);
        assert!(constant.contains("-preset p7 -rc vbr -cq 20 -b:v 0 -g") && !constant.contains("-maxrate") && constant.contains("-b:a 320k"), "{constant}");
        let by = |q: &Quality| encoders(q).into_iter().map(|(name, a)| format!("{name} {}", a.join(" "))).collect::<Vec<_>>();
        assert_eq!(by(&Quality { processor: true, ..own }), ["libx264 -preset slow -crf 20 -b:v 0"]);
        assert!(by(&Quality { codec: Codec::Av1, ..own })[1].contains("-qp_i 80 -qp_p 80"));
        // HDR is turned into normal colours before anything is done to them.
        let hdr = command(Path::new("in.mp4"), &About { hdr: true, ..recording() }, &Edit { bright: 120, ..cut() }, Some(CLIPS), &encoders(&CLIPS)[0], None, Path::new("o"));
        let hdr = hdr.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ");
        assert!(hdr.find("tonemap").unwrap() < hdr.find("lutrgb").unwrap() && !set.contains("tonemap"), "{hdr}");
        // Nothing but files.
        for a in [&same, &set] {
            assert!(a.contains("-protocol_whitelist file,pipe"));
        }
    }

    #[test]
    fn what_makes_no_sense() {
        assert!(Edit { from: f64::NAN, ..cut() }.checked(500.0).is_err());
        assert!(Edit { from: 20.0, to: 10.0, ..cut() }.checked(500.0).is_err());
        assert!(Edit { from: 900.0, to: 910.0, ..cut() }.checked(500.0).is_err());
        let e = Edit { from: -5.0, to: 1e9, speed: 99.0, frame: "x;y".into(), loud: vec![9999; 50], bright: 9999, ..cut() }.checked(500.0).unwrap();
        assert_eq!((e.from, e.to, e.speed, e.frame.as_str(), e.loud.len(), e.loud[0], e.bright), (0.0, 500.0, 4.0, "16:9", 8, 200, 200));
        assert!(!e.only_cuts() && cut().only_cuts());
    }

    #[test]
    fn loudness() {
        let tone = |by: f64| (0..800).flat_map(|i| (((i as f64 * 0.3).sin() * by) as i16).to_le_bytes()).collect::<Vec<_>>();
        assert_eq!((loud(&[]), loud(&tone(0.0))), (0, 0));
        assert!(loud(&tone(300.0)) < loud(&tone(3000.0)) && loud(&tone(30000.0)) > 90);
    }

    /// With a real FFmpeg. Skipped without one:
    ///   FIRESHARE_TEST_FFMPEG=ffmpeg.exe FIRESHARE_TEST_VIDEO=a-recording.mp4
    #[tokio::test]
    async fn real_clips() {
        let (Some(ffmpeg), Some(video)) = (std::env::var_os("FIRESHARE_TEST_FFMPEG"), std::env::var_os("FIRESHARE_TEST_VIDEO")) else { return eprintln!("skipped: no FFmpeg") };
        let (ffmpeg, video) = (Path::new(&ffmpeg), Path::new(&video));
        let folder = crate::capture::library::testing::folder("clips");
        let source = about(ffmpeg, video).await.unwrap();
        let text = folder.join("t.png");
        let made = run(ffmpeg).args(["-loglevel", "error", "-f", "lavfi", "-i", "color=red@0.5:s=320x180,format=rgba", "-frames:v", "1"]).arg(&text).output().await.unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let end = source.seconds.min(5.0);
        let base = Edit { from: 1.0, to: end, ..Edit::whole(1, 0.0) };
        let small = Quality { height: 720, room: Room::Kbps(5000), ..CLIPS };
        let level = Quality { room: Room::Level(23), speed: Speed::Fast, sound: 320, ..small };
        let tries = [
            ("cut", base.clone(), CLIPS, false), ("copy", base.clone(), CLIPS, true), ("slow", Edit { speed: 0.5, ..base.clone() }, small, false), ("fast", Edit { speed: 2.0, ..base.clone() }, small, false),
            ("tall", Edit { frame: "9:16".into(), ..base.clone() }, small, false), ("text", Edit { text: true, ..base.clone() }, small, false),
            ("all", Edit { text: true, bright: 120, contrast: 80, saturate: 150, loud: vec![50, 0], frame: "1:1".into(), ..base.clone() }, small, false),
            ("hevc", base.clone(), Quality { codec: Codec::Hevc, ..small }, false), ("av1", base.clone(), Quality { codec: Codec::Av1, ..small }, false),
            ("level", base.clone(), level, false), ("level hevc", base.clone(), Quality { codec: Codec::Hevc, ..level }, false), ("level av1", base.clone(), Quality { codec: Codec::Av1, ..level }, false),
            ("by processor", base.clone(), Quality { processor: true, ..level }, false), ("by processor hevc", base.clone(), Quality { processor: true, codec: Codec::Hevc, ..level }, false),
            ("by processor av1", base.clone(), Quality { processor: true, codec: Codec::Av1, ..level }, false), ("rate by processor av1", base.clone(), Quality { processor: true, codec: Codec::Av1, ..small }, false),
        ];
        for (name, edit, quality, same) in tries {
            let out = folder.join(format!("{name}.part"));
            let done = std::cell::Cell::new(0.0);
            make(ffmpeg, video, &source, &edit, quality, same, edit.text.then_some(text.as_path()), &out, |at| done.set(at)).await.unwrap_or_else(|e| panic!("{name}: {}", e.text));
            let is = about(ffmpeg, &out).await.unwrap();
            eprintln!("{name}: {is:?}, {} bytes", std::fs::metadata(&out).unwrap().len());
            // Copied, it begins at a whole picture before the cut.
            assert!((is.seconds - edit.seconds()).abs() < if same { 2.5 } else { 0.15 }, "{name}: {} and not {}", is.seconds, edit.seconds());
            assert!(is.tracks == source.tracks.min(1) && (same || (is.width, is.height) == size(&source, &edit, quality.height)) && (same || is.codec == Some(quality.codec)) && done.get() > 0.5, "{name}");
        }
        assert!(picture(ffmpeg, video, 2.0, 132, source.hdr).await.unwrap().starts_with(&[0xff, 0xd8]));
        let wave = wave(ffmpeg, video, &source, 40).await;
        eprintln!("{wave:?}");
        assert_eq!(wave.len(), 40);
        assert_eq!(wave_of(ffmpeg, video, &source, 1.0, 3.0, 30).await.len(), 30);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
