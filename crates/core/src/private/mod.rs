//! Private messages: between two people, and nobody else, the server's owner included. A
//! message is encrypted here for each PC that is to read it, the server keeps those copies until
//! they are picked up, and then has nothing. The conversations are on this PC alone (`vault`).
//!
//! The keys are those of Olm, by the vodozemac library: every message has a key of its own that
//! is thrown away after it, so one that gets out later opens none of the earlier ones.
pub mod files;
pub mod keys;
pub mod vault;

use crate::app::App;
use crate::{Error, Result, media, net};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use futures_util::StreamExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, oneshot};
use vault::{Dropped, Got, Mail, Parcel, Pc, Trust, Vault, is_uid};

/// How long a list of someone's PCs is good for. That one came or went the server says itself
/// as something is sent; not that one was vouched for.
const FRESH: Duration = Duration::from_secs(60);
const COPIES: usize = 10;

type Answer = std::result::Result<(), (String, String)>;

/// A file on its way, one way or the other.
struct Going { task: tokio::task::AbortHandle, stop: Arc<AtomicBool> }

impl Drop for Going {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}

/// One account's private messages, while there is a connection to its server or there was.
pub struct Post {
    server: String,
    me: u64,
    vault: Mutex<Vault>,
    /// What the server said of itself and this account.
    about: Mutex<Value>,
    /// This account's PCs, with the names only it is told.
    own: Mutex<Value>,
    people: Mutex<Value>,
    /// One message goes out at a time, so they arrive in order.
    sending: tokio::sync::Mutex<()>,
    taking: tokio::sync::Mutex<()>,
    /// A list that was asked for earlier isn't taken in after a later one.
    looking: tokio::sync::Mutex<()>,
    looked: Mutex<HashMap<u64, Instant>>,
    /// Who waits to hear what became of a message, by its id.
    waiting: Mutex<HashMap<String, oneshot::Sender<Answer>>>,
    /// The PCs that were told to begin again, and when.
    again: Mutex<HashMap<String, Instant>>,
    /// The files on their way, by the number of their message.
    going: Mutex<HashMap<i64, Going>>,
    /// One file goes at a time, and one comes.
    up: tokio::sync::Mutex<()>,
    down: tokio::sync::Mutex<()>,
    letting: tokio::sync::Mutex<()>,
    /// The connection is back, for what waits for it.
    back: Notify,
}

pub type Posts = Mutex<HashMap<String, Arc<Post>>>;

fn folder(data: &Path) -> PathBuf {
    data.join("private")
}

fn secret(server: &str) -> String {
    format!("private:{server}")
}

fn off() -> Error {
    Error::new("private", "Private messages aren't ready on this server yet. Try again in a moment.")
}

/// Says of a server that it was signed out of, until nothing of it is left.
const LEFT: &str = "left";

/// What is left of servers that were signed out of, where it was in use at the time. Only of
/// those: that a server isn't on the list may also mean that the list was lost, and these
/// conversations are nowhere else.
pub fn tidy(data: &Path) {
    for f in std::fs::read_dir(folder(data)).into_iter().flatten().flatten() {
        if let Some(server) = f.file_name().to_string_lossy().strip_suffix(&format!(".{LEFT}")) {
            forget(data, server);
        }
    }
}

/// Signed out for good: the conversations and their keys go from this PC.
pub fn forget(data: &Path, server: &str) {
    let mark = folder(data).join(format!("{server}.{LEFT}"));
    let mut left = false;
    for f in std::fs::read_dir(folder(data)).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(&format!("{server}-")) {
            left |= std::fs::remove_file(f.path()).is_err();
        }
    }
    let _ = if left { std::fs::write(mark, "") } else { std::fs::remove_file(mark) };
}

impl App {
    fn post(&self, server: &str) -> Result<Arc<Post>> {
        self.posts.lock().unwrap().get(server).cloned().ok_or_else(off)
    }

    pub(crate) fn drop_post(&self, server: &str, for_good: bool) {
        if let Some(post) = self.posts.lock().unwrap().remove(server) {
            // They go on from where they were once there is a connection again.
            post.going.lock().unwrap().clear();
            post.back.notify_waiters();
        }
        if for_good {
            forget(self.data(), server);
            self.servers().secrets().remove(&secret(server));
            self.tell("private", json!({"server": server, "is": "off", "gone": true}));
        }
    }

    pub(crate) fn open_vault(&self, server: &str, me: u64) -> Result<Vault> {
        let file = folder(self.data()).join(format!("{server}-{me}.db"));
        // Not being able to look is no reason to make another: that would take the place of this
        // one, and nobody could read what is there again.
        let key = match self.servers().secrets().get(&secret(server))?.and_then(|k| B64.decode(k).ok()).and_then(|k| <[u8; 32]>::try_from(k).ok()) {
            Some(key) => key,
            None => {
                // Without their key they can't be read again by anyone. Kept, should it turn up.
                if file.exists() {
                    let _ = std::fs::rename(&file, file.with_extension(format!("{}.lost", vault::now())));
                }
                let key: [u8; 32] = rand::random();
                self.servers().secrets().set(&secret(server), &B64.encode(key))?;
                key
            }
        };
        Vault::open(&file, &key, me)
    }

