//! One recording to a file on this PC, the last moments kept ready, or both from one encoder.
use crate::engine::{Command, Failure, Listener, P, Scene, Signal, failed, listen, set_up, set_up_video, HDR_PEAK, HDR_WHITE};
use crate::obs::{self, Data, Obs, c};
use crate::picture::{Picture, Pictures};
use crate::sources::{self, Listen};
use fireshare_share::protocol::{Codec, Event, Heard, Rate, Record, Replay, Screen, Source, Stopped, Stream, TRACKS, fit, guess};
use std::collections::HashMap;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

#[cfg(windows)]
const MODULES: &[&str] = &["win-capture", "win-wasapi", "obs-ffmpeg", "obs-nvenc", "obs-qsv11", "obs-x264", "obs-outputs", "obs-filters"];
#[cfg(not(windows))]
const MODULES: &[&str] = &["image-source", "obs-ffmpeg", "obs-x264", "obs-outputs", "obs-filters"];

const PROCESSOR: (&str, &str) = ("obs_x264", "Processor (x264)");

/// The graphics cards' encoders for a kind of video, in the order they are tried.
fn encoders(codec: Codec) -> [(&'static str, &'static str); 3] {
    match codec {
        Codec::H264 => [("obs_nvenc_h264_tex", "NVIDIA NVENC"), ("h264_texture_amf", "AMD AMF"), ("obs_qsv11_v2", "Intel Quick Sync")],
        Codec::Hevc => [("obs_nvenc_hevc_tex", "NVIDIA NVENC"), ("h265_texture_amf", "AMD AMF"), ("obs_qsv11_hevc", "Intel Quick Sync")],
        Codec::Av1 => [("obs_nvenc_av1_tex", "NVIDIA NVENC"), ("av1_texture_amf", "AMD AMF"), ("obs_qsv11_av1", "Intel Quick Sync")],
    }
}

/// What to try, in order. Another kind than H.264 falls back to it, and the processor is only
/// used when it was asked for: it takes speed from the game.
fn to_try(codec: Codec, processor: bool, there: &[String]) -> Vec<(Codec, &'static str, &'static str)> {
    let mut list = Vec::new();
    if processor {
        list.push((Codec::H264, PROCESSOR.0, PROCESSOR.1));
    } else {
        list.extend(encoders(codec).map(|(id, name)| (codec, id, name)));
        if codec != Codec::H264 {
            list.extend(encoders(Codec::H264).map(|(id, name)| (Codec::H264, id, name)));
        }
    }
    list.retain(|(_, id, _)| there.iter().any(|t| t == id));
    list
}

/// What an encoder may use.
#[derive(Clone, Copy)]
struct Room {
    rate: Rate,
    kbps: u32,
    most: u32,
    level: u32,
}

impl Room {
    fn of(what: &Record) -> Room {
        let kbps = what.kbps.clamp(500, 200_000);
        let most = if what.most == 0 { kbps + kbps / 2 } else { what.most.clamp(kbps, 400_000) };
        Room { rate: what.rate, kbps, most: if what.rate == Rate::Cbr { kbps } else { most }, level: what.level.clamp(1, 51) }
    }

    /// What the busiest seconds may take, in kilobits, to keep enough memory for them.
    fn busiest(&self, (width, height): (u32, u32), fps: u32, codec: Codec) -> u32 {
        match self.rate {
            Rate::Cqp => guess(width, height, fps, codec, self.level).saturating_mul(3),
            _ => self.most.max(self.kbps * 2),
        }
    }
}

/// For quality at little cost. Looking ahead and tuning for the eye stay off: they use the
/// part of the graphics card that games need.
fn encoder_settings<'a>(obs: &'a Obs, id: &str, codec: Codec, room: Room, hdr: bool) -> Data<'a> {
    let (most, level) = (room.most as i64, room.level as i64);
    // x264 has no name for a constant level, but one for a constant quality, which is better.
    let rate = match room.rate { Rate::Cbr => "CBR", Rate::Vbr => "VBR", Rate::Cqp if id == PROCESSOR.0 => "CRF", Rate::Cqp => "CQP" };
    let d = Data::new(obs).str("rate_control", rate).int("bitrate", room.kbps as i64).int("max_bitrate", most).int("keyint_sec", 2)
        .str("profile", match codec { Codec::H264 => "high", Codec::Hevc if hdr => "main10", _ => "main" });
    // Each only where it counts: x264 would take `crf` for a second limit.
    let d = if room.rate == Rate::Cqp { d.int("cqp", level).int("qpi", level).int("qpp", level).int("qpb", level).int("crf", level) } else { d };
    match id {
        _ if id.starts_with("obs_nvenc") => d.int("bf", 2).str("preset", "p4").str("tune", "hq").str("multipass", "disabled")
            .bool("lookahead", false).bool("adaptive_quantization", false),
        _ if id.ends_with("_amf") => d.str("preset", "balanced"),
        _ if id.starts_with("obs_qsv") => d.str("target_usage", "TU4").str("latency", "normal").int("bframes", 2),
        _ => d.str("preset", "veryfast").bool("use_bufsize", true).int("buffer_size", most),
    }
}

