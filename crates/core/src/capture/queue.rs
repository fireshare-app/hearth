//! What is done after a recording: clips are made, and what is to go to a server goes there.
//! All of it is in the library's file, so it carries on after a restart, and it needs no window.
use super::clips::{self, About, Edit, Pick, Quality, Room};
use super::library::{Item, Kind, Send};
use super::settings::{Settings, WhilePlaying};
use super::{Capture, args, failure, library, names, windows};
use crate::api::Api;
use crate::app::App;
use crate::upload::{self, Details};
use crate::{Error, Result, runtime};
use base64::Engine as _;
use fireshare_share::protocol::Codec;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_secs(3);
/// After something that may pass by itself, such as a server that can't be reached.
const AGAIN: Duration = Duration::from_secs(60);
/// A server adds a video to its library some time after it has it. After this many looks
/// it's left at that: it is there, and which one it is stays unknown.
const LOOKS: u32 = 40;

#[derive(Default)]
pub struct Queue {
    /// Items something is done with, which aren't to be deleted.
    busy: Mutex<Vec<u64>>,
    /// Open in the editor.
    editing: Mutex<Option<u64>>,
    /// When to try one again.
    later: Mutex<HashMap<u64, Instant>>,
    looks: Mutex<HashMap<u64, u32>>,
    /// Taken off the list while it was on its way.
    stopped: Mutex<Vec<u64>>,
    slow: Arc<AtomicBool>,
    pictures: Turns,
    /// Which are in HDR, of those that were looked at.
    hdr: Mutex<HashMap<u64, bool>>,
}

struct Turns(tokio::sync::Semaphore);
impl Default for Turns {
    fn default() -> Turns {
        Turns(tokio::sync::Semaphore::new(3))
    }
}

struct Busy<'a>(&'a Queue, u64);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy.lock().unwrap();
        if let Some(i) = busy.iter().position(|id| *id == self.1) {
            busy.swap_remove(i);
        }
    }
}

impl Queue {
    fn hold(&self, id: u64) -> Busy<'_> {
        self.busy.lock().unwrap().push(id);
        Busy(self, id)
    }

    pub fn in_use(&self) -> Vec<u64> {
        let mut all = self.busy.lock().unwrap().clone();
        all.extend(*self.editing.lock().unwrap());
        all
    }

    fn put_off(&self, id: u64) {
        self.later.lock().unwrap().insert(id, Instant::now() + AGAIN);
    }

    fn is_due(&self, id: u64) -> bool {
        self.later.lock().unwrap().get(&id).is_none_or(|t| *t <= Instant::now())
    }
}

/// The clip as the editor hands it over.
#[derive(Deserialize)]
struct NewClip {
    #[serde(default)]
    title: String,
    /// A PNG with the text, as large as the picture and see-through elsewhere.
    text: Option<String>,
    upload: Option<String>,
    private: Option<bool>,
    #[serde(flatten)]
    edit: Edit,
}

/// How a name is compared: without case, spaces and marks.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn same_name<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|g| g["name"].as_str().is_some_and(|n| plain(n) == plain(name)))
}

/// The server one goes to by itself, if it does.
pub fn by_itself(s: &Settings, item: &Item, home: Option<&str>) -> Option<String> {
    let folder = s.folders.get(&item.folder);
    let wanted = match item.kind {
        Kind::Clip => folder.and_then(|f| f.clips).unwrap_or(s.up_clips),
        Kind::Session => folder.and_then(|f| f.sessions).unwrap_or(s.up_sessions),
    };
    let to = folder.and_then(|f| f.to.clone()).or_else(|| s.upload_to.clone()).or_else(|| home.map(str::to_string));
    to.filter(|_| wanted)
}

/// The game someone chose for the folder, or else the folder's own name. None for no game.
fn wanted_game(s: &Settings, item: &Item) -> Option<String> {
    match s.folders.get(&item.folder).and_then(|f| f.game.clone()) {
        Some(name) => Some(name).filter(|n| !n.is_empty()),
        None => (item.folder != names::DESKTOP).then(|| item.game.clone()),
    }
}

/// Only for the one who uploads it, as was chosen for this one or else for all of them.
fn is_private(s: &Settings, item: &Item) -> bool {
    item.send.as_ref().and_then(|s| s.private).unwrap_or(s.private)
}

