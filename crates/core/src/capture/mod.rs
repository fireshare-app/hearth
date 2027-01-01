//! Game capture: recordings of games and of the full screen, on this PC. All of it runs here and
//! not in the interface, whose window is often closed while someone plays. Only this PC
//! starts a recording: nothing a server says can.
pub mod clips;
pub mod games;
pub mod kept;
pub mod library;
pub mod names;
pub mod queue;
pub mod settings;
pub mod space;
pub mod windows;

use crate::app::Emit;
use crate::share::{self, Places};
use crate::{Error, Result, disk, media};
use base64::Engine as _;
use fireshare_share::protocol::{Codec, Event, Record, Replay, Request, Source, Stopped};
use games::{Game, Known, Watch};
use library::{Item, Kind, Library};
use serde::Deserialize;
use serde_json::{Value, json};
use settings::{AddedGame, Begin, Settings};
use space::{Drive, GB, RealDrive, Rules};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{Notify, mpsc, watch};

/// How long a recording may take to finish its file.
const FINISH: Duration = Duration::from_secs(30);

pub struct Capture {
    file: PathBuf,
    pictures: PathBuf,
    places: Places,
    settings: Mutex<Settings>,
    /// Locked after `now` where both are.
    library: Mutex<Library>,
    now: Mutex<Now>,
    known: Mutex<Arc<Known>>,
    drive: Box<dyn Drive + Send + Sync>,
    /// There is a home server. Without one nothing is recorded.
    allowed: AtomicBool,
    /// Someone is choosing new keys: the ones there are do nothing.
    keys_off: AtomicBool,
    quitting: AtomicBool,
    count: AtomicU64,
    /// The home server, where things go that nobody said otherwise of.
    home: Mutex<Option<String>>,
    queue: queue::Queue,
    /// The preview's newest picture and its number, and the number of the last one that was shown.
    preview: watch::Sender<(u64, Vec<u8>)>,
    shown: AtomicU64,
    fetching: tokio::sync::Mutex<()>,
    emit: Emit,
}

#[derive(Default)]
struct Now {
    live: Option<Live>,
    watch: Watch,
    /// The game that runs, whether or not it's recorded.
    game: Option<Game>,
    /// What there is to say about room on the drive.
    space: Option<Value>,
    looked_at: bool,
    /// What this PC can make, once it was asked.
    formats: Option<Value>,
}

/// One run of the helper, from start to stop.
struct Live {
    number: u64,
    screen: bool,
    game: String,
    pid: Option<u32>,
    /// It began with the game, not by hand.
    auto: bool,
    /// The game's rule is to keep only the last moments, so ending the file isn't the end.
    replays_only: bool,
    replay: bool,
    file: Option<u64>,
    /// The file has begun: its sound was heard.
    started: bool,
    /// Dropping it closes the helper's input, which ends it too.
    send: Option<mpsc::UnboundedSender<Request>>,
    stopping: bool,
    kill: Arc<Notify>,
    /// Why this app ended it, when that wasn't by hand.
    full: bool,
    failed: Option<String>,
    muted: bool,
    seconds: f64,
    missed: u32,
    frames: u32,
    black: bool,
    about: Value,
}

impl Live {
    fn say(&self, request: Request) {
        if let Some(send) = &self.send {
            let _ = send.send(request);
        }
    }

    fn state(&self) -> Value {
        json!({"screen": self.screen, "game": self.game, "auto": self.auto, "file": self.file.is_some(), "started": self.started, "replay": self.replay, "stopping": self.stopping,
               "muted": self.muted, "seconds": self.seconds, "missed": self.missed, "frames": self.frames, "black": self.black, "about": self.about})
    }
}

/// What is to be told once nothing is locked: who hears it may well ask something back.
type News = Vec<(&'static str, Value)>;

fn drive_name(folder: &Path) -> String {
    let text = folder.to_string_lossy();
    let mut c = text.chars();
    match (c.next(), c.next()) {
        (Some(letter), Some(':')) => format!("Drive {}", letter.to_ascii_uppercase()),
        _ => "The drive".into(),
    }
}

fn failure(text: &str) -> Value {
    json!({"what": "failed", "text": text})
}

#[derive(Deserialize)]
struct One { id: u64 }

fn args<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| Error::new("args", format!("The app asked itself for something odd: {e}")))
}

impl Capture {
    /// `data` is where this account's settings are, which `places.data` isn't.
    pub fn new(data: &Path, places: Places, emit: Emit) -> Arc<Capture> {
        Capture::with(data, places, emit, Box::new(RealDrive))
    }

    fn with(data: &Path, places: Places, emit: Emit, drive: Box<dyn Drive + Send + Sync>) -> Arc<Capture> {
        let file = data.join("capture.json");
        let read: Value = disk::read(&file).unwrap_or(Value::Null);
        let settings = Settings::read(&read);
        let library = Library::open(&data.join("library.json"), &root_of(&settings));
        Arc::new(Capture {
            file, pictures: places.data.join("captures"), places, settings: Mutex::new(settings), library: Mutex::new(library), now: Default::default(), known: Default::default(),
            drive, allowed: false.into(), keys_off: false.into(), quitting: false.into(), count: AtomicU64::new(1), home: Default::default(), queue: Default::default(), preview: Default::default(), shown: 0.into(), fetching: Default::default(), emit,
        })
    }

    pub fn go_home(&self, server: Option<String>) {
        self.allowed.store(server.is_some(), Ordering::Relaxed);
        *self.home.lock().unwrap() = server;
    }

