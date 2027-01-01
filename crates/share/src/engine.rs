//! Setting OBS up, and one share, from OBS starting to it stopping. `record` is a recording.
use crate::obs::{self, Data, Layout, Obs, c};
use crate::picture::{HDR_LEAST, Pictures};
use crate::sources;
use fireshare_share::protocol::{Event, Request, Source, Start, Stopped, Stream, fit_h264, shared_bitrate, ANY_HEIGHT};
use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

pub type P = *mut c_void;

pub enum Command {
    Bitrate(u32),
    Stop,
    Keep(Option<String>),
    SaveReplay,
    Mark,
    Hear(Vec<Stream>),
    Watch(bool),
}

impl Command {
    pub fn from(request: Request) -> Option<Command> {
        Some(match request {
            Request::SetBitrate { kbps } => Command::Bitrate(kbps),
            Request::Stop => Command::Stop,
            Request::Keep { file } => Command::Keep(file),
            Request::SaveReplay => Command::SaveReplay,
            Request::Mark => Command::Mark,
            Request::Hear { streams } => Command::Hear(streams),
            Request::Watch { on } => Command::Watch(on),
            _ => return None,
        })
    }
}

pub enum Signal {
    Started,
    Stopped(c_int),
    Saved,
}
/// Where OBS tells of an output, from threads of its own. Kept until the output is gone.
pub type Listener = Box<(Sender<Signal>, &'static Obs)>;

/// Has an output's start and end told to `to`.
pub fn listen(obs: &'static Obs, output: P, to: &Listener, replay: bool) {
    let data = (&raw const **to).cast_mut().cast();
    unsafe {
        let handler = (obs.obs_output_get_signal_handler)(output);
        (obs.signal_handler_connect)(handler, c"start".as_ptr(), on_start, data);
        (obs.signal_handler_connect)(handler, c"stop".as_ptr(), on_stop, data);
        if replay {
            (obs.signal_handler_connect)(handler, c"saved".as_ptr(), on_saved, data);
        }
    }
}

/// Ends of the encoders' names, best first: the graphics cards', then the processor.
pub const ENCODERS: &[(&str, &str)] = &[
    ("obs_nvenc_h264_tex", "NVIDIA NVENC"),
    ("h264_texture_amf", "AMD AMF"),
    ("obs_qsv11_v2", "Intel Quick Sync"),
    ("obs_x264", "Processor (x264)"),
];

/// Everything a share needs and nothing more: no browser source, scripting or remote control.
#[cfg(windows)]
const MODULES: &[&str] = &["win-capture", "win-wasapi", "obs-ffmpeg", "obs-nvenc", "obs-qsv11", "obs-x264", "obs-webrtc"];
#[cfg(not(windows))]
const MODULES: &[&str] = &["image-source", "obs-ffmpeg", "obs-x264", "obs-webrtc"];

fn encoder_settings<'a>(obs: &'a Obs, id: &str, kbps: u32, fps: u32) -> Data<'a> {
    // A keyframe every second: OBS doesn't answer a request for one, so it is how long
    // someone who starts watching waits for a picture.
    let d = Data::new(obs).str("rate_control", "CBR").int("bitrate", kbps as i64).int("keyint_sec", 1).int("bf", 0)
        .bool("repeat_headers", true).str("profile", "high");
    match id {
        "obs_nvenc_h264_tex" => d.str("preset", "p4").str("tune", "ull").str("multipass", "disabled").bool("lookahead", false),
        "h264_texture_amf" => d.str("preset", if fps > 30 { "speed" } else { "balanced" }),
        "obs_qsv11_v2" => d.str("target_usage", "TU6").str("latency", "ultra-low").int("bframes", 0).int("max_bitrate", kbps as i64),
        _ => d.str("preset", if fps > 30 { "ultrafast" } else { "veryfast" }).str("tune", "zerolatency").int("buffer_size", (kbps / 2) as i64)
              .bool("use_bufsize", true),
    }
}