    /// Whether what the server said was all for this, and nothing for the interface.
    pub(crate) fn private_news(self: &Arc<Self>, server: &str, m: &Value) -> bool {
        match m["type"].as_str() {
            Some("hello") => {
                let (app, server, m) = (self.clone(), server.to_string(), m.clone());
                let on = m["me"]["features"].as_array().is_some_and(|f| f.iter().any(|f| f == "private"));
                let Some(me) = m["me"]["id"].as_u64().filter(|_| on) else {
                    self.drop_post(&server, false);
                    self.tell("private", json!({"server": server, "is": "off"}));
                    return false;
                };
                tokio::spawn(async move {
                    if let Err(e) = app.private_begin(&server, me, &m["people"]).await {
                        app.tell("private", json!({"server": server, "is": "failed", "error": e}));
                    }
                });
                false
            }
            Some("people") => {
                if let Ok(post) = self.post(server) && post.know(&m["people"]) {
                    self.tell("private", json!({"server": server, "is": "state"}));
                }
                false
            }
            Some("error") => {
                let waiting = m["nonce"].as_str().and_then(|id| self.post(server).ok()?.waiting.lock().unwrap().remove(id));
                let text = |k: &str| m[k].as_str().unwrap_or_default().to_string();
                match waiting {
                    Some(w) => w.send(Err((text("code"), text("text")))).is_ok(),
                    None => m["code"] == "private_device",
                }
            }
            Some("private_sent") => {
                if let Some(w) = m["id"].as_str().and_then(|id| self.post(server).ok()?.waiting.lock().unwrap().remove(id)) {
                    let _ = w.send(Ok(()));
                }
                true
            }
            Some(kind @ ("private" | "private_receipts" | "private_devices")) => {
                let Ok(post) = self.post(server) else { return true };
                let (app, kind, m) = (self.clone(), kind.to_string(), m.clone());
                tokio::spawn(async move {
                    let done = match kind.as_str() {
                        "private" => app.take_mail(&post, &m["mail"]).await,
                        "private_receipts" => app.take_receipts(&post, &m["receipts"]),
                        _ => app.look_at(&post, &[post.me], true).await.map(|_| app.tell("private", json!({"server": post.server, "is": "state"}))),
                    };
                    if let Err(e) = done && e.code == "private" {
                        app.tell("private", json!({"server": post.server, "is": "failed", "error": e}));
                    }
                });
                true
            }
            _ => false,
        }
    }

    async fn private_ask(&self, server: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let (api, token) = self.known(server)?;
        let result = api.private(&token, method, path, body.as_ref()).await;
        self.watched(server, &token, result)
    }

    /// Connected: this PC's keys go to the server, and what waited for it comes.
    async fn private_begin(self: &Arc<Self>, server: &str, me: u64, people: &Value) -> Result<()> {
        let about = self.private_ask(server, "GET", "/api/private", None).await?;
        let post = {
            let mut posts = self.posts.lock().unwrap();
            match posts.get(server) {
                Some(p) if p.me == me => p.clone(),
                _ => {
                    let vault = self.open_vault(server, me)?;
                    let _ = vault.tidy();
                    let post = Arc::new(Post {
                        server: server.into(), me, vault: Mutex::new(vault), about: Default::default(), own: Default::default(), people: Default::default(),
                        sending: Default::default(), taking: Default::default(), looking: Default::default(), looked: Default::default(),
                        waiting: Default::default(), again: Default::default(), going: Default::default(), up: Default::default(), down: Default::default(),
                        letting: Default::default(), back: Default::default(),
                    });
                    posts.insert(server.into(), post.clone());
                    post
                }
            }
        };
        let left = if about["device"].is_u64() { about["keys"].as_u64().unwrap_or(0) as usize } else { 0 };
        let mut public = post.vault.lock().unwrap().public(left)?;
        // This one takes files too.
        public["files"] = true.into();
        let about = self.private_ask(server, "PUT", "/api/private/device", Some(public)).await?;
        *post.about.lock().unwrap() = about;
        post.know(people);
        let mut all: Vec<u64> = post.vault.lock().unwrap().people()?.iter().filter_map(|p| p["user"].as_u64()).collect();
        all.insert(0, me);
        self.look_at(&post, &all, true).await?;
        let ed = post.vault.lock().unwrap().ed();
        self.say(server, json!({"type": "private_ready", "ed": ed}));
        self.tell("private", json!({"server": server, "is": "state"}));
        let unsent = post.vault.lock().unwrap().outbox()?;
        for id in unsent {
            self.send_soon(&post, id)?;
        }
        let wanted = post.vault.lock().unwrap().wanted()?;
        for n in wanted {
            self.carry_soon(&post, n, None);
        }
        post.back.notify_waiters();
        self.let_go(&post).await;
        Ok(())
    }

    fn send_soon(self: &Arc<Self>, post: &Arc<Post>, id: String) -> Result<()> {
        let file = post.vault.lock().unwrap().file_of(&id)?;
        match file {
            Some(n) => self.carry_soon(post, n, None),
            None => self.deliver_soon(post, id),
        }
        Ok(())
    }

    /// Brings the lists of these people's PCs up to date.
    async fn look_at(&self, post: &Post, who: &[u64], now: bool) -> Result<()> {
        let _one = post.looking.lock().await;
        let old: Vec<u64> = {
            let looked = post.looked.lock().unwrap();
            who.iter().copied().filter(|u| now || looked.get(u).is_none_or(|t| t.elapsed() > FRESH)).collect()
        };
        for some in old.chunks(50) {
            let answer = self.private_ask(&post.server, "POST", "/api/private/devices", Some(json!({"people": some}))).await?;
            let mut changed = false;
            for user in some {
                let list = &answer["people"][user.to_string()];
                if !list.is_array() {
                    continue;
                }
                changed |= post.vault.lock().unwrap().sync(*user, list)?;
                post.looked.lock().unwrap().insert(*user, Instant::now());
                if *user == post.me {
                    *post.own.lock().unwrap() = list.clone();
                }
            }
            if changed {
                self.tell("private", json!({"server": post.server, "is": "pcs", "users": some}));
            }
        }
        Ok(())
    }