    /// Someone signed out of a server: nothing goes there any more, or waits to.
    pub fn leave(&self, server: &str) {
        let mut next = self.settings();
        let gone = |to: &Option<String>| to.as_deref() == Some(server);
        if gone(&next.upload_to) || next.folders.values().any(|f| gone(&f.to)) {
            next.upload_to.take_if(|to| to == server);
            next.folders.values_mut().for_each(|f| { f.to.take_if(|to| to == server); });
            let _ = self.replace(next);
        }
        let mut library = self.library.lock().unwrap();
        let waiting: Vec<u64> = library.items().iter().filter(|i| i.send.as_ref().is_some_and(|s| s.server == server)).map(|i| i.id).collect();
        for id in &waiting {
            let _ = library.change(*id, |i| i.send = None);
        }
        drop(library);
        waiting.iter().for_each(|id| self.stop_sending(*id));
        if !waiting.is_empty() {
            self.tell(vec![("library", Value::Null)]);
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn tell(&self, news: News) {
        for (is, what) in news {
            (self.emit)("capture", json!({"is": is, "about": what}));
        }
    }

    fn state_of(&self, now: &Now) -> Value {
        json!({"allowed": self.allowed.load(Ordering::Relaxed), "game": now.game.as_ref().map(|g| &g.name), "live": now.live.as_ref().map(Live::state), "space": now.space,
               "ready": self.places.complete(), "cutter": crate::runtime::ffmpeg(&self.places.data).is_file(), "keys": self.settings().keys})
    }

    pub fn state(&self) -> Value {
        self.state_of(&self.now.lock().unwrap())
    }

    /// Looks for games every two seconds, and after a recording's room. Until the app ends.
    pub async fn run(self: Arc<Self>) {
        let mut round = 0u64;
        while !self.quitting.load(Ordering::Relaxed) {
            let me = self.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if round == 0 {
                    me.begin();
                }
                // Games are installed now and then.
                if round.is_multiple_of(300) {
                    let known = Arc::new(windows::known());
                    *me.known.lock().unwrap() = known;
                }
                me.look();
            }).await;
            round += 1;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// What the last time left: files that were never finished, and pictures of ones that are gone.
    fn begin(&self) {
        let mut library = self.library.lock().unwrap();
        library.recover();
        let known: Vec<String> = library.items().iter().flat_map(|i| [format!("{}.jpg", i.id), format!("{}.png", i.id)]).collect();
        for f in std::fs::read_dir(&self.pictures).into_iter().flatten().flatten() {
            if !known.contains(&f.file_name().to_string_lossy().into_owned()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    fn name_of(&self, path: &str) -> Option<String> {
        let added = self.settings.lock().unwrap().added.clone();
        self.known.lock().unwrap().clone().name(path, &added)
    }

    /// One look at what runs.
    fn look(self: &Arc<Self>) {
        let running = windows::programs();
        self.seen(Instant::now(), &running, windows::in_front());
        self.room();
    }

    fn seen(self: &Arc<Self>, at: Instant, running: &[games::Program], front: Option<u32>) {
        let settings = self.settings();
        let mut news = News::new();
        {
            let mut now = self.now.lock().unwrap();
            let found = now.watch.look(at, running, front, |path| self.name_of(path));
            let game = found.as_ref().map(|(g, _)| g.clone());
            if now.game != game {
                if let Some(g) = &game && now.game.as_ref().is_none_or(|old| old.name != g.name) {
                    self.library.lock().unwrap().play(&g.name);
                }
                now.game = game;
                news.push(("state", self.state_of(&now)));
            }
            if let Some((game, true)) = found
                && now.live.is_none() && !now.watch.is_left(game.pid) && self.allowed.load(Ordering::Relaxed) && self.places.complete()
            {
                let rule = settings.rule(&game.name);
                if rule != Begin::None {
                    let pid = game.pid;
                    if let Err(e) = self.start(&mut now, Some(game), rule == Begin::All, true, &mut news) {
                        // Not again every two seconds.
                        now.watch.leave(pid);
                        news.push(("note", failure(&e.text)));
                    }
                    news.push(("state", self.state_of(&now)));
                }
            }
        }
        self.tell(news);
    }

    fn rules(&self) -> Rules {
        let s = self.settings.lock().unwrap();
        Rules { make_room: s.make_room, reserve: s.reserve as u64 * GB, limit: (s.limit > 0).then_some(s.limit as u64 * GB) }
    }

    /// Makes room if it's needed. False when the drive is too full to record on.
    fn has_room(&self, now: &mut Now, news: &mut News) -> bool {
        let mut library = self.library.lock().unwrap();
        let out = space::make_room(&mut library, self.drive.as_ref(), &self.rules(), &self.queue.in_use());
        for item in &out.deleted {
            let _ = std::fs::remove_file(self.pictures.join(format!("{}.jpg", item.id)));
        }
        if !out.deleted.is_empty() {
            let list: Vec<Value> = out.deleted.iter().map(|i| json!({"game": i.game, "when": i.when, "size": i.size})).collect();
            now.space = Some(json!({"is": "made", "drive": drive_name(library.root()), "deleted": list}));
            news.push(("library", Value::Null));
            news.push(("state", self.state_of(now)));
        }
        !out.full
    }

    /// While something is written: room for it, or an end to it before there is none.
    fn room(self: &Arc<Self>) {
        let mut news = News::new();
        {
            let mut now = self.now.lock().unwrap();
            if now.live.as_ref().is_some_and(|l| l.file.is_some() && !l.stopping) && !self.has_room(&mut now, &mut news) {
                if let Some(live) = &mut now.live {
                    live.full = true;
                }
                self.stop(&mut now);
                news.push(("state", self.state_of(&now)));
            }
        }
        self.tell(news);
    }

    /// `game` is None for the full screen.
    fn start(self: &Arc<Self>, now: &mut Now, game: Option<Game>, file: bool, auto: bool, news: &mut News) -> Result<()> {
        if !self.allowed.load(Ordering::Relaxed) {
            return Err(Error::new("home", "Choose your home server first."));
        }
        if self.quitting.load(Ordering::Relaxed) || now.live.is_some() {
            return Err(Error::new("busy", "The recording before this one is still being saved. Try again in a moment."));
        }
        if !self.places.complete() {
            return Err(Error::new("obs", "Recording isn't set up yet. Open Game capture to do that."));
        }
        let settings = self.settings();
        let root = self.library.lock().unwrap().root().to_path_buf();
        if file && !self.has_room(now, news) {
            now.space = Some(json!({"is": "none", "drive": drive_name(&root)}));
            return Err(Error::new("full", format!("{} is almost full, so nothing can be recorded. Free up some space, or change what is kept under Storage.", drive_name(&root))));
        }
        let name = game.as_ref().map_or(names::DESKTOP, |g| &g.name).to_string();
        let replays_only = game.is_some() && auto && !file;
        // Someone who starts by hand what only keeps the last moments gets those as well.
        let replay = settings.replay_on || replays_only;
        let clips = if replay { Some(self.clips_folder(&root, &name)?) } else { None };
        let when = library::now();
        let path = if file { Some(library::place(&root, Kind::Session, &name, &windows::time())?) } else { None };
        let source = match &game {
            Some(g) => Source::Window { handle: g.handle },
            None => Source::Screen { id: settings.screen.clone().unwrap_or_default() },
        };
        let record = Record {
            source, pid: game.as_ref().map(|g| g.pid), screen_too: settings.exclusive, exclusive: settings.exclusive && self.library.lock().unwrap().is_by_screen(&name),
            file: path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            replay: clips.map(|folder| Replay { seconds: settings.replay, folder: folder.to_string_lossy().into_owned() }),
            codec: settings.codec, processor: settings.processor, height: settings.height, fps: settings.fps, cursor: game.is_none(),
            rate: settings.rate, kbps: settings.mbps * 1000, most: settings.most * 1000, level: settings.level, hdr: settings.hdr,
            was_hdr: self.library.lock().unwrap().is_in_hdr(&name),
            streams: settings.streams(), app_pid: std::process::id(),
        };
        let (program, folder) = self.places.program()?;
        let number = self.count.fetch_add(1, Ordering::Relaxed);
        let mut child = share::spawn(&program, &folder, true)?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err(Error::new("share", "The part of the app that records would not start.")) };
        let id = path.map(|p| self.library.lock().unwrap().begin(Kind::Session, &name, &p, when));
        let (send, mut asked) = mpsc::unbounded_channel::<Request>();
        let _ = send.send(Request::Record(Box::new(record)));
        if now.looked_at {
            let _ = send.send(Request::Watch { on: true });
        }
        tokio::spawn(async move {
            while let Some(request) = asked.recv().await {
                if !share::write(&mut input, &request).await {
                    break;
                }
            }
        });
        let kill = Arc::new(Notify::new());
        now.live = Some(Live {
            number, screen: game.is_none(), game: name, pid: game.map(|g| g.pid), auto, replays_only, replay, file: id, started: false, send: Some(send), stopping: false, kill: kill.clone(),
            full: false, failed: None, muted: false, seconds: 0.0, missed: 0, frames: 0, black: false, about: Value::Null,
        });
        if file {
            now.space = now.space.take().filter(|s| s["is"] == "made");
        }
        let me = self.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(output).lines();
            loop {
                tokio::select! {
                    line = lines.next_line() => match line {
                        Ok(Some(line)) => if let Ok(event) = serde_json::from_str(&line) {
                            me.heard(number, event);
                        },
                        _ => break,
                    },
                    () = kill.notified() => break,
                }
            }
            if tokio::time::timeout(Duration::from_secs(5), child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
            me.over(number);
        });
        Ok(())
    }

    fn clips_folder(&self, root: &Path, game: &str) -> Result<PathBuf> {
        let folder = root.join(Kind::Clip.folder()).join(names::safe(game));
        std::fs::create_dir_all(&folder).map_err(|_| Error::new("folder", "The recordings folder can't be used. Choose another under Storage."))?;
        Ok(folder)
    }

    /// Ends all of it. The file is finished in the helper's own time, up to a point.
    fn stop(self: &Arc<Self>, now: &mut Now) {
        let Some(live) = now.live.as_mut().filter(|l| !l.stopping) else { return };
        live.stopping = true;
        live.say(Request::Stop);
        live.send = None;
        let (kill, pid, full) = (live.kill.clone(), live.pid, live.full);
        match pid {
            // There would be no room the next time either.
            Some(pid) if full => now.watch.leave(pid),
            Some(pid) => now.watch.end(pid, windows::in_front()),
            None => {}
        }
        tokio::spawn(async move {
            tokio::time::sleep(FINISH).await;
            kill.notify_one();
        });
    }

    /// What the helper says.
    fn heard(self: &Arc<Self>, number: u64, event: Event) {
        let mut news = News::new();
        {
            let mut now = self.now.lock().unwrap();
            let settings = self.settings();
            let Some(live) = now.live.as_mut().filter(|l| l.number == number) else { return };
            match event {
                Event::Recording { width, height, fps, encoder, codec, hdr, file } => {
                    live.about = json!({"width": width, "height": height, "fps": fps, "encoder": encoder, "codec": codec, "hdr": hdr});
                    if file && !live.started {
                        live.started = true;
                        news.push(("library", Value::Null));
                        news.push(("note", json!({"what": "started", "game": live.game, "screen": live.screen, "other_format": codec != settings.codec})));
                    }
                    news.push(("state", self.state_of(&now)));
                }
                Event::Going { seconds, frames, missed } => {
                    (live.seconds, live.frames, live.missed) = (seconds, frames, missed);
                    news.push(("going", json!({"seconds": seconds, "frames": frames, "missed": missed})));
                }
                Event::Marked { seconds } => {
                    if let Some(id) = live.file {
                        let _ = self.library.lock().unwrap().change(id, |i| i.marks.push(seconds));
                        news.push(("note", json!({"what": "marked", "seconds": seconds})));
                    }
                }
                Event::Picture { image } => if now.looked_at && let Some(bytes) = bytes_of(&image) {
                    self.preview.send_modify(|p| *p = (p.0 + 1, bytes));
                },
                Event::Black { on } => {
                    live.black = on;
                    news.push(("state", self.state_of(&now)));
                }
                Event::Shown { screen } => {
                    if live.pid.is_some() && screen {
                        self.library.lock().unwrap().by_screen(&live.game, true);
                    }
                }
                Event::Hdr { on } => {
                    if live.pid.is_some() {
                        self.library.lock().unwrap().in_hdr(&live.game, on);
                    }
                }
                Event::Saved { file: _, replay: false, seconds, image } => {
                    if let Some(id) = live.file.take() {
                        live.started = false;
                        live.seconds = 0.0;
                        let full = live.full;
                        let saved = self.library.lock().unwrap().end(id, seconds);
                        self.keep_picture(id, image);
                        self.send_by_itself(id);
                        if let (Some(item), false) = (saved, full) {
                            news.push(("note", json!({"what": "stopped", "id": id, "game": item.game, "seconds": seconds})));
                        }
                        news.push(("library", Value::Null));
                        news.push(("state", self.state_of(&now)));
                    }
                }
                Event::Saved { file, replay: true, seconds, image } => {
                    let game = live.game.clone();
                    let id = {
                        let mut library = self.library.lock().unwrap();
                        let id = library.begin(Kind::Clip, &game, Path::new(&file), library::now());
                        library.end(id, seconds).map(|_| id)
                    };
                    if let Some(id) = id {
                        self.keep_picture(id, image);
                        let _ = self.library.lock().unwrap().change(id, |i| i.todo = true);
                        self.send_by_itself(id);
                        news.push(("note", json!({"what": "clipped", "id": id, "game": game, "seconds": seconds.round()})));
                        news.push(("library", Value::Null));
                    }
                }
                Event::ReplayFailed => news.push(("note", failure("The clip couldn't be saved. Check that the recordings folder can be written to."))),
                Event::Stopped { reason, text } => {
                    // A game that closed has ended as it should. A screen doesn't close.
                    if !(reason == Stopped::Asked || reason == Stopped::SourceClosed && !live.screen) {
                        live.failed = Some(if text.is_empty() { "The recording stopped.".into() } else { text });
                    }
                    live.stopping = true;
                }
                _ => {}
            }
        }
        self.tell(news);
    }

    /// The helper has ended, whatever it said before.
    fn over(self: &Arc<Self>, number: u64) {
        let mut news = News::new();
        {
            let mut now = self.now.lock().unwrap();
            let Some(live) = now.live.take_if(|l| l.number == number) else { return };
            let mut library = self.library.lock().unwrap();
            // A file it never said was finished may still be good up to where it got.
            let left = live.file.and_then(|id| {
                let seconds = library::length(&library.get(id).map(|i| library.path(i)).unwrap_or_default()).unwrap_or(live.seconds);
                library.end(id, seconds)
            });
            let drive = drive_name(library.root());
            drop(library);
            if let Some(item) = &left {
                self.send_by_itself(item.id);
            }
            let asked = live.stopping && live.failed.is_none();
            let text = live.failed.clone().or_else(|| (!asked).then(|| "The recording stopped unexpectedly.".to_string()));
            if live.full {
                let newest = self.library.lock().unwrap().items().iter().find(|i| i.kind == Kind::Session).map(|i| i.id);
                now.space = Some(json!({"is": "full", "drive": drive, "id": newest}));
                news.push(("note", json!({"what": "failed", "full": true, "drive": drive, "text": "Recording stopped and saved"})));
            } else if let Some(text) = text {
                if let Some(pid) = live.pid {
                    now.watch.leave(pid);
                }
                let text = if left.is_some() { format!("{text} What was recorded until then is saved.") } else { text };
                news.push(("note", failure(&text)));
            } else if let Some(item) = left {
                news.push(("note", json!({"what": "stopped", "id": item.id, "game": item.game, "seconds": item.seconds})));
            }
            news.push(("library", Value::Null));
            news.push(("state", self.state_of(&now)));
        }
        self.tell(news);
    }

    fn keep_picture(&self, id: u64, image: Option<String>) {
        if let Some(bytes) = image.and_then(|i| bytes_of(&i)) {
            self.keep_bytes(id, &bytes);
        }
    }

    fn keep_bytes(&self, id: u64, bytes: &[u8]) {
        if std::fs::create_dir_all(&self.pictures).is_ok() {
            let _ = std::fs::write(self.pictures.join(format!("{id}.jpg")), bytes);
        }
    }

    /// Does what one of the keys, or its button, does.
    pub fn press(self: &Arc<Self>, what: &str) -> Result<()> {
        let mut news = News::new();
        let result = {
            let mut now = self.now.lock().unwrap();
            let result = self.pressed(&mut now, what, &mut news);
            news.push(("state", self.state_of(&now)));
            result
        };
        self.tell(news);
        result
    }

    fn pressed(self: &Arc<Self>, now: &mut Now, what: &str, news: &mut News) -> Result<()> {
        let nothing = |text: &str| Error::new("nothing", text);
        match what {
            "rec" | "screen" => {
                let screen = what == "screen";
                if let Some(live) = &now.live {
                    // The other one's key does nothing, rather than ending what isn't its own.
                    if live.screen != screen {
                        return Err(Error::new("busy", if screen { "A game is being recorded. Stop that first." } else { "The full screen is being recorded. Stop that first." }));
                    }
                    if live.stopping {
                        return Ok(());
                    }
                    return if live.file.is_none() {
                        self.add_file(now, news)
                    } else if live.replays_only {
                        live.say(Request::Keep { file: None });
                        Ok(())
                    } else {
                        self.stop(now);
                        Ok(())
                    };
                }
                let game = if screen { None } else { Some(now.game.clone().ok_or_else(|| nothing("No game is running."))?) };
                self.start(now, game, true, false, news)
            }
            "clip" => {
                let live = now.live.as_ref().filter(|l| l.replay && !l.stopping).ok_or_else(|| nothing("There is nothing to clip. Instant replay runs while something is recorded."))?;
                live.say(Request::SaveReplay);
                Ok(())
            }
            "mark" => {
                let live = now.live.as_ref().filter(|l| l.started && !l.stopping).ok_or_else(|| nothing("Nothing is being recorded."))?;
                live.say(Request::Mark);
                Ok(())
            }
            "mic" => {
                let live = now.live.as_mut().ok_or_else(|| nothing("Nothing is being recorded."))?;
                live.muted = !live.muted;
                let muted = live.muted;
                self.hear(now);
                news.push(("note", json!({"what": if muted { "muted" } else { "unmuted" }})));
                Ok(())
            }
            _ => Err(Error::new("args", "The app can't do that.")),
        }
    }

    /// The whole session as well, for what only kept the last moments until now.
    fn add_file(self: &Arc<Self>, now: &mut Now, news: &mut News) -> Result<()> {
        if !self.has_room(now, news) {
            let drive = drive_name(self.library.lock().unwrap().root());
            return Err(Error::new("full", format!("{drive} is almost full, so nothing can be recorded.")));
        }
        let Some(live) = now.live.as_mut() else { return Ok(()) };
        let mut library = self.library.lock().unwrap();
        let path = library::place(library.root(), Kind::Session, &live.game, &windows::time())?;
        live.file = Some(library.begin(Kind::Session, &live.game, &path, library::now()));
        live.say(Request::Keep { file: Some(path.to_string_lossy().into_owned()) });
        Ok(())
    }

    fn hear(&self, now: &Now) {
        if let Some(live) = &now.live {
            let mut streams = self.settings().streams();
            if live.muted {
                streams.retain(|s| !matches!(s.heard, fireshare_share::protocol::Heard::Microphone { .. }));
            }
            live.say(Request::Hear { streams });
        }
    }

    /// The keys that would do something now, by what they do.
    pub fn keys(&self) -> Vec<(&'static str, settings::Keyed)> {
        let now = self.now.lock().unwrap();
        if !self.allowed.load(Ordering::Relaxed) || self.keys_off.load(Ordering::Relaxed) || !self.places.complete() {
            return vec![];
        }
        let live = now.live.as_ref();
        self.settings().keys.list().into_iter().filter(|(what, _)| match *what {
            "rec" => now.game.is_some() || live.is_some(),
            "screen" => true,
            "clip" => live.is_some_and(|l| l.replay),
            "mark" => live.is_some_and(|l| l.file.is_some()),
            _ => live.is_some(),
        }).filter_map(|(what, keys)| Some((what, settings::combination(keys)?))).collect()
    }

    /// Before the app ends: what is being recorded is saved first.
    pub async fn finish(self: &Arc<Self>) {
        self.quitting.store(true, Ordering::Relaxed);
        self.stop(&mut self.now.lock().unwrap());
        let until = Instant::now() + FINISH + Duration::from_secs(6);
        while self.is_live() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub fn is_live(&self) -> bool {
        self.now.lock().unwrap().live.is_some()
    }

    fn save(&self, next: Settings) -> Result<()> {
        disk::write(&self.file, &serde_json::to_vec_pretty(&next).unwrap_or_default()).map_err(|_| Error::new("store", "The settings could not be saved."))?;
        *self.settings.lock().unwrap() = next;
        Ok(())
    }

    /// A file of ours beside the settings.
    fn beside(&self, name: &str) -> PathBuf {
        self.file.with_file_name(name)
    }

    fn replace(&self, next: Settings) -> Result<()> {
        self.save(next)?;
        self.no_waiting();
        // The sound follows at once. The rest is for the next recording.
        let now = self.now.lock().unwrap();
        self.hear(&now);
        let state = self.state_of(&now);
        drop(now);
        self.tell(vec![("state", state), ("settings", json!(self.settings()))]);
        Ok(())
    }

    /// Where recordings go from now on, as Windows' own dialog gave it.
    pub fn folder(&self, folder: &Path) -> Result<()> {
        if self.is_live() {
            return Err(Error::new("busy", "Something is being recorded. Stop that first."));
        }
        let failed = |_| Error::new("folder", "Nothing can be saved in that folder. Choose another.");
        let test = folder.join(format!(".fireshare-{:x}", rand::random::<u32>()));
        std::fs::write(&test, b"x").map_err(failed)?;
        let _ = std::fs::remove_file(test);
        self.save(self.settings().with_folder(folder))?;
        self.library.lock().unwrap().move_to(folder);
        self.tell(vec![("library", Value::Null)]);
        Ok(())
    }

    /// A program someone says is a game.
    pub fn add_game(&self, program: &Path) -> Result<()> {
        let path = program.to_string_lossy().into_owned();
        if !path.to_lowercase().ends_with(".exe") {
            return Err(Error::new("file", "Choose the program that starts the game. Its name ends in .exe."));
        }
        let mut s = self.settings();
        s.added.retain(|g| !g.program.eq_ignore_ascii_case(&path));
        s.added.push(AddedGame { name: windows::product(&path).unwrap_or_else(|| games::from_file(&path)), program: path });
        self.save(s)
    }

    /// The file behind a number, for what opens it: a player, the upload.
    pub fn path(&self, id: u64) -> Result<PathBuf> {
        let library = self.library.lock().unwrap();
        Ok(library.path(library.get(id)?))
    }

    pub fn root(&self) -> PathBuf {
        self.library.lock().unwrap().root().to_path_buf()
    }

    fn storage(&self) -> Value {
        let library = self.library.lock().unwrap();
        let of = |kind| library.items().iter().filter(|i| i.kind == kind).map(|i| if i.open { std::fs::metadata(library.path(i)).map_or(0, |m| m.len()) } else { i.size }).sum::<u64>();
        let drive = windows::drive(library.root());
        json!({"folder": library.root(), "drive": drive_name(library.root()), "free": drive.map(|d| d.0), "total": drive.map(|d| d.1), "sessions": of(Kind::Session), "clips": of(Kind::Clip)})
    }

    /// Found on this PC, played, or added by hand: the last played first.
    fn games(&self) -> Value {
        let settings = self.settings();
        let played = self.library.lock().unwrap().played().clone();
        let mut names: Vec<String> = settings.added.iter().map(|g| g.name.clone()).chain(played.keys().cloned()).chain(self.known.lock().unwrap().names()).chain(settings.rules.keys().cloned()).collect();
        names.sort_by_key(|n| (std::cmp::Reverse(played.get(n).copied().unwrap_or(0)), n.to_lowercase()));
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.clone()));
        names.into_iter().map(|n| json!({"played": played.get(&n), "rule": settings.rules.get(&n), "added": settings.added.iter().any(|g| g.name == n), "name": n})).collect()
    }

    /// A question to a helper that is started for it alone.
    async fn ask(&self, request: Request, wait: u64) -> Result<Event> {
        let sorry = || Error::new("share", "The part of the app that records didn't answer. Try again.");
        if !self.places.complete() {
            return Err(Error::new("obs", "Recording isn't set up yet."));
        }
        let (program, folder) = self.places.program()?;
        let mut child = share::spawn(&program, &folder, false)?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err(sorry()) };
        if !share::write(&mut input, &request).await {
            return Err(sorry());
        }
        let mut lines = BufReader::new(output).lines();
        tokio::time::timeout(Duration::from_secs(wait), async {
            while let Ok(Some(line)) = lines.next_line().await {
                match serde_json::from_str(&line) {
                    Ok(e @ (Event::Formats { .. } | Event::Devices { .. })) => return Ok(e),
                    Ok(Event::Stopped { text, .. }) => return Err(Error::new("share", text)),
                    _ => {}
                }
            }
            Err(sorry())
        }).await.map_err(|_| sorry())?
    }

    pub async fn call(self: &Arc<Self>, what: &str, a: Value) -> Result<Value> {
        match what {
            "state" => Ok(self.state()),
            "settings" => Ok(json!(self.settings())),
            "save" => {
                self.replace(self.settings().with(&a))?;
                Ok(json!(self.settings()))
            }
            "keys_off" => {
                self.keys_off.store(a["on"] == true, Ordering::Relaxed);
                Ok(Value::Null)
            }
            "press" => self.press(a["what"].as_str().unwrap_or_default()).map(|()| Value::Null),
            // Someone sees the preview on the Capture page.
            "watch" => {
                let mut now = self.now.lock().unwrap();
                if now.looked_at == (a["on"] == true) {
                    return Ok(Value::Null);
                }
                now.looked_at = !now.looked_at;
                // One from before isn't shown as if it were from now.
                self.preview.send_modify(|p| p.1.clear());
                self.shown.store(self.preview.borrow().0, Ordering::Relaxed);
                if let Some(live) = &now.live {
                    live.say(Request::Watch { on: now.looked_at });
                }
                Ok(Value::Null)
            }
            "window" => Ok(json!(self.now.lock().unwrap().game.as_ref().map(|g| Source::Window { handle: g.handle }))),
            "space_seen" => {
                self.now.lock().unwrap().space = None;
                self.tell(vec![("state", self.state())]);
                Ok(Value::Null)
            }
            "library" => {
                let me = self.clone();
                tokio::task::spawn_blocking(move || {
                    let mut library = me.library.lock().unwrap();
                    library.look();
                    json!({"folder": library.root(), "items": library.items().iter().map(|i| me.about(i)).collect::<Vec<_>>()})
                }).await.map_err(|_| Error::new("app", "The recordings couldn't be read."))
            }
            "keep" => {
                let one: One = args(a.clone())?;
                let item = self.library.lock().unwrap().change(one.id, |i| i.kept = a["on"] == true)?;
                self.tell(vec![("library", Value::Null)]);
                Ok(self.about(&item))
            }
            "storage" => Ok(self.storage()),
            "games" => Ok(self.games()),
            "devices" => Ok(json!(self.ask(Request::Devices, 10).await?)),
            "formats" => {
                let known = self.now.lock().unwrap().formats.clone();
                if let Some(known) = known {
                    return Ok(known);
                }
                let found = json!(self.ask(Request::Formats, 40).await?);
                self.now.lock().unwrap().formats = Some(found.clone());
                Ok(found)
            }
            _ => self.after(what, a).await,
        }
    }

    fn about(&self, i: &Item) -> Value {
        json!({"id": i.id, "kind": i.kind, "title": i.title(), "game": i.game, "folder": i.folder, "file": i.file, "when": i.when, "seconds": i.seconds, "size": i.size, "marks": i.marks,
               "kept": i.kept, "made": i.made, "open": i.open, "on": i.on, "send": i.send, "making": i.edit.is_some(),
               "picture": self.pictures.join(format!("{}.jpg", i.id)).is_file()})
    }

    /// The preview's next picture, as soon as there is one that wasn't shown yet.
    async fn live(&self) -> Result<media::Media> {
        let mut news = self.preview.subscribe();
        let next = tokio::time::timeout(Duration::from_secs(2), news.wait_for(|p| p.0 > self.shown.load(Ordering::Relaxed))).await;
        let Ok(Ok(next)) = next else { return Err(Error::new("gone", "Nothing is recorded now.")) };
        self.shown.store(next.0, Ordering::Relaxed);
        Ok(media::Media::passing(next.1.clone()))
    }

    /// `where_` is "<number>" for the file, "<number>/picture" for its picture and "live" for the preview.
    pub async fn media(&self, where_: &str, range: Option<&str>) -> Result<media::Media> {
        let (id, rest) = where_.split_once('/').unwrap_or((where_, ""));
        if id == "live" {
            return self.live().await;
        }
        let id: u64 = id.parse().map_err(|_| Error::new("path", "Which recording?"))?;
        match rest {
            "" => media::local(&self.path(id)?, range).await,
            "picture" => {
                let bytes = match tokio::fs::read(self.pictures.join(format!("{id}.jpg"))).await {
                    Ok(bytes) => bytes,
                    // A file that was put here by hand.
                    Err(_) => {
                        let long = self.library.lock().unwrap().get(id)?.seconds;
                        let bytes = self.frame(id, long / 3.0, 360).await?;
                        self.keep_bytes(id, &bytes);
                        bytes
                    }
                };
                Ok(media::Media::picture("image/jpeg", bytes))
            }
            _ if rest.starts_with("at/") => {
                let at: f64 = rest[3..].parse::<u32>().map_err(|_| Error::new("path", "Which moment?"))?.into();
                Ok(media::Media::picture("image/jpeg", self.frame(id, at, 132).await?))
            }
            _ => Err(Error::new("path", "Which part of it?")),
        }
    }
}

/// Of a JPEG that came as an address an <img> takes.
fn bytes_of(image: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(image.strip_prefix("data:image/jpeg;base64,")?).ok()
}

fn root_of(settings: &Settings) -> PathBuf {
    settings.folder.as_ref().map_or_else(|| windows::videos().join("Hearth"), PathBuf::from)
}

/// What the interface calls each kind of video.
pub fn codec_name(codec: Codec) -> &'static str {
    match codec { Codec::H264 => "H.264", Codec::Hevc => "HEVC", Codec::Av1 => "AV1" }
}