/// What the server calls that game, which it is told of if it hadn't heard of it. Ids mean
/// nothing from one server to the next, so it's asked by name each time.
async fn find_game(api: &Api, token: &str, name: &str) -> Result<Option<(u64, String)>> {
    let known = |game: &Value| game["id"].as_u64().map(|id| (id, game["name"].as_str().unwrap_or(name).to_string()));
    let games = api.ask(token, "GET", "/api/games", &[], None).await?;
    if let Some(game) = same_name(&games, name) {
        return Ok(known(game));
    }
    // One that has nothing in it that this account may see isn't on that list.
    let found = match api.ask(token, "GET", "/api/steamgrid/search", &[("query".into(), name.into())], None).await {
        Ok(found) => found,
        Err(e) if matches!(e.code, "offline" | "wait" | "signed_out") => return Err(e),
        Err(_) => return Ok(None),
    };
    let Some(game) = same_name(&found, name) else { return Ok(None) };
    let id = if game["id"].is_null() { &game["steamgriddb_id"] } else { &game["id"] };
    let body = json!({"name": game["name"], "steamgriddb_id": id, "release_date": game["release_date"]});
    let made = api.ask(token, "POST", "/api/games", &[], Some(&body)).await?;
    Ok(known(&made))
}

/// The folder on the server: the one named for these, or else their game's. None is the server's own.
fn wanted_folder(s: &Settings, item: &Item, game: Option<&str>) -> Option<String> {
    let named = s.folders.get(&item.folder).and_then(|f| f.remote.clone());
    named.or_else(|| game.filter(|_| s.game_folders).map(str::to_string))
}

/// Whether the server can hear of new games, which it does from SteamGridDB. An older one
/// doesn't say, but one with games on it had to get them from somewhere.
async fn has_games(api: &Api, token: &str) -> Result<bool> {
    let me = api.ask(token, "GET", "/api/app/me", &[], None).await?;
    if let Some(has) = me["steamgriddb"].as_bool() {
        return Ok(has);
    }
    Ok(api.ask(token, "GET", "/api/games", &[], None).await?.as_array().is_some_and(|g| !g.is_empty()))
}

/// The tags of those names the server has.
async fn find_tags(api: &Api, token: &str, names: &[String]) -> Result<Vec<u64>> {
    if names.is_empty() {
        return Ok(vec![]);
    }
    let all = api.ask(token, "GET", "/api/tags", &[], None).await?;
    Ok(all.as_array().into_iter().flatten().filter(|t| t["name"].as_str().is_some_and(|n| names.iter().any(|w| w.eq_ignore_ascii_case(n)))).filter_map(|t| t["id"].as_u64()).collect())
}

fn title_of(item: &Item) -> String {
    match item.kind {
        Kind::Session if !item.named() => format!("{} {}", item.title(), item.file.split([' ', '.']).next().unwrap_or_default()),
        _ => item.title(),
    }
}

async fn details(api: &Api, token: &str, s: &Settings, item: &Item, asked: bool, to_home: bool) -> Result<Details> {
    let folder = s.folders.get(&item.folder);
    let game = match wanted_game(s, item) {
        Some(name) => match find_game(api, token, &name).await? {
            Some(game) => Some(game),
            // Another server may well not have it, and there it's no reason to hold it back.
            None if asked || !to_home => None,
            // Nor is there anything to wait for on one that can't look games up.
            None if !has_games(api, token).await? => None,
            None => return Err(Error::new("game", "Pick a game for this folder under Uploads.")),
        },
        None => None,
    };
    let private = is_private(s, item);
    if private {
        let me = api.ask(token, "GET", "/api/app/me", &[], None).await?;
        if !me["features"].as_array().is_some_and(|f| f.iter().any(|f| f == "private_uploads")) {
            return Err(Error::new("private", "This server can't take private uploads yet. Update Fireshare there, or upload to the public feed."));
        }
    }
    Ok(Details {
        title: Some(title_of(item)), folder: wanted_folder(s, item, game.as_ref().map(|g| g.1.as_str())), game_id: game.map(|g| g.0), private: Some(private),
        tag_ids: find_tags(api, token, folder.map_or(&[], |f| &f.tags)).await?, chat_only: false,
    })
}

