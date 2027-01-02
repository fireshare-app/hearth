//! What the interface can have done, by name, and what it is told of. The window
//! (src-tauri) passes these on; tests and the development bridge do too.
use crate::address::{self, Address};
use crate::api::{Api, Info, SignIn, SignUp, Waited};
use crate::capture::Capture;
use crate::cards::Cards;
use crate::direct::{Direct, Lately};
use crate::download::{self, Wanted};
use crate::pages::Pages;
use crate::pictures::Pictures;
use crate::rooms::{self, Rooms};
use crate::share::{Places, Share};
use crate::store::{Secrets, Server, Servers};
use crate::update::{self, Updates};
use crate::upload::{self, Details};
use crate::{Error, Result, disk, media, private, runtime};
use fireshare_share::protocol::{ANY_HEIGHT, Event, Sound, Source, Start, bitrate};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// More than any screen's picture takes.
const MOST_PASTED: usize = 100 * 1024 * 1024;

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct App {
    data: PathBuf,
    device: String,
    servers: Servers,
    apis: Mutex<HashMap<String, Api>>,
    /// The servers this version of the app can't work with, and why. Nothing is asked of them.
    unfit: Mutex<HashMap<String, Error>>,
    rooms: Mutex<HashMap<String, Rooms>>,
    /// The files someone chose or dropped here, by a number: the interface never names a path.
    files: Mutex<HashMap<u64, PathBuf>>,
    uploads: Mutex<HashMap<u64, tokio::task::AbortHandle>>,
    /// Uploads take turns, a file at a time.
    turn: Arc<tokio::sync::Semaphore>,
    /// Where clips and pictures are saved, and those that were, by the number of their download.
    downloads: Mutex<PathBuf>,
    saving: Mutex<HashMap<u64, tokio::task::AbortHandle>>,
    saved: Mutex<HashMap<u64, PathBuf>>,
    /// A few at a time.
    savers: Arc<tokio::sync::Semaphore>,
    pictures: Pictures,
    share: Arc<Share>,
    /// The share that goes straight to who watches, while there is one.
    direct: Mutex<Option<Arc<Direct>>>,
    pub(crate) lately: Mutex<HashMap<String, Lately>>,
    pub capture: Arc<Capture>,
    pub updates: Updates,
    cards: Cards,
    pub(crate) posts: private::Posts,
    pages: Pages,
    fetching: tokio::sync::Mutex<()>,
    settings: Mutex<Value>,
    count: AtomicU64,
    emit: Emit,
}

/// Where pasted pictures wait to be sent.
fn pasted(places: &Places) -> PathBuf {
    places.data.join("pasted")
}

fn args<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| Error::new("args", format!("The app asked itself for something odd: {e}")))
}

#[derive(Deserialize)]
struct OnServer { server: String }
#[derive(Deserialize)]
struct Login { address: String, #[serde(default)] plain_ok: bool, username: String, password: String }
#[derive(Deserialize)]
struct Code { address: String, #[serde(default)] plain_ok: bool, step: String, code: String }
#[derive(Deserialize)]
struct Join { link: String, #[serde(default)] plain_ok: bool, username: String, password: String, #[serde(default)] display_name: String }
#[derive(Deserialize)]
struct New { address: String, #[serde(default)] plain_ok: bool, username: String, password: String, #[serde(default)] display_name: String }
#[derive(Deserialize)]
struct Ask { server: String, method: String, path: String, #[serde(default)] query: Vec<(String, String)>, body: Option<Value> }
#[derive(Deserialize)]
struct SendRooms { server: String, message: Value }
#[derive(Deserialize)]
struct Upload { server: String, file: u64, #[serde(default)] details: Details }
#[derive(Deserialize)]
struct Download { server: String, #[serde(flatten)] wanted: Wanted }
#[derive(Deserialize)]
/// `height` null: as large as the source is, if the server allows that.
struct ShareTo { server: String, room: u64, source: Source, sound: Sound, height: Option<u32>, fps: u32, #[serde(default)] cursor: bool }

impl App {
    pub fn new(data: &Path, device: &str, secrets: Box<dyn Secrets>, places: Places, emit: Emit) -> Arc<App> {
        let settings = disk::read::<Value>(&data.join("settings.json")).filter(Value::is_object).unwrap_or_else(|| json!({}));
        // What was pasted the last time and never sent.
        let _ = std::fs::remove_dir_all(pasted(&places));
        let servers = Servers::open(&data.join("servers.json"), secrets);
        let pictures = places.data.join("pictures");
        let (folder, known) = (pictures.clone(), servers.list().into_iter().map(|s| s.id).collect::<Vec<_>>());
        private::tidy(data);
        std::thread::spawn(move || Pictures::tidy(&folder, &known));
        let capture = Capture::new(data, places.clone(), emit.clone());
        let updates = Updates::new(&places.data, emit.clone());
        let app = Arc::new(App {
            capture, updates, cards: Cards::new(), posts: Default::default(), pages: Pages::new(), data: data.into(), device: device.into(), servers, pictures: Pictures::open(pictures),
            apis: Default::default(), unfit: Default::default(), rooms: Default::default(), files: Default::default(), uploads: Default::default(),
            downloads: Mutex::new(crate::capture::windows::downloads()), saving: Default::default(), saved: Default::default(), savers: Arc::new(tokio::sync::Semaphore::new(3)),
            turn: Arc::new(tokio::sync::Semaphore::new(1)), share: Arc::new(Share::new(places)), direct: Default::default(), lately: Default::default(), fetching: Default::default(),
            settings: Mutex::new(settings), count: AtomicU64::new(1), emit,
        });
        app.home_changed();
        app
    }

    /// The server most of game capture goes by. Someone chose it, and it's still on the list.
    pub fn home(&self) -> Option<String> {
        let id = self.setting("home_server").as_str()?.to_string();
        self.servers.get(&id).is_ok().then_some(id)
    }

    fn home_changed(&self) {
        self.capture.go_home(self.home());
        (self.emit)("capture", json!({"is": "state", "about": self.capture.state()}));
    }