#[cfg(test)]
mod tests {
    use super::library::testing::folder;
    use super::*;
    use games::Program;

    #[tokio::test]
    async fn preview() {
        let data = folder("preview");
        let (c, _) = capture(&data, 100 * GB);
        let (_, mut asked) = live(&c, true, false);
        let picture = |c: &Arc<Capture>, what: &str| c.heard(7, Event::Picture { image: format!("data:image/jpeg;base64,{what}") });
        // Nobody looks, so nothing is kept.
        picture(&c, "YWJj");
        assert_eq!(c.preview.borrow().0, 0);
        for on in [true, true] {
            c.call("watch", json!({"on": on})).await.unwrap();
        }
        assert!(asked.try_recv().unwrap() == Request::Watch { on: true } && asked.try_recv().is_err());
        picture(&c, "YWJj");
        picture(&c, "ZGVm");
        assert_eq!(c.media("live/1", None).await.unwrap().body, b"def");
        // The same one isn't shown twice: it waits for the next.
        let (next, ()) = tokio::join!(c.media("live/2", None), async {
            tokio::task::yield_now().await;
            picture(&c, "Z2hp");
        });
        assert_eq!(next.unwrap().body, b"ghi");
        // One that was made before it was hidden isn't there when it's shown again.
        picture(&c, "YWJj");
        for on in [false, true] {
            c.call("watch", json!({"on": on})).await.unwrap();
        }
        assert_eq!(c.media("live/3", None).await.err().unwrap().code, "gone");
    }