impl Capture {
    fn ffmpeg(&self) -> Option<PathBuf> {
        Some(runtime::ffmpeg(&self.places.data)).filter(|p| p.is_file())
    }

    pub(super) fn cutter(&self) -> Result<PathBuf> {
        self.ffmpeg().ok_or_else(|| Error::new("ffmpeg", "The part of the app that cuts clips isn't here yet. Open Game capture to download it."))
    }

    fn text_of(&self, id: u64) -> PathBuf {
        self.pictures.join(format!("{id}.png"))
    }

    fn is_playing(&self) -> bool {
        let game = self.now.lock().unwrap().game.clone();
        game.is_some_and(|g| windows::in_front() == Some(g.pid))
    }

    /// Something of the user's own is in front, and heavy work waits for that.
    fn waits(&self) -> bool {
        self.settings().playing == WhilePlaying::Wait && self.is_playing()
    }

    /// When a recording is there: it goes to a server if that's how it's set.
    pub(super) fn send_by_itself(&self, id: u64) {
        let (settings, home) = (self.settings(), self.home.lock().unwrap().clone());
        let mut library = self.library.lock().unwrap();
        let Ok(item) = library.get(id) else { return };
        if let Some(server) = by_itself(&settings, item, home.as_deref()).filter(|to| !item.is_on(to)) {
            let _ = library.change(id, |i| i.send = Some(Send::to(server, false)));
        }
    }

    /// How a clip is made, by what was picked for it.
    fn quality(s: &Settings, about: &About, size: u64, pick: Pick) -> (Quality, bool) {
        // By what the file really takes: it may be from before the settings changed.
        let kbps = if about.seconds > 0.0 && size > 0 { (size as f64 * 8.0 / about.seconds / 1000.0) as u32 } else { s.mbps * 1000 };
        let plain = Quality { height: 720, fps: 60, room: Room::Kbps(5000), codec: s.clip_codec, processor: s.clip_processor, speed: s.clip_speed, sound: s.clip_sound };
        let same = Quality { height: about.height, fps: about.fps.round() as u32, room: Room::Kbps(kbps.clamp(1000, 200_000)), codec: about.codec.unwrap_or(Codec::H264), ..plain };
        match pick {
            Pick::Same => (same, true),
            Pick::Set if s.clip_same => (same, true),
            Pick::Set => (Quality { height: s.clip_height, fps: s.clip_fps, room: if s.clip_constant { Room::Level(s.clip_level) } else { Room::Kbps(s.clip_mbps * 1000) }, ..plain }, false),
            Pick::Small => (plain, false),
        }
    }

    fn new_clip(&self, a: NewClip) -> Result<u64> {
        self.cutter()?;
        let (source, root) = {
            let library = self.library.lock().unwrap();
            (library.get(a.edit.id)?.clone(), library.root().to_path_buf())
        };
        if source.open {
            return Err(Error::new("busy", "It's still being recorded."));
        }
        let mut edit = a.edit.checked(source.seconds)?;
        let text = match &a.text {
            Some(t) => {
                let bytes = t.strip_prefix("data:image/png;base64,").and_then(|t| base64::engine::general_purpose::STANDARD.decode(t).ok());
                Some(bytes.filter(|b| b.starts_with(b"\x89PNG\r\n\x1a\n") && b.len() < 32 * 1024 * 1024).ok_or_else(|| Error::new("args", "The text couldn't be put on the clip."))?)
            }
            None => None,
        };
        edit.text = text.is_some();
        let failed = |_| Error::new("folder", "The clip can't be saved in the recordings folder. Check that there is room, or choose another under Storage.");
        let title = if a.title.trim().is_empty() { source.title() } else { a.title };
        let mut library = self.library.lock().unwrap();
        let path = library::place(&root, Kind::Clip, &source.folder, &title)?;
        // An empty one holds the name until the clip is there.
        std::fs::File::create_new(&path).map_err(failed)?;
        let id = library.begin(Kind::Clip, &source.game, &path, library::now());
        if let Some(text) = text {
            let kept = std::fs::create_dir_all(&self.pictures).and_then(|()| std::fs::write(self.text_of(id), text));
            if let Err(e) = kept {
                library.end(id, 0.0);
                return Err(failed(e));
            }
        }
        let _ = library.change(id, |i| {
            i.edit = Some(edit);
            i.send = a.upload.map(|server| Send { private: a.private, ..Send::to(server, false) });
        });
        Ok(id)
    }