// ---------------------------------------------------------------------------
// The window or the screen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Window,
    Screen,
    Nothing,
}

/// What is known of a game's window now.
#[derive(Clone, Copy)]
struct Now {
    front: bool,
    /// Windows says a game has the screen to itself.
    alone: bool,
    /// Its window is as large as the screen it's on. Without that there is a desktop around it.
    fills: bool,
}

/// Whether a game's window is recorded, or the screen it has to itself.
struct View {
    by_screen: bool,
    shown: Shown,
    /// Since when it isn't alone, though it is in front.
    not_alone: Option<Instant>,
    black: Option<Instant>,
    /// Black for so long that someone should know.
    told: bool,
}

impl View {
    fn new(by_screen: bool) -> View {
        View { by_screen, shown: Shown::Window, not_alone: None, black: None, told: false }
    }

    fn look(&mut self, at: Instant, now: Now) -> Shown {
        if now.front && now.alone && now.fills {
            (self.by_screen, self.not_alone) = (true, None);
        } else if self.by_screen && now.front {
            // It gave the screen back. A moment, since a game does that while it changes size.
            let since = *self.not_alone.get_or_insert(at);
            if !now.fills || at - since >= Duration::from_secs(5) {
                (self.by_screen, self.not_alone) = (false, None);
            }
        }
        self.shown = match (self.by_screen, now.front && now.fills) {
            (false, _) => Shown::Window,
            (true, true) => Shown::Screen,
            // On Alt+Tab nothing of the desktop is recorded.
            (true, false) => Shown::Nothing,
        };
        self.shown
    }

    /// A picture came. Gives back whether that changes what someone should be told.
    fn saw(&mut self, at: Instant, black: bool, now: Now) -> Option<bool> {
        if self.shown == Shown::Nothing || !now.front {
            self.black = None;
            return None;
        }
        if !black {
            self.black = None;
            return std::mem::take(&mut self.told).then_some(false);
        }
        let since = *self.black.get_or_insert(at);
        // Two seconds of nothing from its window: perhaps the screen shows more.
        if at - since >= Duration::from_secs(2) && self.shown == Shown::Window && now.fills {
            (self.by_screen, self.not_alone) = (true, None);
        }
        (at - since >= Duration::from_secs(10) && !std::mem::replace(&mut self.told, true)).then_some(true)
    }
}

/// Something in the scene, once in normal colours and, on a screen in HDR, once more with all
/// of its own turned into normal ones. The first is exact for a game that isn't HDR, and cuts
/// off all that is brighter than its white for one that is. Which it is only shows in its picture.
struct Faces {
    source: P,
    item: P,
    bright: Option<(P, P)>,
}

impl Faces {
    fn new(scene: &Scene, source: &Source, cursor: bool, hdr: bool, twice: bool) -> Option<Faces> {
        let first = sources::recorded(scene.obs, source, cursor, hdr)?;
        let item = scene.add(first, true);
        let bright = twice.then(|| sources::recorded(scene.obs, source, cursor, true)).flatten().map(|p| {
            let item = scene.add(p, true);
            unsafe { (scene.obs.obs_sceneitem_set_visible)(item, false) };
            (p, item)
        });
        Some(Faces { source: first, item, bright })
    }

    fn show(&self, obs: &Obs, on: bool, is_hdr: bool) {
        let bright = self.bright.filter(|_| is_hdr);
        unsafe {
            if let Some((_, item)) = self.bright {
                (obs.obs_sceneitem_set_visible)(item, on && bright.is_some());
            }
            (obs.obs_sceneitem_set_visible)(self.item, on && bright.is_none());
        }
    }
}

// ---------------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------------

/// Everything that is heard, kept up to date as programs and devices come and go.
struct Listening<'a> {
    scene: &'a Scene,
    record: &'a Record,
    streams: Vec<Stream>,
    items: HashMap<(Heard, Listen, bool), (P, P)>,
    looked: Instant,
    /// What takes in this app's own sounds is silent until then: the one for the start.
    quiet_until: Option<Instant>,
}