    struct Roomy(Arc<AtomicU64>);
    impl Drive for Roomy {
        fn free(&self, _: &Path) -> Option<u64> {
            Some(self.0.load(Ordering::Relaxed))
        }
        fn delete(&self, file: &Path) -> std::io::Result<()> {
            std::fs::remove_file(file)
        }
    }

    type Told = Arc<Mutex<Vec<Value>>>;

    /// With a recording that is said to be running, and no helper behind it.
    fn capture(data: &Path, free: u64) -> (Arc<Capture>, Told) {
        capture_on(data, Arc::new(AtomicU64::new(free)))
    }

    fn capture_on(data: &Path, free: Arc<AtomicU64>) -> (Arc<Capture>, Told) {
        let told = Told::default();
        let to = told.clone();
        std::fs::write(data.join("capture.json"), json!({"folder": data.join("videos"), "start": "all"}).to_string()).unwrap();
        let places = Places { helper: data.join("no-such-program"), data: data.into(), obs: Some(data.into()) };
        let c = Capture::with(data, places, Arc::new(move |_: &str, v: Value| to.lock().unwrap().push(v)), Box::new(Roomy(free)));
        c.go_home(Some("home".into()));
        (c, told)
    }

    fn live(c: &Capture, file: bool, replays_only: bool) -> (u64, mpsc::UnboundedReceiver<Request>) {
        let (send, asked) = mpsc::unbounded_channel();
        let mut library = c.library.lock().unwrap();
        let path = library::place(library.root(), Kind::Session, "Game", "now").unwrap();
        let id = library.begin(Kind::Session, "Game", &path, 5);
        std::fs::write(path, b"video").unwrap();
        c.now.lock().unwrap().live = Some(Live {
            number: 7, screen: false, game: "Game".into(), pid: Some(42), auto: true, replays_only, replay: true, file: file.then_some(id), started: false, send: Some(send), stopping: false,
            kill: Default::default(), full: false, failed: None, muted: false, seconds: 0.0, missed: 0, frames: 0, black: false, about: Value::Null,
        });
        (id, asked)
    }