    /// The next clip to make, or the next replay to make smaller.
    fn next_to_make(&self) -> Option<Item> {
        let library = self.library.lock().unwrap();
        library.items().iter().filter(|i| i.edit.is_some() || (i.todo && !i.open)).min_by_key(|i| (i.edit.is_none(), i.id)).cloned()
    }

    async fn make_one(&self, item: Item) {
        let is_clip = item.edit.is_some();
        let _this = self.queue.hold(item.id);
        let _source = item.edit.as_ref().map(|e| self.queue.hold(e.id));
        let result = self.make(&item).await;
        let mut news = vec![("library", Value::Null)];
        {
            let mut library = self.library.lock().unwrap();
            let _ = std::fs::remove_file(self.text_of(item.id));
            match &result {
                Ok(seconds) if is_clip => {
                    library.end(item.id, *seconds);
                    news.push(("note", json!({"what": "made", "id": item.id, "title": item.title(), "to": item.send.as_ref().map(|s| &s.server)})));
                }
                Ok(seconds) => {
                    let size = std::fs::metadata(library.path(&item)).map_or(item.size, |m| m.len());
                    let _ = library.change(item.id, |i| (i.todo, i.size, i.seconds) = (false, size, *seconds));
                }
                // The replay itself is still good.
                Err(_) if !is_clip => {
                    let _ = library.change(item.id, |i| i.todo = false);
                }
                Err(e) => {
                    // Nothing was put in its place, so this takes the empty file away too.
                    library.end(item.id, 0.0);
                    news.push(("note", failure(&format!("\"{}\" couldn't be made. {}", item.title(), e.text))));
                }
            }
        }
        self.tell(news);
    }

    async fn make(&self, item: &Item) -> Result<f64> {
        let (ffmpeg, settings) = (self.cutter()?, self.settings());
        let out = self.path(item.id)?;
        let source = match &item.edit { Some(e) => self.path(e.id)?, None => out.clone() };
        let about = clips::about(&ffmpeg, &source).await?;
        let size = std::fs::metadata(&source).map_or(0, |m| m.len());
        let (edit, (quality, same)) = match &item.edit {
            Some(e) => (e.clone().checked(about.seconds)?, Capture::quality(&settings, &about, size, e.quality)),
            // One that isn't to be made smaller still gets all it holds on one track.
            None if !settings.clip_replays => (Edit::whole(item.id, about.seconds), Capture::quality(&settings, &about, size, Pick::Same)),
            None => (Edit::whole(item.id, about.seconds), Capture::quality(&settings, &about, size, Pick::Set)),
        };
        if item.edit.is_none() && same && about.tracks < 2 {
            return Ok(about.seconds);
        }
        // Not called .mp4 until it is one, or the library would list it.
        let part = out.with_extension("part");
        let id = item.id;
        let told = Mutex::new(Instant::now() - LOOK);
        let progress = |at: f64| {
            let mut told = told.lock().unwrap();
            if told.elapsed() > Duration::from_millis(300) {
                *told = Instant::now();
                (self.emit)("capture", json!({"is": "making", "about": {"id": id, "at": at}}));
            }
        };
        let text = edit.text.then(|| self.text_of(id));
        let result = async {
            clips::make(&ffmpeg, &source, &about, &edit, quality, same, text.as_deref(), &part, progress).await?;
            let made = clips::about(&ffmpeg, &part).await?;
            tokio::fs::rename(&part, &out).await.map_err(|_| Error::new("clip", "Another program has it open."))?;
            if let Ok(picture) = clips::picture(&ffmpeg, &out, made.seconds / 3.0, 360, made.hdr).await {
                self.keep_bytes(id, &picture);
            }
            Ok(made.seconds)
        }.await;
        let _ = tokio::fs::remove_file(&part).await;
        result
    }

    /// The next to send: first come, first served, in each of the two lanes.
    fn next_to_send(&self, asked: bool) -> Option<Item> {
        let library = self.library.lock().unwrap();
        let ready = |i: &&Item| !i.open && !i.todo && i.edit.is_none() && i.send.as_ref().is_some_and(|s| s.asked == asked && !s.refused) && self.queue.is_due(i.id);
        library.items().iter().filter(ready).min_by_key(|i| (i.when, i.id)).cloned()
    }