    pub async fn call(self: &Arc<Self>, what: &str, a: Value) -> Result<Value> {
        match what {
            "capture_kept" => return Ok(self.about_kept().await),
            "capture_take_kept" => return self.take_kept().await.map(|()| Value::Null),
            _ => {}
        }
        if let Some(what) = what.strip_prefix("capture_") {
            return self.capture.call(what, a).await;
        }
        if let Some(what) = what.strip_prefix("private_") {
            return self.private_call(what, a).await;
        }
        match what {
            "servers" => Ok(self.servers.list().iter().map(|s| self.about(s)).collect()),
            // Its name or picture may have changed since it was signed in to, or its version.
            "server_refresh" => {
                let a: OnServer = args(a)?;
                let info = self.meet(&a.server).await?;
                Ok(self.about(&self.servers.looks(&a.server, &info.name, info.picture)?))
            }
            "look" => self.look(a["text"].as_str().unwrap_or_default()).await,
            "sign_in" => {
                let a: Login = args(a)?;
                let api = self.stranger(&a.address, a.plain_ok)?;
                let done = api.sign_in(&a.username, &a.password, &self.device).await?;
                self.signed_in(api, done).await
            }
            "sign_in_code" => {
                let a: Code = args(a)?;
                let api = self.stranger(&a.address, a.plain_ok)?;
                let done = api.sign_in_code(&a.step, &a.code, &self.device).await?;
                self.signed_in(api, done).await
            }
            "join" => {
                let a: Join = args(a)?;
                let invite = address::invite(&a.link)?;
                let api = self.stranger(&invite.server.origin(), a.plain_ok)?;
                let done = api.accept(&invite.code, &a.username, &a.password, &a.display_name, &self.device).await?;
                self.signed_in(api, done).await
            }
            "sign_up" => {
                let a: New = args(a)?;
                let api = self.stranger(&a.address, a.plain_ok)?;
                match api.sign_up(&a.username, &a.password, &a.display_name, &self.device).await? {
                    SignUp::Done(done) => self.signed_in(api, done).await,
                    SignUp::Waiting { claim } => {
                        let info = api.info().await.ok();
                        let name = info.as_ref().map_or_else(|| api.address.shown(), |i| i.name.clone());
                        let server = self.servers.wait(api.address.clone(), &name, &a.username, &claim)?;
                        let server = self.servers.looks(&server.id, &name, info.and_then(|i| i.picture))?;
                        Ok(json!({"server": self.about(&server)}))
                    }
                }
            }
            // Whether an administrator has answered, where an account was asked for.
            "sign_up_check" => {
                let a: OnServer = args(a)?;
                let Some(claim) = self.servers.claim(&a.server)? else {
                    // It was answered just now, to whoever asked before. Or its claim is gone from
                    // the system's store.
                    let server = self.about(&self.servers.stop_waiting(&a.server)?);
                    return Ok(json!({"is": if server["signed_in"] == true { "in" } else { "password" }, "server": server}));
                };
                // Asked with a client of its own: the one kept for a server is for its sign-in.
                let api = Api::new(self.servers.get(&a.server)?.address)?;
                let (is, text) = match api.waited(&claim, &self.device).await? {
                    Waited::Still => return Ok(json!({"is": "waiting"})),
                    Waited::Done(done) => {
                        let mut signed_in = self.signed_in(api, done).await?;
                        signed_in["is"] = "in".into();
                        return Ok(signed_in);
                    }
                    Waited::Password => ("password", None),
                    Waited::Over(text) => ("over", Some(text)),
                };
                Ok(json!({"is": is, "text": text, "server": self.about(&self.servers.stop_waiting(&a.server)?)}))
            }
            "sign_out" => {
                let a: OnServer = args(a)?;
                self.rooms.lock().unwrap().remove(&a.server);
                let token = self.servers.token(&a.server);
                let api = self.api(&a.server);
                // Gone here whatever the server says; told, so the token is worth nothing.
                self.servers.remove(&a.server)?;
                self.home_changed();
                self.capture.leave(&a.server);
                self.apis.lock().unwrap().remove(&a.server);
                self.unfit.lock().unwrap().remove(&a.server);
                self.pictures.forget(&a.server);
                self.drop_post(&a.server, true);
                let told = match (token, api) { (Ok(token), Ok(api)) => api.sign_out(&token).await.is_ok(), _ => true };
                Ok(json!({"told": told}))
            }
            "ask" => {
                let a: Ask = args(a)?;
                let (api, token) = self.known(&a.server)?;
                let result = api.ask(&token, &a.method, &a.path, &a.query, a.body.as_ref()).await;
                self.watched(&a.server, &token, result)
            }
            "rooms_open" => {
                let a: OnServer = args(a)?;
                self.open_rooms(&a.server)?;
                Ok(Value::Null)
            }
            "rooms_send" => {
                let a: SendRooms = args(a)?;
                Ok(self.rooms.lock().unwrap().get(&a.server).is_some_and(|r| r.send(a.message)).into())
            }
            "upload" => self.upload(args(a)?),
            // Whether the server has a file already, so that one can be posted and not sent again.
            "upload_known" => {
                let a: Upload = args(a)?;
                let path = self.file(a.file)?;
                let (api, token) = self.known(&a.server)?;
                let result = upload::known(&api, &token, &path, a.details.chat_only).await;
                let found = self.watched(&a.server, &token, result)?;
                if found.is_some() && self.was_pasted(&path) {
                    let _ = std::fs::remove_file(&path);
                }
                Ok(found.into())
            }
            // One of the recordings on this PC, to go the way of any chosen file.
            "upload_recording" => {
                let id = a["id"].as_u64().ok_or_else(|| Error::new("args", "Which recording?"))?;
                Ok(self.add_files([self.capture.path(id)?]))
            }
            "upload_stop" => {
                if let Some(task) = a["id"].as_u64().and_then(|id| self.uploads.lock().unwrap().remove(&id)) {
                    task.abort();
                }
                Ok(Value::Null)
            }
            "download" => self.download(args(a)?),
            "download_stop" => {
                if let Some(task) = a["id"].as_u64().and_then(|id| self.saving.lock().unwrap().remove(&id)) {
                    task.abort();
                }
                Ok(Value::Null)
            }
            "share_ready" => Ok(json!({"by_page": self.share.places().by_page(), "ready": self.share.places().ready(), "recording_ready": self.share.places().complete(), "size": runtime::download_size(&self.share.places().data, true),
                                      "more": runtime::download_size(&self.share.places().data, false), "needs_runtime": runtime::needs_microsoft_runtime(), "live": self.share.is_live().await,
                                      "version": runtime::version(), "outdated": runtime::outdated(&self.share.places().data), "busy": self.fetching.try_lock().is_err()})),
            // `again` is for one that is here already, and has something wrong with it.
            "share_setup" => {
                let _one = self.fetching.lock().await;
                let again = a["again"] == true;
                if again && self.share.is_live().await {
                    return Err(Error::new("obs", "You're sharing your screen. Stop that first."));
                }
                if again && self.capture.is_live() {
                    return Err(Error::new("obs", "Something is being recorded. Stop that first."));
                }
                // Recording needs a few files more than sharing did before it.
                if again || !self.share.places().complete() {
                    self.share.close_picker().await;
                    let (emit, size) = (self.emit.clone(), runtime::download_size(&self.share.places().data, again));
                    self.share.places().set_up(again, move |have| emit("share_setup", json!({"have": have, "size": size}))).await?;
                    (self.emit)("capture", json!({"is": "state", "about": self.capture.state()}));
                }
                Ok(Value::Null)
            }
            "share_sources" => Ok(json!(self.share.sources().await?)),
            "share_preview" => Ok(json!(self.share.preview(args(a["source"].clone())?).await?)),
            "share_icon" => Ok(json!(self.share.icon(args(a["handle"].clone())?).await?)),
            "share_close" => {
                self.share.close_picker().await;
                Ok(Value::Null)
            }
            "share_start" => self.start_share(args(a)?).await,
            "share_reach" => {
                if let Some(d) = self.direct.lock().unwrap().as_ref() {
                    d.reach(a["server"] == true);
                }
                Ok(Value::Null)
            }
            // The two of a share that the interface sends: what WHIP is to the sharing program.
            "share_offer" => {
                let offer = a["offer"].as_str().filter(|o| o.len() <= 64 * 1024).ok_or_else(|| Error::new("args", "That isn't an offer."))?;
                let pass = self.share.page_pass()?;
                let direct = self.direct.lock().unwrap().clone();
                let answer = match direct {
                    Some(d) => d.relay.source(offer).await.ok_or_else(|| Error::new("share", "The app couldn't take the picture from the browser."))?,
                    None => {
                        let (api, _) = self.known(a["server"].as_str().unwrap_or_default())?;
                        crate::direct::send(&api, &pass, offer.into()).await?
                    }
                };
                Ok(answer.into())
            }
            "share_said" => {
                self.share.page_said(args(a)?);
                Ok(Value::Null)
            }
            "share_stop" => {
                self.share.stop().await;
                Ok(Value::Null)
            }
            "settings" => Ok(self.settings.lock().unwrap().clone()),
            "settings_save" => {
                let home = a.get("home_server").is_some();
                let saved = self.save_settings(a)?;
                if home {
                    self.home_changed();
                }
                Ok(saved)
            }
            "link_card" => {
                let known: Vec<_> = self.servers.list().into_iter().map(|s| s.address).collect();
                let link = a["link"].as_str().unwrap_or_default();
                match self.cards.get(link, &known).await {
                    Ok(card) => Ok(json!(card)),
                    Err(_) => Ok(json!(self.pages.get(link).await?)),
                }
            }
            "update_state" => Ok(self.updates.state()),
            "update_history" => self.updates.history().await,
            "update_look" => self.updates.look().await.map(|()| Value::Null),
            "update_fetch" => self.updates.fetch().await.map(|()| Value::Null),
            // The window (src-tauri) ends the app once this went well.
            "update_install" => self.install_update().await.map(|()| Value::Null),
            _ => Err(Error::new("args", "The app can't do that.")),
        }
    }