    /// Sees to it that there is a session with each of these PCs, as far as that can be.
    async fn begin_with(&self, post: &Post, pcs: &[Pc], anew: bool) -> Result<()> {
        let missing: Vec<&Pc> = {
            let vault = post.vault.lock().unwrap();
            pcs.iter().filter(|p| anew || !vault.has_session(p).unwrap_or(false)).collect()
        };
        for some in missing.chunks(50) {
            let answer = self.private_ask(&post.server, "POST", "/api/private/claim", Some(json!({"devices": some.iter().map(|p| p.id).collect::<Vec<_>>()}))).await?;
            for pc in some {
                // One without a good key gets nothing; the others do.
                let _ = post.vault.lock().unwrap().begin(pc, &answer["keys"][pc.id.to_string()]);
            }
        }
        Ok(())
    }

    fn deliver_soon(self: &Arc<Self>, post: &Arc<Post>, id: String) {
        let (app, post) = (self.clone(), post.clone());
        tokio::spawn(async move {
            let _turn = post.sending.lock().await;
            let Ok(Some(with)) = post.vault.lock().unwrap().unsent(&id) else { return };
            let (state, why) = match app.deliver(&post, with, &id, None).await {
                Ok(()) => ("sent", None),
                // It goes by itself once the server can be reached.
                Err(e) if matches!(e.code, "offline" | "signed_out") => return,
                Err(e) => ("failed", Some(e.text)),
            };
            let _ = post.vault.lock().unwrap().set_state(&id, state, why.as_deref());
            app.tell("private", json!({"server": post.server, "is": "changed", "user": with}));
        });
    }

    /// Whether there is a PC of theirs that this may go to.
    fn has_somewhere(vault: &Vault, with: u64) -> Result<Vec<Pc>> {
        let theirs = vault.pcs(with)?;
        if theirs.iter().all(|p| p.gone) {
            return Err(Error::new("private_none", "They need a newer version of Hearth before they can get private messages."));
        }
        if !theirs.iter().any(|p| !p.gone && p.trust.is_good()) {
            return Err(Error::new("private_new_pc", "Not sent: decide about their new PC first."));
        }
        Ok(theirs)
    }

    /// `file` is what the server calls the one that goes with it.
    async fn deliver(&self, post: &Post, with: u64, id: &str, file: Option<&str>) -> Result<()> {
        let mut now = false;
        for _ in 0..5 {
            self.look_at(post, &[with, post.me], now).await?;
            let (targets, seen) = {
                let vault = post.vault.lock().unwrap();
                let (theirs, own, mine) = (App::has_somewhere(&vault, with)?, vault.pcs(post.me)?, vault.ed());
                let seen: Vec<u64> = theirs.iter().chain(&own).filter(|p| !p.gone && p.ed != mine).map(|p| p.id).collect();
                (vault.targets(with)?, seen)
            };
            self.begin_with(post, &targets, false).await?;
            if !targets.iter().any(|p| p.user == with && post.vault.lock().unwrap().has_session(p).unwrap_or(false)) {
                return Err(Error::new("private", "Not sent: the keys the server has for them aren't good."));
            }
            let copies = post.vault.lock().unwrap().copies(id, &targets)?;
            if self.send_copies(post, with, id, &seen, &copies, file).await? {
                return Ok(());
            }
            now = true;
        }
        Err(Error::new("private", "Not sent: their PCs keep changing. Try again in a moment."))
    }