    fn unsent(&self, id: u64, why: &Error) {
        // Nothing helps these but someone changing something.
        let refused = !matches!(why.code, "offline" | "wait" | "signed_out" | "old_app" | "old_server" | "server" | "game" | "private" | "file" | "changed" | "gone" | "store");
        let _ = self.library.lock().unwrap().change(id, |i| if let Some(s) = &mut i.send {
            (s.why, s.code, s.refused) = (Some(why.text.clone()), Some(why.code.to_string()), refused);
        });
        self.queue.put_off(id);
        self.tell(vec![("library", Value::Null)]);
    }

    /// A server has it, by this app's own upload or one of the interface's.
    pub fn sent(&self, path: &std::path::Path, server: &str) {
        let mut library = self.library.lock().unwrap();
        let Some(id) = library.items().iter().find(|i| library.path(i) == path).map(|i| i.id) else { return };
        let _ = library.change(id, |i| i.arrived(server));
        drop(library);
        self.tell(vec![("library", Value::Null)]);
    }

    /// Takes a recording off this PC, by way of the recycle bin.
    fn remove(&self, id: u64) -> Result<()> {
        if self.queue.busy.lock().unwrap().contains(&id) {
            return Err(Error::new("busy", "It's being uploaded, or a clip is being made of it. Wait until that's done."));
        }
        let mut library = self.library.lock().unwrap();
        let item = library.get(id)?;
        if item.open {
            return Err(Error::new("busy", "It's still being recorded."));
        }
        let path = library.path(item);
        if path.exists() && !windows::recycle(&path) {
            return Err(Error::new("file", "Windows couldn't delete it. Another program may have it open."));
        }
        library.forget(id);
        drop(library);
        let _ = std::fs::remove_file(self.pictures.join(format!("{id}.jpg")));
        Ok(())
    }

    fn rename(&self, id: u64, title: &str) -> Result<Value> {
        if title.trim().is_empty() {
            return Err(Error::new("args", "Give it a name."));
        }
        if self.queue.busy.lock().unwrap().contains(&id) {
            return Err(Error::new("busy", "It's being uploaded. Wait until that's done."));
        }
        let mut library = self.library.lock().unwrap();
        let item = library.get(id)?.clone();
        let from = library.path(&item);
        let name = names::safe(title);
        if item.open || item.edit.is_some() || name == item.title() {
            return Ok(self.about(&item));
        }
        let to = names::free(from.parent().unwrap_or(&from), &name, "mp4");
        std::fs::rename(&from, &to).map_err(|_| Error::new("file", "It couldn't be renamed. Another program may have it open."))?;
        let file = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        library.change(id, |i| i.file = file).map(|i| self.about(&i))
    }