impl<'a> Listening<'a> {
    fn look(&mut self) {
        self.looked = Instant::now();
        let obs = self.scene.obs;
        let quiet = self.quiet_until.is_some_and(|t| Instant::now() < t);
        if !quiet {
            self.quiet_until = None;
        }
        let everything = self.streams.iter().any(|s| s.heard == Heard::Everything);
        let mut wanted = HashMap::new();
        for s in self.streams.iter().filter(|s| s.loud > 0) {
            for what in sources::listen_to(&s.heard, self.record, everything) {
                wanted.insert((s.heard.clone(), what, s.clean), s.clone());
            }
        }
        self.items.retain(|key, (item, _)| {
            let stay = wanted.contains_key(key);
            if !stay {
                unsafe { (obs.obs_sceneitem_remove)(*item) };
            }
            stay
        });
        for (key, stream) in wanted {
            let Some((_, source)) = self.items.get(&key).copied().or_else(|| {
                let source = sources::hear(obs, &key.1)?;
                unsafe { set_up_sound(obs, source, &stream, 0.0) };
                let item = self.scene.add(source, false);
                self.items.insert(key.clone(), (item, source));
                Some((item, source))
            }) else { continue };
            let silent = quiet && matches!(stream.heard, Heard::Everything | Heard::App);
            unsafe { (obs.obs_source_set_volume)(source, if silent { 0.0 } else { stream.loud.min(200) as f32 / 100.0 }) };
        }
    }
}