    fn notes(told: &Told) -> Vec<String> {
        told.lock().unwrap().drain(..).filter(|v| v["is"] == "note").map(|v| v["about"]["what"].as_str().unwrap().to_string()).collect()
    }

    const RECORDING: Event = Event::Recording { width: 1, height: 1, fps: 60, encoder: String::new(), codec: Codec::H264, hdr: false, file: true };

    #[tokio::test]
    async fn the_start_is_heard_once_it_records() {
        let data = folder("start");
        let (c, told) = capture(&data, 100 * GB);
        let (id, mut asked) = live(&c, true, false);
        c.heard(7, Event::Starting { encoder: "x".into() });
        assert!(notes(&told).is_empty());
        c.heard(7, RECORDING);
        c.heard(7, RECORDING);
        // One of another run is nothing to this one.
        c.heard(6, Event::ReplayFailed);
        assert_eq!(notes(&told), ["started"]);
        c.press("mark").unwrap();
        c.heard(7, Event::Marked { seconds: 12.5 });
        c.press("rec").unwrap();
        assert_eq!((asked.try_recv().unwrap(), asked.try_recv().unwrap()), (Request::Mark, Request::Stop));
        // Its input is closed, and what is pressed after that does nothing.
        assert!(asked.try_recv().is_err() && c.press("clip").is_err());
        c.press("rec").unwrap();
        c.heard(7, Event::Saved { file: "x".into(), replay: false, seconds: 20.0, image: Some("data:image/jpeg;base64,YWJj".into()) });
        c.heard(7, Event::Stopped { reason: Stopped::Asked, text: "".into() });
        c.over(7);
        assert_eq!(notes(&told), ["marked", "stopped"]);
        assert!(!c.is_live());
        let item = c.call("library", Value::Null).await.unwrap()["items"][0].clone();
        assert_eq!((&item["id"], &item["marks"], &item["picture"], &item["open"]), (&json!(id), &json!([12.5]), &json!(true), &json!(false)));
        assert_eq!(c.media(&format!("{id}/picture"), None).await.unwrap().body, b"abc");
        assert_eq!(c.media(&id.to_string(), Some("bytes=1-2")).await.unwrap().body, b"id");
        for odd in ["", "x", "99", "../1", "1/../x", &format!("{id}/x")] {
            assert!(c.media(odd, None).await.is_err(), "{odd}");
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn it_fails() {
        let data = folder("fails");
        let (c, told) = capture(&data, 100 * GB);
        // Never begun: no start is heard, and no empty file stays.
        let (id, _asked) = live(&c, true, false);
        std::fs::write(c.path(id).unwrap(), b"").unwrap();
        c.heard(7, Event::Stopped { reason: Stopped::Failed, text: "No encoder.".into() });
        c.over(7);
        assert_eq!(notes(&told), ["failed"]);
        assert!(c.path(id).is_err());
        // Gone without a word. What there is of the file stays.
        let (id, _asked) = live(&c, true, false);
        c.heard(7, RECORDING);
        c.over(7);
        assert_eq!(notes(&told), ["started", "failed"]);
        assert!(!c.library.lock().unwrap().get(id).unwrap().open);
        // The helper isn't there at all. It's said once, and not tried again for this game.
        let game = [Program { pid: 9, path: r"C:\Game\game.exe".into(), handle: 1, width: 1920, height: 1080 }];
        c.call("save", json!({"added": [{"name": "Game", "program": "c:/game/game.exe"}]})).await.unwrap();
        let t = Instant::now();
        for s in [0, 6, 8, 10] {
            c.seen(t + Duration::from_secs(s), &game, Some(if s == 8 { 1 } else { 9 }));
        }
        assert_eq!(notes(&told), ["failed"]);
        assert_eq!(c.state()["game"], "Game");
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn back_in_the_game() {
        let data = folder("back");
        let (c, told) = capture(&data, 100 * GB);
        let game = [Program { pid: 42, path: r"C:\Game\game.exe".into(), handle: 1, width: 1920, height: 1080 }];
        c.call("save", json!({"added": [{"name": "Game", "program": "c:/game/game.exe"}]})).await.unwrap();
        live(&c, true, false);
        let t = Instant::now();
        let seen = |s, front| c.seen(t + Duration::from_secs(s), &game, Some(front));
        seen(0, 42);
        c.heard(7, RECORDING);
        c.press("rec").unwrap();
        seen(6, 8);
        c.heard(7, Event::Stopped { reason: Stopped::Asked, text: "".into() });
        c.over(7);
        assert_eq!(notes(&told), ["started", "stopped"]);
        seen(8, 8);
        assert!(notes(&told).is_empty(), "nobody is in the game");
        // There is no helper to start here, so that it was tried is what tells.
        seen(10, 42);
        assert_eq!(notes(&told), ["failed"]);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn the_drive_fills_up() {
        let data = folder("full");
        let free = Arc::new(AtomicU64::new(3 * GB));
        let (c, told) = capture_on(&data, free.clone());
        let (id, mut asked) = live(&c, true, false);
        c.heard(7, RECORDING);
        c.room();
        c.room();
        assert_eq!(asked.try_recv().unwrap(), Request::Stop);
        c.heard(7, Event::Saved { file: "x".into(), replay: false, seconds: 20.0, image: None });
        c.heard(7, Event::Stopped { reason: Stopped::Asked, text: "".into() });
        c.over(7);
        assert_eq!(notes(&told), ["started", "failed"]);
        assert_eq!((&c.state()["space"]["is"], &c.state()["space"]["id"]), (&json!("full"), &json!(id)));
        // The one that filled it is kept until the next needs its room.
        assert!(c.path(id).unwrap().is_file());
        assert_eq!(c.press("screen").unwrap_err().code, "full");
        assert!(c.path(id).is_ok(), "deleted, and it wasn't enough");
        free.store(20 * GB - 1, Ordering::Relaxed);
        assert!(c.press("screen").is_err());
        assert!(c.path(id).is_err());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn only_the_last_moments() {
        let data = folder("replay");
        let (c, told) = capture(&data, 100 * GB);
        let (_, mut asked) = live(&c, false, true);
        c.press("rec").unwrap();
        assert!(matches!(asked.try_recv().unwrap(), Request::Keep { file: Some(f) } if f.contains("sessions")));
        c.heard(7, RECORDING);
        c.press("rec").unwrap();
        assert_eq!(asked.try_recv().unwrap(), Request::Keep { file: None });
        assert!(c.is_live());
        let clip = c.clips_folder(&c.root(), "Game").unwrap().join("a.mp4");
        std::fs::write(&clip, b"x").unwrap();
        c.press("clip").unwrap();
        c.heard(7, Event::Saved { file: clip.to_string_lossy().into_owned(), replay: true, seconds: 29.8, image: None });
        assert_eq!(notes(&told), ["started", "clipped"]);
        assert_eq!(c.press("screen").unwrap_err().code, "busy");
        // Muted, what is heard has no microphone in it.
        asked.try_recv().unwrap();
        c.press("mic").unwrap();
        let Request::Hear { streams } = asked.try_recv().unwrap() else { panic!() };
        assert!(!streams.is_empty() && streams.iter().all(|s| !matches!(s.heard, fireshare_share::protocol::Heard::Microphone { .. })));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn a_server_someone_leaves() {
        let data = folder("leave");
        let (c, _) = capture(&data, 100 * GB);
        c.call("save", json!({"upload_to": "one", "folders": {"Game": {"to": "one", "tags": ["a"]}, "Other": {"to": "two"}}})).await.unwrap();
        live(&c, false, true);
        let clip = c.clips_folder(&c.root(), "Game").unwrap().join("a.mp4");
        std::fs::write(&clip, b"x").unwrap();
        c.heard(7, Event::Saved { file: clip.to_string_lossy().into_owned(), replay: true, seconds: 29.8, image: None });
        let id = c.library.lock().unwrap().items().iter().find(|i| i.kind == Kind::Clip).unwrap().id;
        c.call("upload", json!({"id": id, "server": "one"})).await.unwrap();
        c.leave("two");
        assert!(c.library.lock().unwrap().get(id).unwrap().send.is_some());
        c.leave("one");
        assert!(c.library.lock().unwrap().get(id).unwrap().send.is_none());
        let s = c.settings();
        assert_eq!((s.upload_to, &s.folders["Game"].to, &s.folders["Other"].to, s.folders["Game"].tags.len()), (None, &None, &None, 1));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn nothing_without_a_home_server() {
        let data = folder("home");
        let (c, _) = capture(&data, 100 * GB);
        c.go_home(None);
        assert_eq!(c.press("screen").unwrap_err().code, "home");
        assert!(c.keys().is_empty());
        c.go_home(Some("home".into()));
        assert_eq!(c.keys().iter().map(|k| k.0).collect::<Vec<_>>(), ["screen"]);
        // A folder isn't taken from the interface's settings.
        let before = c.root();
        c.call("save", json!({"folder": "C:/"})).await.unwrap();
        assert_eq!(c.root(), before);
        std::fs::remove_dir_all(data).unwrap();
    }
}