unsafe extern "C" fn on_start(data: P, _call: P) {
    let _ = unsafe { &*(data as *const (Sender<Signal>, &'static Obs)) }.0.send(Signal::Started);
}

unsafe extern "C" fn on_saved(data: P, _call: P) {
    let _ = unsafe { &*(data as *const (Sender<Signal>, &'static Obs)) }.0.send(Signal::Saved);
}

unsafe extern "C" fn on_stop(data: P, call: P) {
    let (tx, obs) = unsafe { &*(data as *const (Sender<Signal>, &'static Obs)) };
    let mut code: i64 = 0;
    unsafe { (obs.calldata_get_data)(call, c"code".as_ptr(), (&raw mut code).cast(), 8) };
    let _ = tx.send(Signal::Stopped(code as c_int));
}

/// How bright plain white is on an HDR screen, and the brightest there is, in nits: what OBS
/// takes when nobody says.
pub const HDR_WHITE: f32 = 300.0;
pub const HDR_PEAK: f32 = 1000.0;

pub struct Failure(pub Stopped, pub String);

pub fn failed(text: impl Into<String>) -> Failure {
    Failure(Stopped::Failed, text.into())
}

/// Run a share until it ends. OBS can't be started twice in a process, so neither can this.
pub fn run(root: &Path, start: Start, commands: Receiver<Command>, say: impl Fn(&Event)) {
    *obs::SECRET.lock().unwrap() = start.token.clone();
    let (reason, text) = match share(root, &start, commands, &say) {
        Ok(reason) => (reason, String::new()),
        Err(Failure(reason, text)) => (reason, text),
    };
    let text = if start.token.is_empty() { text } else { text.replace(&start.token, "[token]") };
    say(&Event::Stopped { reason, text });
}

/// OBS, ready for a picture of this size from there.
pub fn set_up(root: &Path, size: (u32, u32), fps: u32, source: Option<&Source>, hdr: bool, modules: &[&str], say: &impl Fn(&Event)) -> Result<&'static Obs, Failure> {
    let layout = Layout::new(root);
    let obs = obs::open(&layout).map_err(failed)?;
    unsafe {
        // Nowhere to keep settings, by a name no folder can have. A plugin that finds a place
        // to keep some asks OBS's website for updates to it, and nobody asked for that.
        if !(obs.obs_startup)(c"en-US".as_ptr(), c"<>|?*".as_ptr(), null_mut()) {
            return Err(failed("OBS would not start."));
        }
        // OBS would otherwise watch the keyboard for its hotkeys. There are none here.
        (obs.obs_hotkey_enable_background_press)(false);
        (obs.obs_add_data_path)(c(&format!("{}/", obs::slashes(&layout.data))).as_ptr());
        if !(obs.obs_reset_audio)(&obs::AudioInfo { samples_per_sec: 48_000, speakers: 2 }) {
            return Err(failed("OBS could not set up sound."));
        }
    }
    set_up_video(obs, root, size, size, fps, source, hdr)?;
    unsafe {
        // OBS leaves both at zero and divides by the first to show an HDR screen, which comes
        // out black. Its own window sets them here too.
        let white = source.and_then(sources::white).unwrap_or(HDR_WHITE).clamp(80.0, 1000.0);
        (obs.obs_set_video_levels)(white, HDR_PEAK);
    }
    let loaded = obs.load_modules(&layout, modules);
    for (name, ok) in modules.iter().zip(&loaded) {
        if !ok {
            say(&Event::Log { text: format!("{name} is not available") });
        }
    }
    Ok(obs)
}

/// The size, speed and colours of what is made. Can be done again while nothing is encoded.
/// What is shown is laid out on the canvas, and encoded in `size`.
pub fn set_up_video(obs: &Obs, root: &Path, canvas: (u32, u32), size: (u32, u32), fps: u32, source: Option<&Source>, hdr: bool) -> Result<(), Failure> {
    let graphics = c(&obs::slashes(&Layout::new(root).graphics));
    let (output_format, colorspace) = if hdr { (obs::FORMAT_P010, obs::COLORSPACE_2100_PQ) } else { (obs::FORMAT_NV12, obs::COLORSPACE_709) };
    let mut video = obs::VideoInfo {
        graphics_module: graphics.as_ptr(), fps_num: fps, fps_den: 1, base_width: canvas.0, base_height: canvas.1,
        output_width: size.0, output_height: size.1, output_format, adapter: source.map_or(0, sources::adapter),
        gpu_conversion: true, colorspace, range: obs::RANGE_PARTIAL, scale_type: obs::SCALE_BICUBIC,
    };
    match unsafe { (obs.obs_reset_video)(&mut video) } {
        0 => Ok(()),
        code => Err(failed(format!("OBS could not use the graphics card (code {code})."))),
    }
}

fn share(root: &Path, start: &Start, commands: Receiver<Command>, say: &impl Fn(&Event)) -> Result<Stopped, Failure> {
    let size = sources::size(&start.source).ok_or(Failure(Stopped::SourceClosed, "That isn't there any more.".into()))?;
    let fps = start.fps.clamp(5, 60);
    let most = start.height.clamp(240, ANY_HEIGHT);
    let (width, height) = fit_h264(size, most);
    let kbps = shared_bitrate(start.kbps.clamp(300, 50_000), (width, height), most, fps);
    let obs = set_up(root, (width, height), fps, Some(&start.source), false, MODULES, say)?;

    let scene = Scene::new(obs, (width, height));
    let mut colours = Colours::new(&scene, start).ok_or_else(|| failed("OBS can't capture that."))?;
    let mut sounds = Sounds::new(&scene, start);
    sounds.look();

    let there = obs.encoders();
    let mut last = failed("There is no way to encode video on this PC.");
    for (id, name) in ENCODERS.iter().filter(|(id, _)| there.iter().any(|t| t == id)) {
        say(&Event::Starting { encoder: (*name).into() });
        match Sending::new(obs, start, id, kbps, fps) {
            Ok(sending) => {
                let live = Event::Live { width, height, fps, encoder: (*name).into() };
                match sending.run(start, &commands, &mut sounds, &mut colours, say, live) {
                    // The encoder didn't work: a card can list one it can't run now.
                    Err(Failure(Stopped::Failed, text)) => {
                        say(&Event::Log { text: format!("{name}: {text}") });
                        last = failed(text);
                    }
                    other => return other,
                }
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub struct Scene {
    pub obs: &'static Obs,
    scene: P,
    size: (u32, u32),
}

impl Scene {
    pub fn new(obs: &'static Obs, size: (u32, u32)) -> Scene {
        unsafe {
            let scene = (obs.obs_scene_create)(c"share".as_ptr());
            (obs.obs_set_output_source)(0, (obs.obs_scene_get_source)(scene));
            Scene { obs, scene, size }
        }
    }

    /// Puts it in, and hands our hold on it over to the scene.
    pub fn add(&self, source: P, picture: bool) -> P {
        unsafe {
            let item = (self.obs.obs_scene_add)(self.scene, source);
            if picture {
                // Kept whole and in shape as a window changes size, with black beside it.
                (self.obs.obs_sceneitem_set_bounds_type)(item, 2);
                (self.obs.obs_sceneitem_set_bounds)(item, &obs::Vec2 { x: self.size.0 as f32, y: self.size.1 as f32 });
            }
            (self.obs.obs_source_release)(source);
            item
        }
    }
}

/// Something in the scene, once in normal colours and, on a screen in HDR, once more with all
/// of its own turned into normal ones. The first is exact for a game that isn't HDR, and cuts
/// off all that is brighter than its white for one that is. Which it is only shows in its picture.
pub struct Faces {
    pub source: P,
    item: P,
    pub bright: Option<(P, P)>,
}

impl Faces {
    /// `make` makes one, with all of its brightness when asked to.
    pub fn new(scene: &Scene, twice: bool, make: impl Fn(bool) -> Option<P>) -> Option<Faces> {
        let first = make(false)?;
        let item = scene.add(first, true);
        let bright = twice.then(|| make(true)).flatten().map(|p| {
            let item = scene.add(p, true);
            unsafe { (scene.obs.obs_sceneitem_set_visible)(item, false) };
            (p, item)
        });
        Some(Faces { source: first, item, bright })
    }

    pub fn show(&self, obs: &Obs, on: bool, is_hdr: bool) {
        let bright = self.bright.filter(|_| is_hdr);
        unsafe {
            if let Some((_, item)) = self.bright {
                (obs.obs_sceneitem_set_visible)(item, on && bright.is_some());
            }
            (obs.obs_sceneitem_set_visible)(self.item, on && bright.is_none());
        }
    }
}

/// How bright a white OBS makes room for when it turns HDR into normal colours. Games draw paper
/// at about this. More comes out dark, as OBS leaves much of the rest for the sun.
pub fn for_games(obs: &Obs) {
    unsafe { (obs.obs_set_video_levels)(200.0, HDR_PEAK) };
}

/// A shared picture in the colours it has here. On a screen in HDR most of what is shown isn't,
/// and turning it into normal colours all the same would make its white grey. So that is only
/// done while there is something in it that needs it: a game in HDR, say.
struct Colours {
    obs: &'static Obs,
    size: (u32, u32),
    faces: Faces,
    white: f32,
    is_hdr: bool,
    /// The program that filled a shared screen when there last was any: a game.
    by: Option<u32>,
    looked: Instant,
    glance: Option<Pictures>,
    begun: Instant,
    /// When there was last any, or when it was last looked for.
    seen: Instant,
    /// Since when the normal one is being captured again, to be there when it is shown.
    ready: Option<Instant>,
}

/// What draws in HDR comes out far too bright in normal colours, also where it's dark. So a
/// game's darker moments don't end it, but another program in front of it on that screen does.
fn may_end(game: Option<u32>, front: Option<u32>, runs: impl Fn(u32) -> bool) -> bool {
    game.is_none_or(|game| !runs(game) || front.is_some_and(|pid| pid != game))
}

/// So long without any while it may end, and it's over.
const HDR_OVER: Duration = Duration::from_secs(20);

impl Colours {
    fn new(scene: &Scene, start: &Start) -> Option<Colours> {
        let obs = scene.obs;
        let on_hdr = sources::is_hdr(&start.source);
        let white = sources::white(&start.source).unwrap_or(HDR_WHITE);
        if on_hdr {
            for_games(obs);
        }
        let faces = Faces::new(scene, on_hdr, |bright| sources::picture(obs, start, !bright))?;
        let mut it = Colours { obs, size: scene.size, faces, white, is_hdr: false, by: None, looked: Instant::now(), glance: None, begun: Instant::now(), seen: Instant::now(), ready: None };
        it.glance = it.look_closer();
        Some(it)
    }

    fn look_closer(&self) -> Option<Pictures> {
        self.faces.bright.map(|(source, _)| Pictures::glance(self.obs, self.size, source))
    }

    fn look(&mut self, start: &Start) {
        if self.faces.bright.is_none() || self.looked.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.looked = Instant::now();
        let screen = matches!(start.source, Source::Screen { .. });
        let front = if screen { sources::front_on(&start.source) } else { None };
        // A film in a corner of a screen is no reason to make everything around it darker.
        let game = front.filter(|pid| sources::fills_screen(*pid));
        let least = if screen && game.is_none() { 0.02 } else { HDR_LEAST };
        let looked: Vec<bool> = self.glance.iter().flat_map(|g| g.taken.try_iter()).map(|p| p.beyond(self.white) > least).collect();
        if looked.contains(&true) {
            self.seen = Instant::now();
            self.by = game.or(self.by);
            self.unready();
            if !std::mem::replace(&mut self.is_hdr, true) {
                self.faces.show(self.obs, true, true);
            }
            // A window that has shown some draws in HDR, and stays that way.
            if !screen {
                self.glance = None;
            }
        } else if self.is_hdr {
            if !(screen && may_end(self.by, front, sources::runs)) {
                self.seen = Instant::now();
                self.unready();
            } else if self.seen.elapsed() >= HDR_OVER {
                let since = *self.ready.get_or_insert_with(|| {
                    unsafe { (self.obs.obs_source_inc_showing)(self.faces.source) };
                    Instant::now()
                });
                if since.elapsed() >= Duration::from_secs(1) {
                    self.is_hdr = false;
                    self.faces.show(self.obs, true, false);
                    self.unready();
                    self.seen = Instant::now();
                }
            }
        } else if self.glance.is_none() {
            // Being captured twice costs a game some speed, so it's only a moment now and then.
            if self.seen.elapsed() >= Duration::from_secs(5) {
                self.glance = self.look_closer();
            }
        } else if !looked.is_empty() && self.begun.elapsed() >= Duration::from_secs(20) {
            (self.glance, self.seen) = (None, Instant::now());
        }
    }

    fn unready(&mut self) {
        if self.ready.take().is_some() {
            unsafe { (self.obs.obs_source_dec_showing)(self.faces.source) };
        }
    }
}

/// The programs whose sound goes along, kept up to date as they come and go.
struct Sounds<'a> {
    scene: &'a Scene,
    start: &'a Start,
    items: HashMap<u32, P>,
    looked: Instant,
}

impl<'a> Sounds<'a> {
    fn new(scene: &'a Scene, start: &'a Start) -> Sounds<'a> {
        Sounds { scene, start, items: HashMap::new(), looked: Instant::now() }
    }

    fn look(&mut self) {
        self.looked = Instant::now();
        let wanted = sources::programs(self.start);
        self.items.retain(|pid, item| {
            let stay = wanted.contains(pid);
            if !stay {
                unsafe { (self.scene.obs.obs_sceneitem_remove)(*item) };
            }
            stay
        });
        for pid in wanted {
            if !self.items.contains_key(&pid) && let Some(source) = sources::sound(self.scene.obs, pid, self.start) {
                self.items.insert(pid, self.scene.add(source, false));
            }
        }
    }
}

struct Sending {
    obs: &'static Obs,
    id: String,
    fps: u32,
    video: P,
    audio: P,
    service: P,
    output: P,
    signals: Receiver<Signal>,
    // OBS calls into this from threads of its own, until the output is gone.
    _hold: Listener,
}

impl Sending {
    fn new(obs: &'static Obs, start: &Start, id: &str, kbps: u32, fps: u32) -> Result<Sending, Failure> {
        let (tx, signals) = channel();
        let hold = Box::new((tx, obs));
        unsafe {
            let settings = encoder_settings(obs, id, kbps, fps);
            let video = (obs.obs_video_encoder_create)(c(id).as_ptr(), c"video".as_ptr(), settings.ptr(), null_mut());
            let settings = Data::new(obs).int("bitrate", 128);
            let audio = (obs.obs_audio_encoder_create)(c"ffmpeg_opus".as_ptr(), c"sound".as_ptr(), settings.ptr(), 0, null_mut());
            let settings = Data::new(obs).str("server", &start.url).str("bearer_token", &start.token);
            let service = (obs.obs_service_create)(c"whip_custom".as_ptr(), c"room".as_ptr(), settings.ptr(), null_mut());
            let output = (obs.obs_output_create)(c"whip_output".as_ptr(), c"share".as_ptr(), null_mut(), null_mut());
            let sending = Sending { obs, id: id.into(), fps, video, audio, service, output, signals, _hold: hold };
            if [video, audio, service, output].iter().any(|p| p.is_null()) {
                return Err(failed("Part of OBS is missing."));
            }
            (obs.obs_encoder_set_video)(video, (obs.obs_get_video)());
            (obs.obs_encoder_set_audio)(audio, (obs.obs_get_audio)());
            (obs.obs_output_set_video_encoder)(output, video);
            (obs.obs_output_set_audio_encoder)(output, audio, 0);
            (obs.obs_output_set_service)(output, service);
            // The token lets one share start, soon: the app asks for another to try again.
            (obs.obs_output_set_reconnect_settings)(output, 0, 0);
            listen(obs, output, &sending._hold, false);
            Ok(sending)
        }
    }

    fn run(&self, start: &Start, commands: &Receiver<Command>, sounds: &mut Sounds, colours: &mut Colours, say: &impl Fn(&Event), live: Event) -> Result<Stopped, Failure> {
        let obs = self.obs;
        if !unsafe { (obs.obs_output_start)(self.output) } {
            let why = obs::text(unsafe { (obs.obs_output_get_last_error)(self.output) });
            return Err(failed(if why.is_empty() { "The encoder would not start.".into() } else { why }));
        }
        let begun = Instant::now();
        let mut is_live = false;
        let (mut counted, mut bytes) = (Instant::now(), 0);
        loop {
            // Checked often: a second after its window closes, OBS looks for another like it,
            // and what someone picked is never swapped for something they didn't.
            if !sources::still_there(&start.source) {
                self.stop();
                return Ok(Stopped::SourceClosed);
            }
            colours.look(start);
            match commands.recv_timeout(Duration::from_millis(50)) {
                Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    self.stop();
                    return Ok(Stopped::Asked);
                }
                Ok(Command::Bitrate(kbps)) => {
                    let settings = encoder_settings(obs, &self.id, kbps.clamp(300, 50_000), self.fps);
                    unsafe { (obs.obs_encoder_update)(self.video, settings.ptr()) };
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            }
            while let Ok(signal) = self.signals.try_recv() {
                match signal {
                    Signal::Saved => {}
                    Signal::Started => {
                        is_live = true;
                        (counted, bytes) = (Instant::now(), 0);
                        say(&live);
                    }
                    Signal::Stopped(code) => {
                        let why = obs::text(unsafe { (obs.obs_output_get_last_error)(self.output) });
                        return match (code, is_live) {
                            (0, _) => Ok(Stopped::Asked),
                            (-8, _) => Err(failed(if why.is_empty() { "The encoder stopped.".into() } else { why })),
                            (_, true) => Err(Failure(Stopped::Disconnected, why)),
                            (_, false) => Err(Failure(Stopped::CouldNotConnect, why)),
                        };
                    }
                }
            }
            if !is_live && begun.elapsed() > Duration::from_secs(20) {
                self.stop();
                return Err(Failure(Stopped::CouldNotConnect, "The server didn't answer in time.".into()));
            }
            sources::tick(obs, start);
            if sounds.looked.elapsed() >= Duration::from_secs(2) {
                sounds.look();
            }
            if is_live && counted.elapsed() >= Duration::from_secs(1) {
                let (total, frames, dropped) = unsafe {
                    ((obs.obs_output_get_total_bytes)(self.output), (obs.obs_output_get_total_frames)(self.output),
                     (obs.obs_output_get_frames_dropped)(self.output))
                };
                let kbps = (total.saturating_sub(bytes) as f64 * 8.0 / 1000.0 / counted.elapsed().as_secs_f64()) as u32;
                (counted, bytes) = (Instant::now(), total);
                say(&Event::Stats { kbps, frames: frames.max(0) as u32, dropped: dropped.max(0) as u32 });
            }
        }
    }

    /// Nothing is sent once this returns, whether or not the server was told.
    fn stop(&self) {
        unsafe {
            (self.obs.obs_set_output_source)(0, null_mut());
            (self.obs.obs_output_stop)(self.output);
            let until = Instant::now() + Duration::from_secs(2);
            while (self.obs.obs_output_active)(self.output) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            if (self.obs.obs_output_active)(self.output) {
                (self.obs.obs_output_force_stop)(self.output);
            }
        }
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        unsafe {
            (self.obs.obs_output_release)(self.output);
            (self.obs.obs_service_release)(self.service);
            (self.obs.obs_encoder_release)(self.video);
            (self.obs.obs_encoder_release)(self.audio);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_hdr_may_end() {
        let runs = |pid| pid != 9;
        // A game has a dark scene, also while someone types on another screen.
        assert!(!may_end(Some(5), Some(5), runs));
        assert!(!may_end(Some(5), None, runs));
        // Something else came in front of it, or it was closed.
        assert!(may_end(Some(5), Some(6), runs));
        assert!(may_end(Some(9), None, runs));
        // It was a film in a window.
        assert!(may_end(None, Some(5), runs));
    }
}