    async fn install_update(&self) -> Result<()> {
        if self.capture.is_live() {
            return Err(Error::new("update", "Something is being recorded. Stop that first."));
        }
        if self.share.is_live().await {
            return Err(Error::new("update", "You're sharing your screen. Stop that first."));
        }
        // The installer can't replace a program that is running, and this one takes a moment to end.
        self.share.close_picker().await;
        let helper = &self.share.places().helper;
        for _ in 0..25 {
            if !helper.is_file() || std::fs::OpenOptions::new().write(true).open(helper).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        self.updates.install(false)
    }

    /// Looks for a newer version as the app opens and now and then after. It is downloaded
    /// too, unless someone has turned that off.
    async fn keep_looking(&self) {
        if self.updates.state()["able"] != true {
            return;
        }
        loop {
            let found = self.updates.look().await.is_ok() && self.updates.state()["is"] == "found";
            if found && self.updates_itself() {
                let _ = self.updates.fetch().await;
            }
            tokio::time::sleep(update::EVERY).await;
        }
    }

    fn about(&self, s: &Server) -> Value {
        json!({"id": s.id, "name": s.name, "picture": s.picture, "username": s.username, "shown": s.address.shown(), "origin": s.address.origin(),
               "encrypted": s.address.is_encrypted(), "signed_in": self.servers.token(&s.id).is_ok(), "waiting": s.waiting})
    }

    /// What is behind an invite or an address someone typed, before anything is sent there
    /// but the question.
    async fn look(&self, text: &str) -> Result<Value> {
        let invite = if text.contains('#') || text.trim_start().starts_with("fireshare:") { Some(address::invite(text)?) } else { None };
        let mut server = match &invite { Some(i) => i.server.clone(), None => Address::parse(text)? };
        let mut info = Api::new(server.clone())?.info().await;
        // Typed without https:// or http://, and at home, where many a server has only the
        // latter. The one signing in sees that it isn't encrypted, and has to agree to it.
        if info.as_ref().is_err_and(|e| e.code == "offline") && invite.is_none() && !text.contains("://") && server.is_private() {
            let plain = Address::parse(&format!("http://{}", text.trim()))?;
            if let Ok(found) = Api::new(plain.clone())?.info().await {
                (server, info) = (plain, Ok(found));
            }
        }
        let info = info?;
        let api = Api::new(server.clone())?;
        // The code is as good as an account: it isn't sent in the open just to have a look.
        let from = match &invite { Some(i) if server.is_encrypted() => Some(api.look(&i.code).await?), _ => None };
        let known = self.servers.list().into_iter().find(|s| s.address == server);
        Ok(json!({"kind": if invite.is_some() { "invite" } else { "server" }, "origin": server.origin(), "shown": server.shown(),
                  "encrypted": server.is_encrypted(), "info": info, "from": from.as_ref().and_then(|f| f["from"].as_str()),
                  "expires_at": from.as_ref().and_then(|f| f["expires_at"].as_str()),
                  "known": known.filter(|k| k.waiting || self.servers.token(&k.id).is_ok()).map(|k| k.id)}))
    }

    /// A server about to be sent a password. Without HTTPS that takes a yes of its own.
    fn stranger(&self, address: &str, plain_ok: bool) -> Result<Api> {
        let address = Address::parse(address)?;
        if !address.is_encrypted() && !plain_ok {
            return Err(Error::new("needs_yes", "The connection to this server isn't encrypted. Anyone on the same network could read your password."));
        }
        Api::new(address)
    }

    async fn signed_in(self: &Arc<Self>, api: Api, done: SignIn) -> Result<Value> {
        let (token, me) = match done {
            SignIn::NeedsCode { step } => return Ok(json!({"needs_code": true, "step": step})),
            SignIn::Done { token, me } => (token, me),
        };
        let name = api.info().await.map(|i| i.name).unwrap_or_else(|_| api.address.shown());
        let before = self.servers.list().into_iter().find(|s| s.address == api.address).and_then(|s| self.servers.token(&s.id).ok());
        let server = self.servers.add(api.address.clone(), &name, me["username"].as_str().unwrap_or_default(), &token)?;
        if let Some(before) = before {
            // Signed in again over an old sign-in, which would otherwise stay good unseen.
            let _ = tokio::time::timeout(Duration::from_secs(5), api.sign_out(&before)).await;
        }
        self.rooms.lock().unwrap().remove(&server.id);
        // It may be someone else who signs in now.
        self.pictures.forget(&server.id);
        self.drop_post(&server.id, false);
        self.apis.lock().unwrap().insert(server.id.clone(), api);
        self.unfit.lock().unwrap().remove(&server.id);
        Ok(json!({"server": self.about(&server)}))
    }

    fn api(&self, id: &str) -> Result<Api> {
        let server = self.servers.get(id)?;
        let mut apis = self.apis.lock().unwrap();
        if let Some(api) = apis.get(id) {
            return Ok(api.clone());
        }
        let api = Api::new(server.address)?;
        apis.insert(id.into(), api.clone());
        Ok(api)
    }

    /// What a server says of itself now. With one of a version that can't work with this app's,
    /// everything stops, until it's asked again and can.
    async fn meet(&self, id: &str) -> Result<Info> {
        let api = self.api(id)?;
        let mut result = api.info().await;
        match &mut result {
            Ok(_) => { self.unfit.lock().unwrap().remove(id); }
            Err(e) if matches!(e.code, "old_app" | "old_server") => {
                // Whether it's this person who can update it. An answer that makes no sense is a no.
                let me = match self.servers.token(id) { Ok(token) if e.code == "old_server" => api.ask(&token, "GET", "/api/app/me", &[], None).await.ok(), _ => None };
                e.detail = Some(json!({"admin": me.is_some_and(|me| me["admin"] == true)}));
                // It may have been signed out of in the meantime.
                if self.has_server(id) {
                    self.unfit.lock().unwrap().insert(id.into(), e.clone());
                }
                self.rooms.lock().unwrap().remove(id);
                self.drop_post(id, false);
                (self.emit)("unfit", json!({"server": id, "error": e}));
            }
            // Away, or restarting. What it was before holds.
            Err(_) => {}
        }
        result
    }

    pub(crate) fn known(&self, id: &str) -> Result<(Api, String)> {
        if let Some(why) = self.unfit.lock().unwrap().get(id) {
            return Err(why.clone());
        }
        Ok((self.api(id)?, self.servers.token(id)?))
    }

    /// Passes a result on, having seen to it when it says this device was signed out. By then
    /// there may be a new sign-in, which the old one's end is nothing to.
    pub(crate) fn watched<T>(&self, id: &str, token: &str, result: Result<T>) -> Result<T> {
        if result.as_ref().is_err_and(|e| e.code == "signed_out") {
            self.over(id, token);
        }
        result
    }

    fn over(&self, id: &str, token: &str) {
        if self.servers.token(id).is_ok_and(|t| t == token) {
            self.servers.forget_token(id);
            self.pictures.forget(id);
            self.drop_post(id, false);
            self.rooms.lock().unwrap().remove(id);
            (self.emit)("signed_out", json!({"server": id}));
        }
    }

    fn open_rooms(self: &Arc<Self>, id: &str) -> Result<()> {
        let (api, token) = self.known(id)?;
        let (app, server, mine) = (Arc::downgrade(self), id.to_string(), token.clone());
        let connection = Rooms::connect(api.address, token, move |event| {
            let Some(app) = app.upgrade() else { return };
            let payload = match event {
                rooms::Event::Message(m) if app.direct_news(&server, &m) || app.private_news(&server, &m) => return,
                rooms::Event::Message(m) => json!({"server": server, "is": "message", "message": m}),
                rooms::Event::Online => json!({"server": server, "is": "online"}),
                rooms::Event::Offline { blocked } => json!({"server": server, "is": "offline", "blocked": blocked}),
                rooms::Event::NoRooms => json!({"server": server, "is": "no_rooms"}),
                rooms::Event::SignedOut => return app.over(&server, &mine),
            };
            (app.emit)("rooms", payload);
        });
        self.rooms.lock().unwrap().insert(id.into(), connection);
        Ok(())
    }

    pub fn has_server(&self, id: &str) -> bool {
        self.servers.get(id).is_ok()
    }

    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    pub(crate) fn servers(&self) -> &Servers {
        &self.servers
    }

    pub(crate) fn sharer(&self) -> Arc<Share> {
        self.share.clone()
    }

    pub(crate) fn tell(&self, what: &str, about: Value) {
        (self.emit)(what, about);
    }

    /// Over a server's rooms connection. False when it can't be sent now.
    pub(crate) fn say(&self, server: &str, message: Value) -> bool {
        self.rooms.lock().unwrap().get(server).is_some_and(|r| r.say(message))
    }

    pub(crate) fn lately(&self, server: &str) -> Lately {
        self.lately.lock().unwrap().get(server).cloned().unwrap_or_default()
    }

    pub(crate) fn direct(&self, server: &str) -> Option<Arc<Direct>> {
        self.direct.lock().unwrap().as_ref().filter(|d| d.server == server).cloned()
    }

    /// Game capture's own work and the look for updates, for as long as the app runs.
    pub async fn run(self: Arc<Self>) {
        tokio::join!(self.capture.clone().run(), crate::capture::queue::run(self.clone()), crate::capture::kept::run(self.clone()), self.keep_looking());
    }

    /// Files chosen in the window's dialog or dropped on it.
    pub fn add_files(&self, paths: impl IntoIterator<Item = PathBuf>) -> Value {
        let mut files = self.files.lock().unwrap();
        paths.into_iter().take(200).filter_map(|path| {
            let kind = upload::kind_of(&path);
            let about = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            let number = self.count.fetch_add(1, Ordering::Relaxed);
            // Of any kind: a private message takes them all. What isn't for a room isn't uploaded.
            files.insert(number, path);
            Some(json!({"file": number, "name": name, "size": about.len(), "kind": kind}))
        }).collect()
    }

    /// A picture that was copied and is no file. It is made one until it is sent.
    pub fn add_picture(&self, png: &[u8]) -> Result<Value> {
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() > MOST_PASTED {
            return Err(Error::new("file", "That can't be pasted here. Save it as a file, and drop that on the window."));
        }
        let failed = |_| Error::new("disk", "The picture could not be saved. Check that there is room on the disk.");
        let folder = pasted(self.share.places());
        std::fs::create_dir_all(&folder).map_err(failed)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let file = folder.join(format!("pasted-{now}.png"));
        std::fs::write(&file, png).map_err(failed)?;
        Ok(self.add_files([file]))
    }

    /// Someone pasted it, and once it was sent it has no use.
    pub(crate) fn was_pasted(&self, path: &Path) -> bool {
        path.starts_with(pasted(self.share.places()))
    }

    pub(crate) fn file(&self, number: u64) -> Result<PathBuf> {
        self.files.lock().unwrap().get(&number).cloned().ok_or_else(|| Error::new("file", "Choose that file again."))
    }

    fn upload(self: &Arc<Self>, a: Upload) -> Result<Value> {
        let path = self.file(a.file)?;
        let (api, token) = self.known(&a.server)?;
        let id = self.count.fetch_add(1, Ordering::Relaxed);
        let app = self.clone();
        // Held until the task is on the list, so it can't come off it first.
        let mut uploads = self.uploads.lock().unwrap();
        let task = tokio::spawn(async move {
            let _turn = app.turn.clone().acquire_owned().await;
            let last = Mutex::new(Instant::now() - Duration::from_secs(1));
            let emit = app.emit.clone();
            let progress: upload::Progress = Arc::new(move |sent| {
                let mut last = last.lock().unwrap();
                if last.elapsed() >= Duration::from_millis(200) {
                    *last = Instant::now();
                    emit("upload", json!({"id": id, "is": "going", "sent": sent}));
                }
            });
            (app.emit)("upload", json!({"id": id, "is": "going", "sent": 0}));
            let result = upload::send(&api, &token, &path, &a.details, progress).await;
            let said = match app.watched(&a.server, &token, result) {
                Ok(()) => {
                    if !a.details.chat_only {
                        app.capture.sent(&path, &a.server);
                    }
                    if app.was_pasted(&path) {
                        let _ = std::fs::remove_file(&path);
                    }
                    json!({"id": id, "is": "done"})
                }
                Err(e) => json!({"id": id, "is": "failed", "error": e}),
            };
            app.uploads.lock().unwrap().remove(&id);
            (app.emit)("upload", said);
        });
        uploads.insert(id, task.abort_handle());
        Ok(id.into())
    }

    /// Saves a clip or a picture on this PC. The interface hears how it goes, and never where to.
    fn download(self: &Arc<Self>, a: Download) -> Result<Value> {
        let (api, token) = self.known(&a.server)?;
        let folder = self.downloads.lock().unwrap().clone();
        let id = self.count.fetch_add(1, Ordering::Relaxed);
        let app = self.clone();
        // Held until the task is on the list, so it can't come off it first.
        let mut saving = self.saving.lock().unwrap();
        let task = tokio::spawn(async move {
            let title = a.wanted.name();
            (app.emit)("download", json!({"id": id, "is": "going", "title": title, "have": 0, "size": null}));
            let _turn = app.savers.clone().acquire_owned().await;
            let last = Mutex::new(Instant::now());
            let result = download::save(&api, &token, &a.wanted, &folder, |have, size| {
                let mut last = last.lock().unwrap();
                if last.elapsed() >= Duration::from_millis(200) {
                    *last = Instant::now();
                    (app.emit)("download", json!({"id": id, "is": "going", "title": title, "have": have, "size": size}));
                }
            }).await;
            let said = match app.watched(&a.server, &token, result) {
                Ok(path) => {
                    app.saved.lock().unwrap().insert(id, path);
                    json!({"id": id, "is": "done", "title": title})
                }
                Err(e) => json!({"id": id, "is": "failed", "title": title, "error": e}),
            };
            app.saving.lock().unwrap().remove(&id);
            (app.emit)("download", said);
        });
        saving.insert(id, task.abort_handle());
        Ok(id.into())
    }

    /// Saves something that is on this PC already where downloads go, and shows it among them.
    pub(crate) fn save_copy(self: &Arc<Self>, title: String, save: impl FnOnce(&Path) -> Result<PathBuf> + Send + 'static) -> u64 {
        let folder = self.downloads.lock().unwrap().clone();
        let id = self.count.fetch_add(1, Ordering::Relaxed);
        let app = self.clone();
        (self.emit)("download", json!({"id": id, "is": "going", "title": title, "have": 0, "size": null}));
        tokio::task::spawn_blocking(move || {
            let said = match save(&folder) {
                Ok(path) => {
                    app.saved.lock().unwrap().insert(id, path);
                    json!({"id": id, "is": "done", "title": title})
                }
                Err(e) => json!({"id": id, "is": "failed", "title": title, "error": e}),
            };
            (app.emit)("download", said);
        });
        id
    }

    /// Where a download went, to show it there.
    pub fn saved(&self, id: u64) -> Result<PathBuf> {
        self.saved.lock().unwrap().get(&id).filter(|p| p.is_file()).cloned().ok_or_else(|| Error::new("file", "That file isn't there any more."))
    }

    /// Somewhere else than Windows' folder for it: for tests, and working on the interface.
    pub fn save_in(&self, folder: PathBuf) {
        *self.downloads.lock().unwrap() = folder;
    }

    async fn start_share(self: &Arc<Self>, a: ShareTo) -> Result<Value> {
        let (api, token) = self.known(&a.server)?;
        let by_page = self.share.places().by_page();
        if !by_page && !self.share.places().ready() {
            return Err(Error::new("share", "Sharing isn't set up yet."));
        }
        if self.share.is_live().await {
            return Err(Error::new("share", "You're already sharing."));
        }
        let leave = self.watched(&a.server, &token, api.share(&token, a.room).await)?;
        let most = |key: &str, default: u64| leave["limits"][key].as_u64().unwrap_or(default) as u32;
        let height = lines(a.height, &leave["limits"]);
        let fps = a.fps.min(most("fps", 60)).clamp(15, 60);
        let kbps = bitrate(height, fps).min(most("mbps", 8).clamp(1, 50) * 1000);
        // A server from before there was a choice says nothing of it.
        let route = leave["route"].as_str().unwrap_or("server");
        let direct = match route {
            "server" => None,
            "direct" => Some(self.open_direct(&a.server, a.room, &leave, kbps, true).await?),
            _ => self.open_direct(&a.server, a.room, &leave, kbps, false).await.ok(),
        };
        let (url, pass) = match &direct {
            Some(d) => (d.relay.url.clone(), d.relay.token.clone()),
            // The app's own idea of where that is, not the server's.
            None => (api.address.join("/_voice/whip/v1")?.into(), leave["token"].as_str().ok_or_else(|| Error::new("server", "The server gave no leave to share."))?.into()),
        };
        let start = Start {
            source: a.source, sound: a.sound, height, fps, kbps, cursor: a.cursor,
            url, token: pass.clone(), app_pid: std::process::id(),
        };
        self.share.close_picker().await;
        let (emit, server, room) = (self.emit.clone(), a.server.clone(), a.room);
        let app = Arc::downgrade(self);
        let way = if direct.is_some() { route } else { "server" };
        let mine = direct.as_ref().map(Arc::downgrade);
        *self.direct.lock().unwrap() = direct;
        let tell: crate::share::Tell = Arc::new(move |event| {
            if let (Some(app), Some(d)) = (app.upgrade(), mine.as_ref().and_then(|d| d.upgrade())) {
                match &event {
                    Event::Live { .. } => app.direct_live(&d),
                    Event::Stopped { .. } => {
                        app.say(&server, json!({"type": "share", "on": false}));
                        app.direct.lock().unwrap().take_if(|now| Arc::ptr_eq(now, &d));
                    }
                    _ => {}
                }
            }
            if let Event::Stopped { .. } = &event {
                // A share that was cut off may still stand on the server, and keep a new one out.
                if let (Some(app), Ok(api), Some(token)) = (app.upgrade(), Api::new(api.address.clone()), Some(token.clone())) {
                    tokio::spawn(async move { app.clear_share(&api, &token, room).await });
                }
            }
            emit("share", json!({"server": server, "room": room, "event": event}));
        });
        let started = if by_page {
            self.share.start_by_page(pass, tell);
            Ok(())
        } else {
            self.share.start(start, tell).await
        };
        if started.is_err() {
            *self.direct.lock().unwrap() = None;
        }
        started?;
        Ok(json!({"height": height, "fps": fps, "kbps": kbps, "route": way}))
    }

    pub(crate) async fn clear_share(&self, api: &Api, token: &str, room: u64) {
        if let Ok(me) = api.ask(token, "GET", "/api/app/me", &[], None).await && let Some(id) = me["id"].as_u64() {
            let _ = api.ask(token, "DELETE", &format!("/api/rooms/{room}/voice/{id}"), &[("only".into(), "share".into())], None).await;
        }
    }

    /// One thing at a time: what isn't named stays as it was, and null takes it out.
    fn save_settings(&self, new: Value) -> Result<Value> {
        let mut settings = self.settings.lock().unwrap();
        let mut next = settings.clone();
        if let (Some(all), Some(new)) = (next.as_object_mut(), new.as_object()) {
            for (k, v) in new {
                if v.is_null() { all.remove(k); } else { all.insert(k.clone(), v.clone()); }
            }
        }
        let text = serde_json::to_vec_pretty(&next).unwrap_or_default();
        if text.len() > 64 * 1024 {
            return Err(Error::new("args", "Those settings are too large."));
        }
        disk::write(&self.data.join("settings.json"), &text).map_err(|_| Error::new("store", "The settings could not be saved."))?;
        *settings = next.clone();
        Ok(next)
    }

    pub fn setting(&self, key: &str) -> Value {
        self.settings.lock().unwrap()[key].clone()
    }

    /// Whether new versions are downloaded and installed without asking. On until turned off.
    pub fn updates_itself(&self) -> bool {
        self.setting("auto_update") != false
    }

    /// `where_` is "/<server>/<path on it>?<query>".
    pub async fn media(self: &Arc<Self>, where_: &str, range: Option<&str>) -> Result<media::Media> {
        let (id, path) = where_.trim_start_matches('/').split_once('/').ok_or_else(|| Error::new("path", "Which server?"))?;
        if id == "local" {
            return self.capture.media(path, range).await;
        }
        if id == "link" {
            return self.cards.picture(path).await;
        }
        if id == "page" {
            return self.pages.media(path, range).await;
        }
        if id == "private" {
            return self.private_media(path, range).await;
        }
        let (api, token) = self.known(id)?;
        let path = format!("/{path}");
        // A player asks for a part, and what it plays isn't kept.
        if range.is_none() && let Some(kept) = self.pictures.get(id, &path) {
            if kept.old && self.pictures.ask(id, &path) {
                let (app, id, etag) = (self.clone(), id.to_string(), kept.etag);
                tokio::spawn(async move {
                    app.still_the_same(&api, &token, &id, &path, etag).await;
                    app.pictures.asked(&id, &path);
                });
            }
            return Ok(kept.media);
        }
        let result = media::get(&api, &token, &path, range).await;
        if range.is_none() && let Ok(m) = &result && self.servers.token(id).is_ok_and(|t| t == token) {
            self.pictures.keep(id, &path, m);
        }
        self.watched(id, &token, result)
    }

    /// Asks about a picture that was kept a while ago. What comes of it is there the next time.
    async fn still_the_same(&self, api: &Api, token: &str, id: &str, path: &str, etag: Option<String>) {
        let result = self.watched(id, token, media::again(api, token, path, etag.as_deref()).await);
        // Signed out meanwhile, or in as someone else.
        if !self.servers.token(id).is_ok_and(|t| t == token) {
            return;
        }
        match result {
            Ok(media::Again::New(m)) => self.pictures.keep(id, path, &m),
            Ok(media::Again::Same(keep)) => {
                if let Some(kept) = self.pictures.get(id, path) {
                    self.pictures.still(id, path, kept, keep);
                }
            }
            Err(e) if ["gone", "refused", "type"].contains(&e.code) => self.pictures.drop_one(id, path),
            Err(_) => {}
        }
    }
}

/// The most lines to send: what was chosen, within what the server allows. Null is as large as
/// the source is, for either.
fn lines(chosen: Option<u32>, limits: &Value) -> u32 {
    let most = match limits.get("height") {
        Some(Value::Null) => ANY_HEIGHT,
        said => said.and_then(Value::as_u64).map_or(1080, |h| h.min(ANY_HEIGHT as u64) as u32),
    };
    chosen.unwrap_or(ANY_HEIGHT).min(most).clamp(240, ANY_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoSecrets;
    impl Secrets for NoSecrets {
        fn get(&self, _: &str) -> Result<Option<String>> {
            Ok(None)
        }
        fn set(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
        fn remove(&self, _: &str) {}
    }

    struct Signed;
    impl Secrets for Signed {
        fn get(&self, _: &str) -> Result<Option<String>> {
            Ok(Some("fsd_t".into()))
        }
        fn set(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
        fn remove(&self, _: &str) {}
    }

    #[tokio::test]
    async fn a_picture_is_fetched_once() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let asked = Arc::new(AtomicU64::new(0));
        let count = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0; 16 * 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                count.fetch_add(1, Ordering::SeqCst);
                let rule = if String::from_utf8_lossy(&buf[..n]).contains("/locked/") { "private, no-cache" } else { "no-cache" };
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: image/webp\r\ncache-control: {rule}\r\netag: \"1\"\r\ncontent-length: 3\r\nconnection: close\r\n\r\nabc").as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        let data = std::env::temp_dir().join(format!("fireshare-kept-{:x}", rand::random::<u64>()));
        let id = Servers::open(&data.join("servers.json"), Box::new(Signed)).add(address, "A", "sam", "fsd_t").unwrap().id;
        let start = || App::new(&data, "Test", Box::new(Signed), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, Arc::new(|_: &str, _: Value| ()));
        let (kept, locked) = (format!("/{id}/_content/derived/x/thumbnail"), format!("/{id}/_content/locked/x"));
        let app = start();
        for _ in 0..3 {
            assert_eq!(app.media(&kept, None).await.unwrap().body, b"abc");
        }
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // Also after the app was closed.
        let app = { drop(app); start() };
        assert_eq!(app.media(&kept, None).await.unwrap().body, b"abc");
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        for _ in 0..2 {
            app.media(&locked, None).await.unwrap();
        }
        assert_eq!(asked.load(Ordering::SeqCst), 3);
        app.call("sign_out", json!({"server": id})).await.unwrap();
        assert!(!data.join("pictures").join(&id).exists());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[tokio::test]
    async fn nothing_is_asked_of_a_server_that_doesnt_fit() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        // Which versions it is good for, and what it was asked.
        let (versions, asked) = (Arc::new(Mutex::new((1, 1))), Arc::new(Mutex::new(Vec::<String>::new())));
        let (its, kept) = (versions.clone(), asked.clone());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0; 16 * 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let (oldest, newest) = *its.lock().unwrap();
                let body = match path.as_str() {
                    "/api/app/info" => json!({"fireshare": true, "api": newest, "api_oldest": oldest, "name": "A", "hearth": "on", "voice": true}),
                    _ => json!({"admin": true}),
                }.to_string();
                kept.lock().unwrap().push(path);
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        let data = std::env::temp_dir().join(format!("fireshare-unfit-{:x}", rand::random::<u64>()));
        let id = Servers::open(&data.join("servers.json"), Box::new(Signed)).add(address, "A", "sam", "fsd_t").unwrap().id;
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        let emit: Emit = Arc::new(move |what: &str, v: Value| if what == "unfit" { heard.lock().unwrap().push(v) });
        let app = App::new(&data, "Test", Box::new(Signed), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, emit);
        let refresh = || app.call("server_refresh", json!({"server": id}));
        let ask = || app.call("ask", json!({"server": id, "method": "GET", "path": "/api/videos"}));

        // A newer one that still works with this app.
        *versions.lock().unwrap() = (1, 7);
        refresh().await.unwrap();
        ask().await.unwrap();
        for (now, code, admin) in [((6, 7), "old_app", false), ((0, 0), "old_server", true)] {
            *versions.lock().unwrap() = now;
            let e = refresh().await.unwrap_err();
            assert_eq!((e.code, e.detail), (code, Some(json!({"admin": admin}))));
            let last = told.lock().unwrap().pop().unwrap();
            assert_eq!((&last["server"], &last["error"]["code"]), (&json!(id), &json!(code)));
            asked.lock().unwrap().clear();
            assert_eq!(ask().await.unwrap_err().code, code);
            assert!(app.call("rooms_open", json!({"server": id})).await.is_err());
            assert!(asked.lock().unwrap().is_empty());
        }
        // It was updated.
        *versions.lock().unwrap() = (1, 1);
        refresh().await.unwrap();
        ask().await.unwrap();
        // One that doesn't fit can still be signed out of.
        *versions.lock().unwrap() = (6, 7);
        refresh().await.unwrap_err();
        assert_eq!(app.call("sign_out", json!({"server": id})).await.unwrap()["told"], true);
        assert!(app.unfit.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_share_is_no_larger_than_the_server_allows() {
        for (chosen, limits, height) in [
            (Some(1080), json!({"height": 720}), 720), (Some(720), json!({"height": 1440}), 720),
            (None, json!({"height": 1440}), 1440), (Some(2160), json!({"height": null}), 2160), (None, json!({"height": null}), ANY_HEIGHT),
            (None, json!({}), 1080), (None, json!({"height": "all"}), 1080), (None, json!({"height": 99999999999u64}), ANY_HEIGHT),
        ] {
            assert_eq!(lines(chosen, &limits), height, "{chosen:?} {limits}");
        }
    }

    #[tokio::test]
    async fn a_share_from_before_a_crash_is_given_up() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let data = std::env::temp_dir().join(format!("fireshare-share-{:x}", rand::random::<u64>()));
        let id = Servers::open(&data.join("servers.json"), Box::new(Signed)).add(address, "A", "sam", "fsd_t").unwrap().id;
        let app = App::new(&data, "Test", Box::new(Signed), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, Arc::new(|_: &str, _: Value| ()));
        let person = |user: u64, sharing: bool| json!({"user": user, "sharing": sharing});
        // The server's word of who shares, and whether the app has something to take back.
        for (voice, gives_up) in [
            (json!({"3": [person(1, true), person(2, false)]}), true),
            (json!({"3": [person(1, false), person(2, true)]}), false),
            (json!({}), false),
        ] {
            app.call("rooms_open", json!({"server": id})).await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(listener.accept().await.unwrap().0).await.unwrap();
            ws.send(Message::text(json!({"type": "hello", "me": {"id": 1}, "voice": voice}).to_string())).await.unwrap();
            let said = tokio::time::timeout(Duration::from_millis(if gives_up { 10000 } else { 300 }), ws.next()).await;
            let said = said.ok().map(|m| serde_json::from_str::<Value>(m.unwrap().unwrap().to_text().unwrap()).unwrap());
            assert_eq!(said, gives_up.then(|| json!({"type": "share", "on": false})), "{voice}");
        }
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Private messages are on this PC and nowhere else.
    #[test]
    fn private_messages_outlive_what_goes_wrong_around_them() {
        use crate::store::testing::MemorySecrets;
        /// A credential store that can't be asked right now.
        #[derive(Clone, Default)]
        struct Moody(Arc<MemorySecrets>, Arc<std::sync::atomic::AtomicBool>);
        impl Secrets for Moody {
            fn get(&self, id: &str) -> Result<Option<String>> {
                if self.1.load(Ordering::Relaxed) { Err(Error::new("store", "Not now.")) } else { self.0.get(id) }
            }
            fn set(&self, id: &str, token: &str) -> Result<()> {
                self.0.set(id, token)
            }
            fn remove(&self, id: &str) {
                self.0.remove(id)
            }
        }
        let data = std::env::temp_dir().join(format!("fireshare-kept-{:x}", rand::random::<u64>()));
        let secrets = Moody::default();
        let start = || App::new(&data, "Test", Box::new(secrets.clone()), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, Arc::new(|_: &str, _: Value| ()));
        let app = start();
        let server = app.servers.add(Address::parse("a.example").unwrap(), "A", "sam", "fsd_t").unwrap().id;
        let ed = app.open_vault(&server, 1).unwrap().ed();
        let vaults = || std::fs::read_dir(data.join("private")).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with("-journal")).collect::<Vec<_>>();

        // The key can't be read: nothing is opened, and no other is made in its place.
        secrets.1.store(true, Ordering::Relaxed);
        assert_eq!(app.open_vault(&server, 1).err().map(|e| e.code), Some("store"));
        secrets.1.store(false, Ordering::Relaxed);
        assert_eq!(app.open_vault(&server, 1).unwrap().ed(), ed);

        // The list was cut off as it was written: the copy of it is read.
        std::fs::write(data.join("servers.json"), "[{\"id\"").unwrap();
        let app = start();
        assert_eq!(app.servers.list().iter().map(|s| s.id.clone()).collect::<Vec<_>>().join(" "), server);
        assert_eq!(app.open_vault(&server, 1).unwrap().ed(), ed);

        // And without one the list is lost, but not the messages, however often the app starts.
        std::fs::write(data.join("servers.json"), "").unwrap();
        std::fs::write(data.join("servers.json.bak"), "").unwrap();
        assert!(start().servers.list().is_empty());
        start().servers.add(Address::parse("b.example").unwrap(), "B", "sam", "fsd_t").unwrap();
        assert_eq!(start().open_vault(&server, 1).unwrap().ed(), ed);

        // What was signed out of goes, also what was in use at the time.
        std::fs::write(data.join("private").join(format!("{server}.left")), "").unwrap();
        start();
        assert_eq!(vaults(), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn it_updates_itself_until_that_is_turned_off() {
        let data = std::env::temp_dir().join(format!("fireshare-auto-{:x}", rand::random::<u64>()));
        let start = || App::new(&data, "Test", Box::new(NoSecrets), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, Arc::new(|_: &str, _: Value| ()));
        let app = start();
        assert!(app.updates_itself());
        app.save_settings(json!({"auto_update": false})).unwrap();
        assert!(!app.updates_itself() && !start().updates_itself());
        app.save_settings(json!({"auto_update": true})).unwrap();
        assert!(start().updates_itself());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_pasted_picture_is_a_file_until_the_next_start() {
        let data = std::env::temp_dir().join(format!("fireshare-paste-{:x}", rand::random::<u64>()));
        let start = || App::new(&data, "Test", Box::new(NoSecrets), Places { helper: PathBuf::new(), data: data.clone(), obs: None }, Arc::new(|_: &str, _: Value| ()));
        let app = start();
        assert_eq!(app.add_picture(b"GIF89a").unwrap_err().code, "file");
        let made = app.add_picture(b"\x89PNG\r\n\x1a\nrest").unwrap();
        assert_eq!((made[0]["kind"].as_str(), made[0]["size"].as_u64()), (Some("image"), Some(12)));
        assert_eq!(std::fs::read_dir(data.join("pasted")).unwrap().count(), 1);
        start();
        assert!(!data.join("pasted").exists());
        let _ = std::fs::remove_dir_all(&data);
    }
}