    pub(super) async fn after(self: &Arc<Self>, what: &str, a: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct One { id: u64 }
        #[derive(Deserialize)]
        struct To { id: u64, server: Option<String>, private: Option<bool> }
        #[derive(Deserialize)]
        struct Name { id: u64, title: String }
        #[derive(Deserialize)]
        struct Part { from: Option<f64>, seconds: Option<f64> }
        let changed = || self.tell(vec![("library", Value::Null)]);
        match what {
            "ffmpeg" => {
                let _one = self.fetching.lock().await;
                let (emit, size) = (self.emit.clone(), runtime::ffmpeg_size());
                runtime::download_ffmpeg(&self.places.data, move |have| emit("share_setup", json!({"have": have, "size": size, "what": "ffmpeg"}))).await?;
                self.tell(vec![("state", self.state())]);
                Ok(Value::Null)
            }
            "ffmpeg_size" => Ok(runtime::ffmpeg_size().into()),
            // What the editor needs to know of a session. It isn't deleted while it's open there.
            "edit" => {
                let one: One = args(a)?;
                let about = clips::about(&self.cutter()?, &self.path(one.id)?).await?;
                *self.queue.editing.lock().unwrap() = Some(one.id);
                Ok(json!(about))
            }
            // The same, only to show it.
            "about" => {
                let one: One = args(a)?;
                Ok(json!(clips::about(&self.cutter()?, &self.path(one.id)?).await?))
            }
            "edit_over" => {
                *self.queue.editing.lock().unwrap() = None;
                Ok(Value::Null)
            }
            "wave" => {
                let one: One = args(a.clone())?;
                let (ffmpeg, path) = (self.cutter()?, self.path(one.id)?);
                let about = clips::about(&ffmpeg, &path).await?;
                let part: Part = args(a)?;
                Ok(json!(match part.from.zip(part.seconds).filter(|(from, seconds)| (0.0..=about.seconds).contains(from) && (1.0..=120.0).contains(seconds)) {
                    Some((from, seconds)) => clips::wave_of(&ffmpeg, &path, &about, from, seconds, 120).await,
                    None => clips::wave(&ffmpeg, &path, &about, 120).await,
                }))
            }
            "clip" => {
                let id = self.new_clip(args(a)?)?;
                changed();
                Ok(id.into())
            }
            "upload" => {
                let to: To = args(a)?;
                let home = self.home.lock().unwrap().clone();
                let server = to.server.or_else(|| self.settings().upload_to).or(home).ok_or_else(|| Error::new("home", "Choose your home server first."))?;
                self.queue.later.lock().unwrap().remove(&to.id);
                let item = self.library.lock().unwrap().change(to.id, |i| {
                    // Tried again, it's as was chosen for it before.
                    let before = i.send.as_ref().and_then(|s| s.private);
                    i.send = Some(Send { private: to.private.or(before), ..Send::to(server, true) });
                })?;
                changed();
                Ok(self.about(&item))
            }
            "upload_stop" => {
                let one: One = args(a)?;
                self.library.lock().unwrap().change(one.id, |i| i.send = None)?;
                self.stop_sending(one.id);
                changed();
                Ok(Value::Null)
            }
            "delete" => {
                let one: One = args(a)?;
                let me = self.clone();
                tokio::task::spawn_blocking(move || me.remove(one.id)).await.map_err(|_| Error::new("file", "It couldn't be deleted."))??;
                changed();
                Ok(Value::Null)
            }
            "rename" => {
                let name: Name = args(a)?;
                let item = self.rename(name.id, &name.title)?;
                changed();
                Ok(item)
            }
            _ => Err(Error::new("args", "The app can't do that.")),
        }
    }

    /// A picture out of the middle of one, for the strip in the editor or a card without one.
    pub(super) async fn frame(&self, id: u64, at: f64, height: u32) -> Result<Vec<u8>> {
        let (ffmpeg, path) = (self.cutter()?, self.path(id)?);
        let _turn = self.queue.pictures.0.acquire().await;
        // Each picture of a strip would ask again, and it's always the same.
        let known = self.queue.hdr.lock().unwrap().get(&id).copied();
        let hdr = match known {
            Some(hdr) => hdr,
            None => {
                let hdr = clips::about(&ffmpeg, &path).await?.hdr;
                self.queue.hdr.lock().unwrap().insert(id, hdr);
                hdr
            }
        };
        clips::picture(&ffmpeg, &path, at, height, hdr).await
    }

    /// One that is on its way stops there.
    pub(super) fn stop_sending(&self, id: u64) {
        if self.queue.busy.lock().unwrap().contains(&id) {
            self.queue.stopped.lock().unwrap().push(id);
        }
    }

    /// The settings changed: what waited for a pick may go on.
    pub(super) fn no_waiting(&self) {
        self.queue.later.lock().unwrap().clear();
    }
}

/// Until the app ends.
pub async fn run(app: Arc<App>) {
    tokio::join!(make(&app), lane(&app, true), lane(&app, false), find(&app));
}

async fn make(app: &App) {
    let c = &app.capture;
    loop {
        match c.next_to_make() {
            // Without FFmpeg a replay stays as it is, and there can be no clip.
            Some(item) if c.ffmpeg().is_some() && !c.waits() => c.make_one(item).await,
            Some(item) if c.ffmpeg().is_none() && item.edit.is_none() => {
                let _ = c.library.lock().unwrap().change(item.id, |i| i.todo = false);
            }
            _ => tokio::time::sleep(LOOK / 3).await,
        }
    }
}

async fn lane(app: &App, asked: bool) {
    let c = &app.capture;
    loop {
        match c.next_to_send(asked) {
            Some(item) if asked || !c.waits() => send(app, item, asked).await,
            _ => tokio::time::sleep(LOOK / 3).await,
        }
    }
}