unsafe fn set_up_sound(obs: &Obs, source: P, stream: &Stream, volume: f32) {
    unsafe {
        (obs.obs_source_set_volume)(source, volume);
        (obs.obs_source_set_audio_mixers)(source, 1 << stream.track.min(TRACKS - 1) | 1 << TRACKS);
        if stream.clean {
            let settings = Data::new(obs).str("method", "rnnoise");
            let filter = (obs.obs_source_create)(c"noise_suppress_filter_v2".as_ptr(), c"clean".as_ptr(), settings.ptr(), null_mut());
            if !filter.is_null() {
                (obs.obs_source_filter_add)(source, filter);
                (obs.obs_source_release)(filter);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Encoders and outputs
// ---------------------------------------------------------------------------

struct Encoders {
    obs: &'static Obs,
    video: P,
    /// One for each track of the file, then the one with all of it.
    tracks: Vec<P>,
    mix: P,
}

impl Encoders {
    fn new(obs: &'static Obs, id: &str, settings: &Data, tracks: u32) -> Result<Encoders, Failure> {
        let sound = |mixer: u32| unsafe {
            let settings = Data::new(obs).int("bitrate", 192);
            let p = (obs.obs_audio_encoder_create)(c"ffmpeg_aac".as_ptr(), c(&format!("sound {mixer}")).as_ptr(), settings.ptr(), mixer as usize, null_mut());
            if !p.is_null() {
                (obs.obs_encoder_set_audio)(p, (obs.obs_get_audio)());
            }
            p
        };
        let video = unsafe { (obs.obs_video_encoder_create)(c(id).as_ptr(), c"video".as_ptr(), settings.ptr(), null_mut()) };
        let made = Encoders { obs, video, tracks: (0..tracks).map(sound).collect(), mix: sound(TRACKS) };
        if made.video.is_null() || made.mix.is_null() || made.tracks.iter().any(|p| p.is_null()) {
            return Err(failed("Part of OBS is missing."));
        }
        unsafe { (obs.obs_encoder_set_video)(made.video, (obs.obs_get_video)()) };
        Ok(made)
    }
}

impl Drop for Encoders {
    fn drop(&mut self) {
        for p in self.tracks.iter().chain([&self.video, &self.mix]).filter(|p| !p.is_null()) {
            unsafe { (self.obs.obs_encoder_release)(*p) };
        }
    }
}

struct Output {
    obs: &'static Obs,
    p: P,
    signals: Receiver<Signal>,
    // OBS calls into this from threads of its own, until the output is gone.
    _hold: Listener,
    file: String,
    since: Option<Instant>,
    picture: Option<Picture>,
}

impl Output {
    fn new(obs: &'static Obs, kind: &str, file: &str, settings: Data, video: P, sounds: &[P]) -> Result<Output, Failure> {
        let (tx, signals) = channel();
        let hold: Listener = Box::new((tx, obs));
        let p = unsafe { (obs.obs_output_create)(c(kind).as_ptr(), c(kind).as_ptr(), settings.ptr(), null_mut()) };
        if p.is_null() {
            return Err(failed("Part of OBS is missing."));
        }
        let output = Output { obs, p, signals, _hold: hold, file: file.into(), since: None, picture: None };
        unsafe {
            (obs.obs_output_set_video_encoder)(p, video);
            for (i, sound) in sounds.iter().enumerate() {
                (obs.obs_output_set_audio_encoder)(p, *sound, i);
            }
        }
        listen(obs, p, &output._hold, kind == "replay_buffer");
        if !unsafe { (obs.obs_output_start)(p) } {
            let why = output.why();
            return Err(failed(if why.is_empty() { "The encoder would not start.".into() } else { why }));
        }
        Ok(output)
    }

    fn file(obs: &'static Obs, encoders: &Encoders, file: &str) -> Result<Output, Failure> {
        Output::new(obs, "mp4_output", file, Data::new(obs).str("path", file), encoders.video, &encoders.tracks)
    }

    fn replay(obs: &'static Obs, encoders: &Encoders, replay: &Replay, busiest: u32) -> Result<Output, Failure> {
        // It begins at a keyframe, of which there is one every 2 seconds: never less than asked.
        let seconds = replay.seconds.clamp(5, 600) as i64 + 2;
        // Room for the busiest it may get: what doesn't fit is let go early.
        let settings = Data::new(obs).str("directory", &replay.folder).str("format", "%CCYY-%MM-%DD %hh-%mm-%ss").str("extension", "mp4")
            .bool("allow_spaces", true).int("max_time_sec", seconds).int("max_size_mb", seconds * busiest as i64 / 8000 + 64);
        Output::new(obs, "replay_buffer", "", settings, encoders.video, &[encoders.mix])
    }

    fn why(&self) -> String {
        obs::text(unsafe { (self.obs.obs_output_get_last_error)(self.p) })
    }

    /// Waits for it to begin: only then is anything written.
    fn begun(&mut self) -> Result<(), Failure> {
        match self.signals.recv_timeout(Duration::from_secs(15)) {
            Ok(Signal::Started) => self.since = Some(Instant::now()),
            Ok(Signal::Stopped(code)) => return Err(self.broke(code)),
            _ => {
                unsafe { (self.obs.obs_output_force_stop)(self.p) };
                return Err(failed("The encoder didn't start in time."));
            }
        }
        Ok(())
    }

    fn broke(&self, code: i32) -> Failure {
        let why = self.why();
        failed(match code {
            -7 => "The drive is full.".into(),
            _ if !why.is_empty() => why,
            -4 => "The file couldn't be written.".into(),
            -8 => "The encoder stopped.".into(),
            _ => format!("The recording stopped (code {code})."),
        })
    }

    fn seconds(&self) -> f64 {
        self.since.map_or(0.0, |s| s.elapsed().as_secs_f64())
    }

    /// Ends it and waits for what it writes last, without which the file is slow to open.
    fn finish(&self) {
        unsafe { (self.obs.obs_output_stop)(self.p) };
        let until = Instant::now() + Duration::from_secs(30);
        while let Ok(signal) = self.signals.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if let Signal::Stopped(_) = signal {
                break;
            }
        }
    }

    fn saved(&self, seconds: f64) -> Event {
        Event::Saved { file: self.file.clone(), replay: false, seconds, image: self.picture.as_ref().and_then(Picture::jpeg) }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            if (self.obs.obs_output_active)(self.p) {
                (self.obs.obs_output_force_stop)(self.p);
            }
            (self.obs.obs_output_release)(self.p);
        }
    }
}

// ---------------------------------------------------------------------------
// From start to end
// ---------------------------------------------------------------------------

/// Record until it ends. OBS can't be started twice in a process, so neither can this.
pub fn run(root: &Path, what: Record, commands: Receiver<Command>, say: impl Fn(&Event)) {
    sources::hurry();
    let (reason, text) = match record(root, &what, commands, &say) {
        Ok(reason) => (reason, String::new()),
        Err(Failure(reason, text)) => (reason, text),
    };
    say(&Event::Stopped { reason, text });
}

/// The main screen, when none was chosen or the chosen one isn't connected.
fn one_of(source: Source, screens: &[Screen]) -> Source {
    match &source {
        Source::Screen { id } if !screens.iter().any(|s| s.id == *id) => screens.iter().find(|s| s.primary).map_or(source, |s| Source::Screen { id: s.id.clone() }),
        _ => source,
    }
}

/// How long this app's sound for the start takes, with the time it needs to begin.
const START_SOUND: Duration = Duration::from_millis(1500);

fn record(root: &Path, what: &Record, commands: Receiver<Command>, say: &impl Fn(&Event)) -> Result<Stopped, Failure> {
    // The window it was noticed by may be gone already: many games open a small one first.
    let source = what.pid.and_then(sources::window_of).unwrap_or_else(|| what.source.clone());
    let screens = if matches!(source, Source::Screen { .. }) { sources::list().1 } else { vec![] };
    let what = &Record { source: one_of(source, &screens), ..what.clone() };
    let size = sources::inside(&what.source).ok_or(Failure(Stopped::SourceClosed, "That isn't there any more.".into()))?;
    let (fps, room) = (what.fps.clamp(10, 240), Room::of(what));
    let (width, height) = fit(size, what.height.clamp(240, 4320));
    let screen = what.pid.filter(|_| what.screen_too).and(sources::screen_of(&what.source)).filter(|s| *s != what.source);
    // Only where there is something to keep: in normal colours the file plays everywhere.
    let on_hdr = sources::is_hdr(&what.source);
    let mut hdr = what.hdr && what.codec != Codec::H264 && on_hdr;
    let obs = set_up(root, (width, height), fps, Some(&what.source), hdr, MODULES, say)?;

    let twice = on_hdr && !hdr;
    if twice {
        // How bright a white OBS makes room for when it turns HDR into normal colours. Games draw
        // paper at about this. More comes out dark, as OBS leaves much of the rest for the sun.
        unsafe { (obs.obs_set_video_levels)(200.0, HDR_PEAK) };
    }

    let scene = Scene::new(obs, (width, height));
    // The screen lies above the window, and is hidden before anything is recorded.
    let window = Faces::new(&scene, &what.source, what.cursor, hdr, twice).ok_or_else(|| failed("OBS can't capture that."))?;
    let screen = screen.and_then(|s| Faces::new(&scene, &s, what.cursor, hdr, twice));
    let show = |shown: Shown, is_hdr: bool| {
        window.show(obs, shown == Shown::Window, is_hdr);
        if let Some(screen) = &screen {
            screen.show(obs, shown == Shown::Screen, is_hdr);
        }
    };
    let now = || match (what.pid, &screen) {
        (Some(pid), Some(_)) => Now { front: sources::in_front(pid), alone: sources::has_the_screen(), fills: sources::fills_screen(pid) },
        _ => Now { front: true, alone: false, fills: false },
    };
    let mut view = View::new(what.exclusive && screen.is_some());
    let mut shown = view.look(Instant::now(), now());
    let mut is_hdr = twice && what.was_hdr;
    show(shown, is_hdr);
    let mut listening = Listening { scene: &scene, record: what, streams: what.streams.clone(), items: HashMap::new(), looked: Instant::now(),
                                    quiet_until: Some(Instant::now() + Duration::from_secs(3600)) };
    listening.look();

    let tracks = what.streams.iter().map(|s| s.track + 1).max().unwrap_or(1).clamp(1, TRACKS);
    let there = obs.encoders();
    let list = to_try(what.codec, what.processor, &there);
    if list.is_empty() {
        return Err(failed("This PC's graphics card can't record. You can let the processor do it under Quality, which can slow games down."));
    }
    let awaited = window.bright.filter(|_| is_hdr).map_or(window.source, |(source, _)| source);
    // OBS looks for a window once a second. Until it has it, all there is to record is black.
    let until = Instant::now() + Duration::from_millis(2500);
    while shown == Shown::Window && unsafe { (obs.obs_source_get_width)(awaited) } == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut last = failed("The encoder would not start.");
    let mut going = None;
    for (codec, id, name) in list {
        say(&Event::Starting { encoder: name.into() });
        // The one it falls back to can't keep those colours, and OBS turns them into normal ones.
        if hdr && codec == Codec::H264 {
            hdr = false;
            set_up_video(obs, root, (width, height), fps, Some(&what.source), hdr)?;
        }
        let begin = || -> Result<(Encoders, Option<Output>, Option<Output>), Failure> {
            let encoders = Encoders::new(obs, id, &encoder_settings(obs, id, codec, room, hdr), tracks)?;
            let mut file = what.file.as_ref().map(|f| Output::file(obs, &encoders, f)).transpose()?;
            let mut replay = what.replay.as_ref().map(|r| Output::replay(obs, &encoders, r, room.busiest((width, height), fps, codec))).transpose()?;
            for output in [&mut file, &mut replay].into_iter().flatten() {
                output.begun()?;
            }
            Ok((encoders, file, replay))
        };
        match begin() {
            Ok(all) => {
                going = Some((codec, name, all));
                break;
            }
            Err(e) => {
                say(&Event::Log { text: format!("{name}: {}", e.1) });
                last = e;
            }
        }
    }
    let Some((codec, name, (encoders, mut file, replay))) = going else { return Err(last) };
    if file.is_none() && replay.is_none() {
        return Err(failed("There was nothing to record."));
    }
    let recording = |file: bool| Event::Recording { width, height, fps, encoder: name.into(), codec, hdr, file };
    say(&recording(file.is_some()));
    listening.quiet_until = Some(Instant::now() + START_SOUND);

    let pictures = Pictures::new(obs, (width, height));
    // Until it's known whether it is HDR, or for as long as a game may take to get going. Being
    // captured twice costs a game some speed, so after the start it's only a moment now and then.
    let white = sources::white(&what.source).unwrap_or(HDR_WHITE);
    let glance_at = |shown: Shown| match shown {
        Shown::Window => window.bright,
        Shown::Screen => screen.as_ref().and_then(|s| s.bright),
        Shown::Nothing => None,
    }.map(|(source, _)| Pictures::glance(obs, (width, height), source));
    let begun = Instant::now();
    let (mut looking, mut glance, mut look_again) = (twice, glance_at(shown), begun);
    let mut newest: Option<Picture> = None;
    let (mut watched, mut gone, mut counted) = (false, None::<Instant>, Instant::now());
    let mut asked: Vec<Instant> = Vec::new();
    let missed = || unsafe { (obs.obs_get_lagged_frames)() + (obs.video_output_get_skipped_frames)((obs.obs_get_video)()) };
    let (frames_before, missed_before) = (unsafe { (obs.obs_get_total_frames)() }, missed());

    let ended = loop {
        match commands.recv_timeout(Duration::from_millis(50)) {
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break Ok(Stopped::Asked),
            Ok(Command::Keep(Some(path))) if file.is_none() => match Output::file(obs, &encoders, &path).and_then(|mut f| f.begun().map(|_| f)) {
                Ok(f) => {
                    file = Some(f);
                    say(&recording(true));
                    listening.quiet_until = Some(Instant::now() + START_SOUND);
                    listening.look();
                }
                Err(e) => break Err(e),
            },
            // Only the file ends when the last moments are kept as well.
            Ok(Command::Keep(None)) if replay.is_some() => if let Some(f) = file.take() {
                let seconds = f.seconds();
                f.finish();
                say(&f.saved(seconds));
            },
            Ok(Command::SaveReplay) => if let Some(r) = &replay {
                asked.push(Instant::now());
                obs.command(r.p, "save", None);
            },
            Ok(Command::Mark) => if let Some(f) = &file {
                obs.command(f.p, "add_chapter", None);
                say(&Event::Marked { seconds: f.seconds() });
            },
            Ok(Command::Hear(streams)) => {
                listening.streams = streams;
                listening.look();
            }
            Ok(Command::Watch(on)) => watched = on,
            Ok(Command::Bitrate(_) | Command::Keep(_)) | Err(RecvTimeoutError::Timeout) => {}
        }

        let mut broken = None;
        for output in [&file, &replay].into_iter().flatten() {
            while let Ok(signal) = output.signals.try_recv() {
                match signal {
                    Signal::Stopped(code) => broken = Some(output.broke(code)),
                    Signal::Saved => if let Some(path) = obs.command(output.p, "get_last_replay", Some("path")) {
                        let most = what.replay.as_ref().map_or(0, |r| r.seconds.clamp(5, 600)) as f64;
                        if !asked.is_empty() {
                            asked.remove(0);
                        }
                        say(&Event::Saved { file: path, replay: true, seconds: output.seconds().min(most), image: newest.as_ref().and_then(Picture::jpeg) });
                    },
                    Signal::Started => {}
                }
            }
        }
        if let Some(e) = broken {
            break Err(e);
        }
        // OBS says nothing when a replay couldn't be written.
        if asked.first().is_some_and(|t| t.elapsed() > Duration::from_secs(20)) {
            asked.remove(0);
            say(&Event::ReplayFailed);
        }

        let is_there = match (what.pid, &what.source) {
            (Some(pid), _) => sources::runs(pid),
            (None, source) => sources::still_there(source),
        };
        if is_there {
            gone = None;
        } else {
            // A screen can be away for a moment while its size changes.
            let wait = if matches!(what.source, Source::Screen { .. }) { 10 } else { 0 };
            if gone.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(wait) {
                break Ok(Stopped::SourceClosed);
            }
        }

        let state = now();
        let next = view.look(Instant::now(), state);
        if next != shown {
            shown = next;
            show(shown, is_hdr);
            if glance.is_some() {
                glance = glance_at(shown);
            }
            say(&Event::Shown { screen: shown == Shown::Screen });
        }
        let looked: Vec<bool> = glance.iter().flat_map(|g| g.taken.try_iter()).map(|p| p.is_hdr(white)).collect();
        if looked.contains(&true) {
            looking = false;
            if !std::mem::replace(&mut is_hdr, true) {
                show(shown, is_hdr);
                say(&Event::Hdr { on: true });
            }
            // Only now, so that what is shown from here on never stopped.
            glance = None;
        } else if looking && begun.elapsed() >= Duration::from_secs(600) {
            (looking, glance) = (false, None);
            // It was last time. Someone turned it off in the game.
            if std::mem::take(&mut is_hdr) {
                show(shown, is_hdr);
                say(&Event::Hdr { on: false });
            }
        } else if !looked.is_empty() && begun.elapsed() >= Duration::from_secs(20) {
            (glance, look_again) = (None, Instant::now() + Duration::from_secs(10));
        } else if looking && glance.is_none() && Instant::now() >= look_again {
            glance = glance_at(shown);
        }
        while let Ok(picture) = pictures.taken.try_recv() {
            let black = picture.is_black();
            if what.pid.is_some() && let Some(on) = view.saw(Instant::now(), black, state) {
                say(&Event::Black { on });
            }
            if watched && let Some(image) = picture.jpeg() {
                say(&Event::Picture { image });
            }
            if !black {
                // One from a little way in stands for the whole file.
                if let Some(f) = &mut file && (f.picture.is_none() || f.seconds() < 8.0) {
                    f.picture = Some(picture.clone());
                }
                newest = Some(picture);
            }
        }
        if listening.looked.elapsed() >= Duration::from_secs(2) || listening.quiet_until.is_some_and(|t| Instant::now() >= t) {
            listening.look();
        }
        if counted.elapsed() >= Duration::from_secs(1) {
            counted = Instant::now();
            let frames = unsafe { (obs.obs_get_total_frames)() }.saturating_sub(frames_before);
            say(&Event::Going { seconds: file.as_ref().map_or(0.0, Output::seconds), frames, missed: missed().saturating_sub(missed_before) });
        }
    };

    let seconds = file.as_ref().map_or(0.0, Output::seconds);
    if let Some(r) = &replay {
        // One that was just asked for is written first.
        let until = Instant::now() + Duration::from_secs(10);
        while !asked.is_empty() && let Ok(Signal::Saved) = r.signals.recv_timeout(until.saturating_duration_since(Instant::now())) {
            asked.remove(0);
            if let Some(path) = obs.command(r.p, "get_last_replay", Some("path")) {
                say(&Event::Saved { file: path, replay: true, seconds: r.seconds(), image: newest.as_ref().and_then(Picture::jpeg) });
            }
        }
    }
    if let Some(f) = &file {
        if ended.is_ok() {
            f.finish();
        }
        // Also after something went wrong: what was written until then can be watched.
        if std::fs::metadata(&f.file).is_ok_and(|m| m.len() > 0) {
            say(&f.saved(seconds));
        }
    }
    drop((pictures, glance));
    ended
}

/// Which kinds of video this PC can really make: each encoder is started once, for nothing.
pub fn formats(root: &Path, say: impl Fn(&Event)) {
    let found = set_up(root, (1280, 720), 30, None, false, MODULES, &say).map(|obs| {
        let there = obs.encoders();
        let room = Room { rate: Rate::Vbr, kbps: 8000, most: 12000, level: 20 };
        let works = |id: &str, codec: Codec| {
            there.iter().any(|t| t == id) && Encoders::new(obs, id, &encoder_settings(obs, id, codec, room, false), 1)
                .and_then(|e| Output::new(obs, "null_output", "", Data::new(obs), e.video, &e.tracks).and_then(|mut o| o.begun().map(|_| o.finish())))
                .is_ok()
        };
        let codecs = [Codec::H264, Codec::Hevc, Codec::Av1].into_iter().filter(|codec| encoders(*codec).iter().any(|(id, _)| works(id, *codec))).collect();
        (codecs, works(PROCESSOR.0, Codec::H264))
    });
    match found {
        Ok((codecs, processor)) => say(&Event::Formats { codecs, processor }),
        Err(Failure(reason, text)) => say(&Event::Stopped { reason, text }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;
    fn now(front: bool, alone: bool, fills: bool) -> Now {
        Now { front, alone, fills }
    }

    #[test]
    fn a_screen_that_isnt_there() {
        let screen = |id: &str, primary| Screen { id: id.into(), name: String::new(), width: 1920, height: 1080, primary };
        let (all, of) = ([screen("a", false), screen("b", true)], |id: &str| Source::Screen { id: id.into() });
        assert_eq!(one_of(of("a"), &all), of("a"));
        assert_eq!(one_of(of(""), &all), of("b"));
        assert_eq!(one_of(of("unplugged"), &all), of("b"));
        assert_eq!(one_of(of("a"), &[]), of("a"));
        assert_eq!(one_of(Source::Window { handle: 5 }, &all), Source::Window { handle: 5 });
    }

    #[test]
    fn window_or_screen() {
        let t = Instant::now();
        let mut v = View::new(false);
        // A window, in front or not, is recorded as it is. Something else may have the screen.
        assert_eq!(v.look(t, now(true, false, false)), Shown::Window);
        assert_eq!(v.look(t, now(false, false, true)), Shown::Window);
        assert_eq!(v.look(t, now(false, true, true)), Shown::Window);
        // Alone on the screen, and nothing of the desktop on Alt+Tab.
        assert_eq!(v.look(t, now(true, true, true)), Shown::Screen);
        assert_eq!(v.look(t, now(false, false, true)), Shown::Nothing);
        assert_eq!(v.look(t, now(false, false, false)), Shown::Nothing);
        assert_eq!(v.look(t, now(true, true, true)), Shown::Screen);
        // It gives the screen back: at once when there is a desktop around it.
        assert_eq!(v.look(t, now(true, false, true)), Shown::Screen);
        assert_eq!(v.look(t + S(6), now(true, false, true)), Shown::Window);
        v.by_screen = true;
        assert_eq!(v.look(t, now(true, false, false)), Shown::Window);
    }

    #[test]
    fn a_black_window() {
        let t = Instant::now();
        // With a desktop around it the screen is never shown, however long it's black.
        let (mut v, small) = (View::new(false), now(true, false, false));
        v.look(t, small);
        assert_eq!((v.saw(t, true, small), v.saw(t + S(9), true, small), v.saw(t + S(10), true, small)), (None, None, Some(true)));
        assert_eq!(v.look(t + S(10), small), Shown::Window);
        // Told once, and once more when it's over.
        assert_eq!((v.saw(t + S(11), true, small), v.saw(t + S(12), false, small), v.saw(t + S(13), false, small)), (None, Some(false), None));

        let (mut v, full) = (View::new(false), now(true, false, true));
        v.look(t, full);
        v.saw(t, true, full);
        assert_eq!(v.look(t + S(1), full), Shown::Window);
        v.saw(t + S(2), true, full);
        assert_eq!(v.look(t + S(2), full), Shown::Screen);
        // Out of front it's black on purpose, which is nobody's problem.
        let away = now(false, false, true);
        assert_eq!(v.look(t + S(3), away), Shown::Nothing);
        assert_eq!((v.saw(t + S(3), true, away), v.saw(t + S(60), true, away)), (None, None));
    }

    #[test]
    fn which_encoder() {
        let ids = |codec, processor, there: &[&str]| to_try(codec, processor, &there.iter().map(|t| t.to_string()).collect::<Vec<_>>()).iter().map(|e| e.1).collect::<Vec<_>>();
        let nvidia = ["obs_x264", "obs_nvenc_h264_tex", "obs_nvenc_hevc_tex"];
        assert_eq!(ids(Codec::H264, false, &nvidia), ["obs_nvenc_h264_tex"]);
        assert_eq!(ids(Codec::Hevc, false, &nvidia), ["obs_nvenc_hevc_tex", "obs_nvenc_h264_tex"]);
        // No AV1 on this one: H.264 instead of nothing.
        assert_eq!(ids(Codec::Av1, false, &nvidia), ["obs_nvenc_h264_tex"]);
        assert_eq!(ids(Codec::Hevc, false, &["h264_texture_amf", "h265_texture_amf"]), ["h265_texture_amf", "h264_texture_amf"]);
        // The processor never by itself, and always when it was chosen.
        assert!(ids(Codec::H264, false, &["obs_x264"]).is_empty());
        assert_eq!(ids(Codec::Av1, true, &nvidia), ["obs_x264"]);
    }
}