    /// False when the PCs have to be looked at again first, which aren't what they were.
    async fn send_copies(&self, post: &Post, with: u64, id: &str, seen: &[u64], copies: &[Value], file: Option<&str>) -> Result<bool> {
        let mut parts = copies.chunks(COPIES);
        let mut waits = 0;
        let mut next = parts.next();
        while let Some(some) = next {
            let mut message = json!({"type": "private_send", "id": id, "to": with, "seen": seen, "copies": some});
            if let Some(file) = file {
                message["file"] = file.into();
                message["more"] = (parts.len() > 0).into();
            }
            let (tell, told) = oneshot::channel();
            post.waiting.lock().unwrap().insert(id.into(), tell);
            let went = self.say(&post.server, message);
            let answer = if went { tokio::time::timeout(Duration::from_secs(15), told).await.ok().and_then(|a| a.ok()) } else { None };
            post.waiting.lock().unwrap().remove(id);
            match answer {
                Some(Ok(())) => next = parts.next(),
                Some(Err((code, text))) => return match code.as_str() {
                    "private_devices" => Ok(false),
                    // A lot was written at once. It goes a little later.
                    "fast" if waits < 60 => {
                        waits += 1;
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                    "private_device" => Err(Error::new("offline", text)),
                    "private_file" => Err(Error::new("private_file", text)),
                    _ => Err(Error::new("private_no", text)),
                },
                None => return Err(Error::new("offline", "The server can't be reached.")),
            }
        }
        Ok(true)
    }

    async fn take_mail(self: &Arc<Self>, post: &Arc<Post>, mail: &Value) -> Result<()> {
        let _turn = post.taking.lock().await;
        let mail: Vec<Mail> = mail.as_array().into_iter().flatten().filter_map(|m| serde_json::from_value(m.clone()).ok()).collect();
        let unknown: HashSet<u64> = {
            let vault = post.vault.lock().unwrap();
            mail.iter().filter(|m| !vault.pcs(m.user).is_ok_and(|p| p.iter().any(|p| p.id == m.device && !p.gone))).map(|m| m.user).collect()
        };
        // Without the lists nothing is opened, and nothing given up: it comes again.
        self.look_at(post, &unknown.into_iter().collect::<Vec<_>>(), true).await?;
        let blocked: Vec<u64> = post.about.lock().unwrap()["blocked"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        let (mut got, mut news, mut bad, mut files) = (Vec::new(), Vec::new(), HashMap::new(), Vec::new());
        let mut failed = None;
        for m in &mail {
            let one = {
                let mut vault = post.vault.lock().unwrap();
                vault.open_mail(m).and_then(|got| Ok((got, vault.came(m, blocked.contains(&m.user))?)))
            };
            let one = one.map(|(got, file)| {
                files.extend(file);
                got
            });
            match one {
                Ok(Got::Message { with, n, mine }) => news.push((with, n, mine)),
                Ok(Got::Nothing) => {}
                Ok(Got::Broken { user, pc }) => {
                    news.push((user, 0, false));
                    if let Some(pc) = pc {
                        bad.insert(pc.ed.clone(), pc);
                    }
                }
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
            got.push(m.n);
        }
        // Only now, with all of it on the disk, may the server let go of it.
        if !got.is_empty() {
            self.say(&post.server, json!({"type": "private_got", "mail": got}));
        }
        if !news.is_empty() {
            post.name_all();
        }
        for (with, n, mine) in news {
            let vault = post.vault.lock().unwrap();
            let text = if n > 0 && !mine { vault.text(n).unwrap_or_default() } else { String::new() };
            let quiet = mine || vault.muted(with).unwrap_or(false);
            drop(vault);
            self.tell("private", json!({"server": post.server, "is": "message", "user": with, "mine": mine, "quiet": quiet, "text": text}));
        }
        for n in files {
            self.carry_soon(post, n, None);
        }
        for pc in bad.into_values() {
            self.start_again(post, &pc).await;
        }
        self.let_go(post).await;
        failed.map_or(Ok(()), Err)
    }

    /// Something from this PC couldn't be opened, so it is sent a new beginning. Not over and over.
    async fn start_again(&self, post: &Post, pc: &Pc) {
        {
            let mut again = post.again.lock().unwrap();
            if pc.gone || again.get(&pc.ed).is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
                return;
            }
            again.insert(pc.ed.clone(), Instant::now());
        }
        let _turn = post.sending.lock().await;
        if self.begin_with(post, std::slice::from_ref(pc), true).await.is_err() || pc.user == post.me {
            return;
        }
        let id = format!("{:032x}", rand::random::<u128>());
        let made = {
            let mut vault = post.vault.lock().unwrap();
            let seen: Vec<u64> = [pc.user, post.me].iter().flat_map(|u| vault.pcs(*u).unwrap_or_default()).filter(|p| !p.gone && p.ed != vault.ed()).map(|p| p.id).collect();
            vault.again(pc, &id).ok().flatten().map(|copy| (seen, copy))
        };
        if let Some((seen, copy)) = made {
            let _ = self.send_copies(post, pc.user, &id, &seen, &[copy], None).await;
        }
    }

    fn take_receipts(&self, post: &Post, receipts: &Value) -> Result<()> {
        let mut told = Vec::new();
        for r in receipts.as_array().into_iter().flatten() {
            let (Some(n), Some(id), Some(pc)) = (r["n"].as_u64(), r["id"].as_str(), r["device"].as_u64()) else { continue };
            post.vault.lock().unwrap().receipt(id, pc, r["is"] == "taken")?;
            told.push(n);
        }
        self.say(&post.server, json!({"type": "private_told", "receipts": told}));
        self.tell("private", json!({"server": post.server, "is": "changed"}));
        Ok(())
    }

    // -- files -------------------------------------------------------------------------------------

    /// Has a file sent or downloaded, unless it is on its way already. `chosen` is where one is that
    /// isn't encrypted yet.
    fn carry_soon(self: &Arc<Self>, post: &Arc<Post>, n: i64, chosen: Option<PathBuf>) {
        let mut going = post.going.lock().unwrap();
        if going.contains_key(&n) {
            return;
        }
        let (app, its, stop) = (Arc::downgrade(self), post.clone(), Arc::new(AtomicBool::new(false)));
        let (counts, stops) = (Arc::new(AtomicU64::new(0)), stop.clone());
        let task = tokio::spawn(async move {
            let mut tries = 0;
            loop {
                let before = counts.load(Ordering::Relaxed);
                let Some(now) = app.upgrade() else { return };
                if now.carry(&its, n, chosen.as_deref(), &counts, &stops).await {
                    break;
                }
                // It goes on by itself once the server can be reached, from where it was.
                drop(now);
                tries = if counts.load(Ordering::Relaxed) > before { 1 } else { tries + 1 };
                let _ = tokio::time::timeout(Duration::from_secs(1 << tries.min(6)), its.back.notified()).await;
            }
            let Some(app) = app.upgrade() else { return };
            its.going.lock().unwrap().remove(&n);
            app.tell("private", json!({"server": its.server, "is": "changed"}));
        });
        going.insert(n, Going { task: task.abort_handle(), stop });
    }

    /// False when it should be tried again later.
    async fn carry(self: &Arc<Self>, post: &Arc<Post>, n: i64, chosen: Option<&Path>, have: &Arc<AtomicU64>, stop: &Arc<AtomicBool>) -> bool {
        let Ok(Some(p)) = post.vault.lock().unwrap().file(n) else { return true };
        let result = if p.own { self.send_file(post, &p, chosen, have, stop).await } else { self.fetch_file(post, &p, have).await };
        let Err(e) = result else { return true };
        // An administrator changed the limits since.
        if matches!(e.code, "private_no_files" | "private_large") && let Ok(about) = self.private_ask(&post.server, "GET", "/api/private", None).await {
            *post.about.lock().unwrap() = about;
        }
        let mut vault = post.vault.lock().unwrap();
        let _ = match e.code {
            "offline" | "wait" => return false,
            "signed_out" | "old_app" | "old_server" => Ok(()),
            _ if p.own => vault.set_state(&p.uid, "failed", Some(&e.text)),
            "gone" => vault.file_is(n, "gone", None),
            "damaged" => vault.file_is(n, "bad", None),
            _ => vault.file_is(n, "ask", Some(&e.text)),
        };
        true
    }

    /// How far a file is, now and then.
    fn count(self: &Arc<Self>, post: &Arc<Post>, p: &Parcel, have: &Arc<AtomicU64>, from: u64) -> impl Fn(u64) + Send + Sync + 'static {
        have.store(from, Ordering::Relaxed);
        let (app, server, n, size) = (Arc::downgrade(self), post.server.clone(), p.n, p.lock.as_ref().map_or(0, |l| l.sealed));
        let (have, last) = (have.clone(), Mutex::new(Instant::now() - Duration::from_secs(1)));
        move |more| {
            let now = have.fetch_add(more, Ordering::Relaxed) + more;
            let mut last = last.lock().unwrap();
            if last.elapsed() >= Duration::from_millis(200) && let Some(app) = app.upgrade() {
                *last = Instant::now();
                app.tell("private", json!({"server": server, "is": "file", "n": n, "part": now as f64 / size.max(1) as f64}));
            }
        }
    }

    async fn send_file(self: &Arc<Self>, post: &Arc<Post>, p: &Parcel, chosen: Option<&Path>, have: &Arc<AtomicU64>, stop: &Arc<AtomicBool>) -> Result<()> {
        // Before anything is uploaded for nobody.
        self.look_at(post, &[p.with, post.me], false).await?;
        App::has_somewhere(&post.vault.lock().unwrap(), p.with)?;
        if p.lock.is_none() {
            let Some(chosen) = chosen else { return Err(Error::new("file", "Not sent: Hearth was closed before this file was ready. Choose it again.")) };
            let (from, to, size, most, stop) = (chosen.to_path_buf(), p.place.clone(), p.size, post.most().0, stop.clone());
            let (lock, kind) = on_disk(move || {
                let lock = files::lock(&from, size, most, &to, &stop)?;
                let kind = files::kind(&lock.read(&to, 0, size.min(files::START))?);
                Ok((lock, kind))
            }).await?;
            post.vault.lock().unwrap().file_locked(p.n, &lock, kind)?;
            if self.was_pasted(chosen) {
                let _ = std::fs::remove_file(chosen);
            }
            self.tell("private", json!({"server": post.server, "is": "changed", "user": p.with}));
        }
        for _ in 0..3 {
            let up = {
                let _turn = post.up.lock().await;
                self.upload_file(post, p.n, have).await?
            };
            let _turn = post.sending.lock().await;
            match self.deliver(post, p.with, &p.uid, Some(&up)).await {
                // It waited here too long, or was sent once and expired.
                Err(e) if e.code == "private_file" => post.vault.lock().unwrap().file_up(p.n, "")?,
                Err(e) => return Err(e),
                Ok(()) => return post.vault.lock().unwrap().set_state(&p.uid, "sent", None),
            }
        }
        Err(Error::new("private_no", "The server didn't keep the file. Try again."))
    }

    /// Sees to it that the server has all of it, and says what it calls it.
    async fn upload_file(self: &Arc<Self>, post: &Arc<Post>, n: i64, have: &Arc<AtomicU64>) -> Result<String> {
        let odd = || Error::new("server", "The server answered with something the app doesn't understand.");
        let p = post.vault.lock().unwrap().file(n)?;
        let Some((p, lock)) = p.and_then(|p| Some((p.lock.clone()?, p))).map(|(l, p)| (p, l)) else { return Err(Error::new("file", "That file isn't on this PC any more.")) };
        if p.is == "up" {
            return Ok(p.up);
        }
        if !p.place.is_file() {
            return Err(Error::new("file", "That file isn't on this PC any more."));
        }
        let (mut up, mut there) = (p.up.clone(), 0);
        if !up.is_empty() {
            match self.private_ask(&post.server, "GET", &format!("/api/private/files/{up}"), None).await.map_err(settled) {
                Ok(v) => there = v["received"].as_u64().ok_or_else(odd)?,
                Err(e) if e.code == "gone" => up.clear(),
                Err(e) => return Err(e),
            }
        }
        if up.is_empty() {
            let begun = self.private_ask(&post.server, "POST", "/api/private/files", Some(json!({"to": p.with, "size": lock.sealed}))).await.map_err(settled)?;
            up = begun["id"].as_str().filter(|id| is_uid(id)).ok_or_else(odd)?.into();
            post.vault.lock().unwrap().file_up(n, &up)?;
        }
        let part = post.most().1;
        while there < lock.sealed {
            let (place, from) = (p.place.clone(), there);
            let bytes = on_disk(move || {
                use std::io::{Read, Seek};
                let mut file = std::fs::File::open(place).map_err(files::disk)?;
                let mut bytes = Vec::new();
                file.seek(std::io::SeekFrom::Start(from)).and_then(|_| file.take(part).read_to_end(&mut bytes)).map_err(files::disk)?;
                Ok(bytes)
            }).await?;
            let (api, token) = self.known(&post.server)?;
            let result = api.put_part(&token, &up, from, bytes, self.count(post, &p, have, from)).await;
            let now = match self.watched(&post.server, &token, result).map_err(settled) {
                Ok(v) => v["received"].as_u64(),
                Err(e) if e.code == "offset" => e.detail.and_then(|d| d["received"].as_u64()).filter(|r| *r != from),
                // Given up on by the server meanwhile. The next try begins anew.
                Err(e) if e.code == "gone" => return Err(Error::new("wait", e.text)),
                Err(e) => return Err(e),
            };
            there = now.filter(|now| *now <= lock.sealed && *now != from).ok_or_else(odd)?;
        }
        have.store(there, Ordering::Relaxed);
        post.vault.lock().unwrap().file_is(n, "up", None)?;
        Ok(up)
    }

    async fn fetch_file(self: &Arc<Self>, post: &Arc<Post>, p: &Parcel, have: &Arc<AtomicU64>) -> Result<()> {
        let _turn = post.down.lock().await;
        let damaged = || Error::new("damaged", "This file was damaged on its way.");
        let (Some(lock), true) = (p.lock.clone(), is_uid(&p.up)) else { return Err(damaged()) };
        // Once more from the start, should what came not be what was sent.
        for _ in 0..2 {
            let mut file = tokio::fs::OpenOptions::new().append(true).create(true).open(p.part()).await.map_err(files::disk)?;
            let mut there = file.metadata().await.map_err(files::disk)?.len();
            let count = self.count(post, p, have, there);
            let result = async {
                while there < lock.sealed {
                    let (api, token) = self.known(&post.server)?;
                    let (response, size) = self.watched(&post.server, &token, api.get_part(&token, &p.up, there).await).map_err(settled)?;
                    if size != Some(lock.sealed) {
                        return Err(damaged());
                    }
                    let (mut parts, before) = (response.bytes_stream(), there);
                    while let Some(some) = parts.next().await {
                        let some = some.map_err(net::failed)?;
                        there += some.len() as u64;
                        if there > lock.sealed {
                            return Err(damaged());
                        }
                        file.write_all(&some).await.map_err(files::disk)?;
                        count(some.len() as u64);
                    }
                    if there == before {
                        return Err(Error::new("offline", "The download was cut off."));
                    }
                }
                Ok(())
            }.await;
            // What is written has to be counted right to go on after it.
            file.flush().await.map_err(files::disk)?;
            file.sync_all().await.map_err(files::disk)?;
            drop(file);
            let (part, place, size) = (p.part(), p.place.clone(), p.size);
            let kind = match result {
                Err(e) if e.code != "damaged" => return Err(e),
                Err(_) => None,
                Ok(()) => {
                    let lock = lock.clone();
                    on_disk(move || {
                        if !lock.fits(&part)? {
                            return Ok(None);
                        }
                        let Ok(start) = lock.read(&part, 0, size.min(files::START)) else { return Ok(None) };
                        std::fs::rename(&part, &place).map_err(files::disk)?;
                        Ok(Some(files::kind(&start)))
                    }).await?
                }
            };
            if let Some(kind) = kind {
                post.vault.lock().unwrap().file_here(p.n, kind)?;
                self.let_go(post).await;
                return Ok(());
            }
            let _ = std::fs::remove_file(p.part());
        }
        Err(damaged())
    }

    /// Tells the server of the files this PC is done with. What it can't be told now it is later.
    async fn let_go(&self, post: &Post) {
        let _turn = post.letting.lock().await;
        let all = post.vault.lock().unwrap().let_go().unwrap_or_default();
        for up in all {
            match self.private_ask(&post.server, "POST", &format!("/api/private/files/{up}/got"), Some(json!({}))).await {
                Ok(_) => {}
                Err(e) if e.code == "gone" => {}
                Err(_) => return,
            }
            let _ = post.vault.lock().unwrap().told(&up);
        }
    }

    /// Messages with files were deleted, and these were theirs.
    fn clear(self: &Arc<Self>, post: &Arc<Post>, gone: Vec<Dropped>) {
        if gone.is_empty() {
            return;
        }
        let (app, post) = (self.clone(), post.clone());
        for d in &gone {
            post.going.lock().unwrap().remove(&d.n);
            d.clear();
        }
        tokio::spawn(async move {
            app.let_go(&post).await;
            for d in gone.iter().filter(|d| d.own && !d.up.is_empty()) {
                // Only one that wasn't sent yet can be taken back. The server knows which are.
                let _ = app.private_ask(&post.server, "DELETE", &format!("/api/private/files/{}", d.up), None).await;
            }
            // One that was just being written couldn't be deleted.
            tokio::time::sleep(Duration::from_secs(1)).await;
            gone.iter().for_each(Dropped::clear);
        });
    }

    /// A picture or video of a private message, for the interface: "<server>/<message>".
    pub(crate) async fn private_media(&self, place: &str, range: Option<&str>) -> Result<media::Media> {
        let gone = || Error::new("gone", "That file isn't on this PC any more.");
        let (server, n) = place.split('?').next().unwrap_or_default().split_once('/').ok_or_else(gone)?;
        let p = self.post(server)?.vault.lock().unwrap().file(n.parse().map_err(|_| gone())?)?.ok_or_else(gone)?;
        let (Some(lock), Some(kind), range) = (p.lock, p.kind, range.map(String::from)) else { return Err(gone()) };
        on_disk(move || media::opened(&kind, p.size, range.as_deref(), |from, to| lock.read(&p.place, from, to))).await
    }

    // -- what the interface asks -------------------------------------------------------------------

    pub(crate) async fn private_call(self: &Arc<Self>, what: &str, a: Value) -> Result<Value> {
        let post = self.post(a["server"].as_str().unwrap_or_default())?;
        let odd = || Error::new("args", "The app asked itself for something odd.");
        let user = a["user"].as_u64().ok_or_else(odd);
        let ed = a["ed"].as_str();
        let vault = || post.vault.lock().unwrap();
        let file = || vault().file(a["n"].as_i64().ok_or_else(odd)?)?.ok_or_else(|| Error::new("gone", "That file isn't there any more."));
        match what {
            "state" => post.state(),
            "messages" => {
                let mut found = vault().messages(user?, a["before"].as_i64())?;
                let going = post.going.lock().unwrap();
                for m in found["messages"].as_array_mut().into_iter().flatten().filter(|m| m["file"].is_object()) {
                    m["file"]["going"] = m["n"].as_i64().is_some_and(|n| going.contains_key(&n)).into();
                }
                Ok(found)
            }
            // About one person, as the server has it now, or else as it was last.
            "person" => {
                let user = user?;
                let _ = self.look_at(&post, &[user, post.me], false).await;
                post.person(user)
            }
            "send" => {
                let (user, text) = (user?, a["text"].as_str().unwrap_or_default().trim().to_string());
                let most = post.about.lock().unwrap()["max_text"].as_u64().unwrap_or(4000) as usize;
                if text.is_empty() || text.chars().count() > most {
                    return Err(Error::new("private", format!("A message has to be 1 to {most} characters long.")));
                }
                if user == post.me {
                    return Err(odd());
                }
                let id = vault().write(user, &text)?;
                post.name_all();
                vault().read(user)?;
                self.deliver_soon(&post, id.clone());
                Ok(id.into())
            }
            "retry" => {
                let id = a["id"].as_str().ok_or_else(odd)?;
                vault().set_state(id, "sending", None)?;
                self.send_soon(&post, id.into())?;
                Ok(Value::Null)
            }
            // One of the files someone chose, by its number.
            "file_send" => {
                let (user, path) = (user?, self.file(a["file"].as_u64().ok_or_else(odd)?)?);
                if user == post.me {
                    return Err(odd());
                }
                let size = std::fs::metadata(&path).ok().filter(|m| m.is_file()).ok_or_else(|| Error::new("file", "That file can't be read. It may have been moved."))?.len();
                let (most, _) = post.most();
                if most == 0 {
                    return Err(Error::new("private_no_files", "This server takes no files in private messages."));
                }
                if size == 0 {
                    return Err(Error::new("file", "That file is empty."));
                }
                if size > most {
                    return Err(Error::new("private_large", format!("That file is too large. This server takes up to {} MB in a private message.", most / 1_048_576)));
                }
                let name = if self.was_pasted(&path) { "Picture.png".into() } else { path.file_name().unwrap_or_default().to_string_lossy() };
                let (id, n) = vault().write_file(user, &name, size)?;
                post.name_all();
                vault().read(user)?;
                self.carry_soon(&post, n, Some(path));
                Ok(id.into())
            }
            "file_get" => {
                let p = file()?;
                if !p.own && ["ask", "bad"].contains(&p.is.as_str()) {
                    vault().file_is(p.n, "wanted", None)?;
                    self.carry_soon(&post, p.n, None);
                }
                Ok(Value::Null)
            }
            "file_stop" => {
                let p = file()?;
                if p.own {
                    let gone = vault().take_back(p.n)?;
                    self.clear(&post, gone);
                } else if p.is == "wanted" {
                    post.going.lock().unwrap().remove(&p.n);
                    vault().file_is(p.n, "ask", None)?;
                }
                Ok(Value::Null)
            }
            "file_remove" => {
                let gone = vault().remove_file(a["n"].as_i64().ok_or_else(odd)?)?;
                self.clear(&post, gone);
                Ok(Value::Null)
            }
            "file_save" => {
                let p = file()?;
                let Some(lock) = p.lock.filter(|_| p.place.is_file()) else { return Err(Error::new("gone", "That file isn't on this PC any more.")) };
                Ok(self.save_copy(p.name.clone(), move |folder| files::save(&lock, &p.place, &p.name, p.size, folder)).into())
            }
            "drop" => {
                let gone = vault().delete_one(a["id"].as_str().ok_or_else(odd)?)?;
                self.clear(&post, gone);
                Ok(Value::Null)
            }
            "read" => vault().read(user?).map(Value::from),
            "mute" => vault().mute(user?, a["on"] == true).map(|()| Value::Null),
            "delete" => {
                let gone = vault().delete(user?)?;
                self.clear(&post, gone);
                Ok(Value::Null)
            }
            "code" => {
                let user = user?;
                let _ = self.look_at(&post, &[user, post.me], true).await;
                Ok(json!(vault().code(user, ed)?))
            }
            "match" => {
                let code: Vec<String> = serde_json::from_value(a["code"].clone()).map_err(|_| odd())?;
                vault().verified(user?, ed, &code).map(|()| Value::Null)
            }
            "leave_out" => vault().set_trust(user?, ed.ok_or_else(odd)?, Trust::LeftOut).map(|()| Value::Null),
            "look" => self.look_at(&post, &[post.me], true).await.map(|()| Value::Null),
            "approve" => {
                let ed = ed.ok_or_else(odd)?;
                let (device, sig) = vault().word_for(ed)?;
                self.private_ask(&post.server, "POST", "/api/private/approve", Some(json!({"device": device, "sig": sig}))).await?;
                vault().set_trust(post.me, ed, Trust::Verified)?;
                self.look_at(&post, &[post.me], true).await.map(|()| Value::Null)
            }
            "remove" => {
                let ed = ed.ok_or_else(odd)?;
                let (all, mine) = { let v = vault(); (v.pcs(post.me)?, v.ed()) };
                let pc = all.into_iter().find(|p| p.ed == ed && !p.gone && p.ed != mine);
                let pc = pc.ok_or_else(|| Error::new("private", "That PC is already gone."))?;
                self.private_ask(&post.server, "DELETE", &format!("/api/private/device/{}", pc.id), None).await?;
                self.look_at(&post, &[post.me], true).await.map(|()| Value::Null)
            }
            "who" => {
                let known: Vec<u64> = vault().people()?.iter().filter_map(|p| p["user"].as_u64()).collect();
                let about = self.private_ask(&post.server, "PUT", "/api/private/who", Some(json!({"who": a["who"], "known": known}))).await?;
                *post.about.lock().unwrap() = about;
                post.state()
            }
            "block" => {
                let about = self.private_ask(&post.server, "PUT", "/api/private/block", Some(json!({"user": user?, "on": a["on"] == true}))).await?;
                *post.about.lock().unwrap() = about;
                post.state()
            }
            // Who can get private messages by now.
            "about" => {
                let about = self.private_ask(&post.server, "GET", "/api/private", None).await?;
                *post.about.lock().unwrap() = about;
                post.state()
            }
            _ => Err(odd()),
        }
    }
}

/// Work with files, away from what mustn't wait for a disk.
async fn on_disk<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| Err(Error::new("disk", "The file could not be read or saved on this PC.")))
}