async fn send(app: &App, item: Item, asked: bool) {
    let c = &app.capture;
    let Some(server) = item.send.as_ref().map(|s| s.server.clone()) else { return };
    let _this = c.queue.hold(item.id);
    let id = item.id;
    let going = |sent: u64| (c.emit)("capture", json!({"is": "sending", "about": {"id": id, "sent": sent, "size": item.size}}));
    going(0);
    let result = async {
        let (api, token) = app.known(&server)?;
        let path = c.path(id)?;
        let told = Mutex::new(Instant::now());
        let emit = c.emit.clone();
        let size = item.size;
        let progress: upload::Progress = Arc::new(move |sent| {
            let mut told = told.lock().unwrap();
            if told.elapsed() >= Duration::from_millis(200) {
                *told = Instant::now();
                emit("capture", json!({"is": "sending", "about": {"id": id, "sent": sent, "size": size}}));
            }
        });
        let work = async {
            // It may be there already, from another PC or by hand.
            if let Ok(Some(video)) = upload::known(&api, &token, &path, false).await {
                return Ok(Some(video));
            }
            let details = details(&api, &token, &c.settings(), &item, asked, app.home().as_ref() == Some(&server)).await?;
            upload::send_gently(&api, &token, &path, &details, progress, (!asked).then(|| c.queue.slow.clone())).await.map(|()| None)
        };
        let watch = async {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                c.queue.slow.store(c.settings().playing == WhilePlaying::Slow && c.is_playing(), Ordering::Relaxed);
                let mut stopped = c.queue.stopped.lock().unwrap();
                if let Some(i) = stopped.iter().position(|s| *s == id) {
                    stopped.swap_remove(i);
                    break;
                }
                drop(stopped);
                if !asked && c.waits() {
                    break;
                }
            }
        };
        let result = tokio::select! {
            r = work => app.watched(&server, &token, r).map(Some),
            // What the server has of it stays there, and it goes on from that.
            () = watch => Ok(None),
        };
        result
    }.await;
    match result {
        Ok(Some(video)) => {
            let done = c.library.lock().unwrap().change(id, |i| {
                i.arrived(&server);
                if let Some(on) = i.on.iter_mut().find(|o| o.server == server) {
                    on.video = video.clone();
                }
            });
            c.tell(vec![("library", Value::Null), ("note", json!({"what": "sent", "id": id, "title": item.title(), "server": server}))]);
            if let Ok(done) = done && video.is_some() {
                delete_sent(c, &done);
            }
        }
        Ok(None) => c.tell(vec![("library", Value::Null)]),
        Err(e) => c.unsent(id, &e),
    }
}

/// Only once it was seen there, and not because sending it gave no error.
fn delete_sent(c: &Capture, item: &Item) {
    if c.settings().delete_sent && item.kind == Kind::Clip && item.made && !item.kept && item.send.is_none() && *c.queue.editing.lock().unwrap() != Some(item.id) {
        let path = c.library.lock().unwrap().path(item);
        if windows::recycle(&path) {
            c.library.lock().unwrap().forget(item.id);
            c.tell(vec![("library", Value::Null)]);
        }
    }
}

/// Finds out which video each upload became. A server tells that by the file's hash.
async fn find(app: &App) {
    let c = &app.capture;
    loop {
        tokio::time::sleep(LOOK).await;
        let next = {
            let (library, looks) = (c.library.lock().unwrap(), c.queue.looks.lock().unwrap());
            library.items().iter().filter(|i| looks.get(&i.id).is_none_or(|n| *n < LOOKS))
                .filter_map(|i| i.on.iter().find(|o| o.video.is_none()).map(|o| (i.clone(), o.server.clone())))
                .min_by_key(|(i, _)| looks.get(&i.id).copied().unwrap_or(0))
        };
        let Some((item, server)) = next else { continue };
        *c.queue.looks.lock().unwrap().entry(item.id).or_default() += 1;
        let Ok((api, token)) = app.known(&server) else { continue };
        let Ok(path) = c.path(item.id) else { continue };
        let found = app.watched(&server, &token, upload::known(&api, &token, &path, false).await);
        if let Ok(Some(video)) = found {
            let found = c.library.lock().unwrap().change(item.id, |i| if let Some(on) = i.on.iter_mut().find(|o| o.server == server) {
                on.video = Some(video);
            });
            c.tell(vec![("library", Value::Null)]);
            if let Ok(item) = found {
                delete_sent(c, &item);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::settings::Folder;

    fn item(kind: Kind, folder: &str) -> Item {
        serde_json::from_value(json!({"id": 1, "kind": kind, "folder": folder, "file": "2026-12-28 20-02-14.mp4", "game": folder, "when": 1})).unwrap()
    }

    #[test]
    fn what_goes_by_itself() {
        let mut s = Settings::default();
        let (clip, session) = (item(Kind::Clip, "Game"), item(Kind::Session, "Game"));
        assert_eq!((by_itself(&s, &clip, Some("home")).as_deref(), by_itself(&s, &session, Some("home")), by_itself(&s, &clip, None)), (Some("home"), None, None));
        s.upload_to = Some("other".into());
        s.folders.insert("Game".into(), Folder { clips: Some(false), sessions: Some(true), to: Some("third".into()), ..Default::default() });
        assert_eq!((by_itself(&s, &clip, Some("home")), by_itself(&s, &session, Some("home")).as_deref()), (None, Some("third")));
        assert_eq!(by_itself(&s, &item(Kind::Clip, "Another"), Some("home")).as_deref(), Some("other"));
    }

    #[test]
    fn who_can_see_one() {
        let mut s = Settings::default();
        let chosen = |private| Item { send: Some(Send { private, ..Send::to("home".into(), true) }), ..item(Kind::Clip, "Game") };
        assert_eq!([None, Some(true), Some(false)].map(|p| is_private(&s, &chosen(p))), [false, true, false]);
        s.private = true;
        assert_eq!([None, Some(true), Some(false)].map(|p| is_private(&s, &chosen(p))), [true, true, false]);
        // One from before there was a choice.
        let old: Send = serde_json::from_value(json!({"server": "home", "asked": true})).unwrap();
        assert_eq!(old.private, None);
    }

    #[test]
    fn which_folder() {
        let mut s = Settings::default();
        let clip = item(Kind::Clip, "Game");
        assert_eq!((wanted_folder(&s, &clip, Some("Its real name")).as_deref(), wanted_folder(&s, &clip, None)), (Some("Its real name"), None));
        s.folders.insert("Game".into(), Folder { remote: Some("raids".into()), ..Default::default() });
        assert_eq!(wanted_folder(&s, &clip, Some("Its real name")).as_deref(), Some("raids"));
        s.game_folders = false;
        assert_eq!((wanted_folder(&s, &clip, None).as_deref(), wanted_folder(&s, &item(Kind::Clip, "Other"), Some("Other"))), (Some("raids"), None));
    }

    #[test]
    fn which_game() {
        let mut s = Settings::default();
        assert_eq!((wanted_game(&s, &item(Kind::Clip, "Game")).as_deref(), wanted_game(&s, &item(Kind::Session, "Desktop"))), (Some("Game"), None));
        s.folders.insert("Game".into(), Folder { game: Some("Its real name".into()), ..Default::default() });
        s.folders.insert("None".into(), Folder { game: Some("".into()), ..Default::default() });
        assert_eq!((wanted_game(&s, &item(Kind::Clip, "Game")).as_deref(), wanted_game(&s, &item(Kind::Clip, "None"))), (Some("Its real name"), None));
        let list = json!([{"name": "Tom Clancy's Rainbow Six® Siege", "id": 3}, {"name": "Doom", "id": 4}]);
        assert_eq!(same_name(&list, "Tom Clancys Rainbow Six Siege").unwrap()["id"], 3);
        assert!(same_name(&list, "Doom Eternal").is_none());
        assert_eq!(title_of(&item(Kind::Session, "Desktop")), "Full screen 2026-12-28");
        let named = Item { file: "First try.mp4".into(), ..item(Kind::Session, "Game") };
        assert_eq!((named.title(), title_of(&named)), ("First try".into(), "First try".into()));
        assert_eq!((title_of(&item(Kind::Clip, "Game")), title_of(&item(Kind::Clip, "Desktop"))), ("Game 2026-12-28".into(), "Full screen 2026-12-28".into()));
        let named = Item { file: "The boat did not make it.mp4".into(), ..item(Kind::Clip, "Game") };
        assert_eq!(title_of(&named), "The boat did not make it");
    }
}