/// What the server said about a file, by its own code for it: a "wait" that is a limit won't be
/// over in a moment, and isn't tried over and over.
fn settled(e: Error) -> Error {
    let code = match e.detail.as_ref().and_then(|d| d["code"].as_str()) {
        Some("private_file") => "gone",
        Some("private_device") => "offline",
        Some("offset") => "offset",
        Some(_) => "private_no",
        None => e.code,
    };
    Error { code, ..e }
}

impl Post {
    /// The largest file the server takes, or 0 where it takes none or knows of none, and the
    /// largest part of one.
    fn most(&self) -> (u64, u64) {
        let about = self.about.lock().unwrap();
        (about["files"]["max"].as_u64().unwrap_or(0), about["files"]["part"].as_u64().unwrap_or(8 * 1024 * 1024).clamp(64 * 1024, 64 * 1024 * 1024))
    }

    /// The server's list of everyone, for the names in the conversations.
    fn know(&self, people: &Value) -> bool {
        *self.people.lock().unwrap() = people.clone();
        self.name_all()
    }

    fn name_all(&self) -> bool {
        let people = self.people.lock().unwrap();
        people.as_array().is_some_and(|p| self.vault.lock().unwrap().named(p).unwrap_or(false))
    }

    /// Everything but what was said: for the list, its badges and the settings.
    fn state(&self) -> Result<Value> {
        let vault = self.vault.lock().unwrap();
        let mine = vault.ed();
        let trust = vault.pcs(self.me)?;
        let says = trust.iter().find(|p| p.ed == mine).map(|p| p.says.clone()).unwrap_or_default();
        let own: Vec<Value> = self.own.lock().unwrap().as_array().into_iter().flatten().filter_map(|l| {
            let pc = trust.iter().find(|p| l["ed"] == p.ed.as_str() && !p.gone)?;
            let here = pc.ed == mine;
            Some(json!({"ed": pc.ed, "name": l["name"], "seen_at": l["seen_at"], "here": here, "trust": pc.trust.name(),
                        // Whether that one let this one in as well.
                        "back": here || says.contains(&pc.ed), "code": if here { vec![] } else { vault.own_code(&pc.ed) }}))
        }).collect();
        let mut out = self.about.lock().unwrap().clone();
        out["me"] = self.me.into();
        out["pcs"] = own.into();
        out["people"] = vault.people()?.into();
        Ok(out)
    }

    fn person(&self, user: u64) -> Result<Value> {
        let vault = self.vault.lock().unwrap();
        let pcs: Vec<Pc> = vault.pcs(user)?.into_iter().filter(|p| !p.gone).collect();
        let of = |t: Trust| pcs.iter().filter(|p| p.trust == t).map(|p| json!({"ed": p.ed, "at": p.at})).collect::<Vec<_>>();
        Ok(json!({"trust": vault.trust(user)?, "pcs": pcs.iter().filter(|p| p.trust.is_good()).count(), "new": of(Trust::New), "left_out": of(Trust::LeftOut), "waiting": vault.waiting(user)?}))
    }
}
