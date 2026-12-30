//! Private messages: between two people, and nobody else, the server's owner included. A
//! message is encrypted here for each PC that is to read it, the server keeps those copies until
//! they are picked up, and then has nothing. The conversations are on this PC alone (`vault`).
//!
//! The keys are those of Olm, by the vodozemac library: every message has a key of its own that
//! is thrown away after it, so one that gets out later opens none of the earlier ones.
pub mod keys;
pub mod vault;

use crate::app::App;
use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use vault::{Got, Mail, Pc, Trust, Vault};

/// How long a list of someone's PCs is good for. That one came or went the server says itself
/// as something is sent; not that one was vouched for.
const FRESH: Duration = Duration::from_secs(60);
const COPIES: usize = 10;

type Answer = std::result::Result<(), (String, String)>;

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
        self.posts.lock().unwrap().remove(server);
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
                    let post = Arc::new(Post {
                        server: server.into(), me, vault: Mutex::new(self.open_vault(server, me)?), about: Default::default(), own: Default::default(), people: Default::default(),
                        sending: Default::default(), taking: Default::default(), looking: Default::default(), looked: Default::default(),
                        waiting: Default::default(), again: Default::default(),
                    });
                    posts.insert(server.into(), post.clone());
                    post
                }
            }
        };
        let left = if about["device"].is_u64() { about["keys"].as_u64().unwrap_or(0) as usize } else { 0 };
        let public = post.vault.lock().unwrap().public(left)?;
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
            self.deliver_soon(&post, id);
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
            let (state, why) = match app.deliver(&post, with, &id).await {
                Ok(()) => ("sent", None),
                // It goes by itself once the server can be reached.
                Err(e) if matches!(e.code, "offline" | "signed_out") => return,
                Err(e) => ("failed", Some(e.text)),
            };
            let _ = post.vault.lock().unwrap().set_state(&id, state, why.as_deref());
            app.tell("private", json!({"server": post.server, "is": "changed", "user": with}));
        });
    }

    async fn deliver(&self, post: &Post, with: u64, id: &str) -> Result<()> {
        let mut now = false;
        for _ in 0..5 {
            self.look_at(post, &[with, post.me], now).await?;
            let (targets, seen) = {
                let vault = post.vault.lock().unwrap();
                let (theirs, own, mine) = (vault.pcs(with)?, vault.pcs(post.me)?, vault.ed());
                if theirs.iter().all(|p| p.gone) {
                    return Err(Error::new("private_none", "They need a newer version of Hearth before they can get private messages."));
                }
                if !theirs.iter().any(|p| !p.gone && p.trust.is_good()) {
                    return Err(Error::new("private_new_pc", "Not sent: decide about their new PC first."));
                }
                let seen: Vec<u64> = theirs.iter().chain(&own).filter(|p| !p.gone && p.ed != mine).map(|p| p.id).collect();
                (vault.targets(with)?, seen)
            };
            self.begin_with(post, &targets, false).await?;
            if !targets.iter().any(|p| p.user == with && post.vault.lock().unwrap().has_session(p).unwrap_or(false)) {
                return Err(Error::new("private", "Not sent: the keys the server has for them aren't good."));
            }
            let copies = post.vault.lock().unwrap().copies(id, &targets)?;
            if self.send_copies(post, with, id, &seen, &copies).await? {
                return Ok(());
            }
            now = true;
        }
        Err(Error::new("private", "Not sent: their PCs keep changing. Try again in a moment."))
    }

    /// False when the PCs have to be looked at again first, which aren't what they were.
    async fn send_copies(&self, post: &Post, with: u64, id: &str, seen: &[u64], copies: &[Value]) -> Result<bool> {
        let mut parts = copies.chunks(COPIES).peekable();
        let mut waits = 0;
        while let Some(some) = parts.peek() {
            let (tell, told) = oneshot::channel();
            post.waiting.lock().unwrap().insert(id.into(), tell);
            let went = self.say(&post.server, json!({"type": "private_send", "id": id, "to": with, "seen": seen, "copies": some}));
            let answer = if went { tokio::time::timeout(Duration::from_secs(15), told).await.ok().and_then(|a| a.ok()) } else { None };
            post.waiting.lock().unwrap().remove(id);
            match answer {
                Some(Ok(())) => {
                    parts.next();
                }
                Some(Err((code, text))) => return match code.as_str() {
                    "private_devices" => Ok(false),
                    // A lot was written at once. It goes a little later.
                    "fast" if waits < 60 => {
                        waits += 1;
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                    "private_device" => Err(Error::new("offline", text)),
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
        let (mut got, mut news, mut bad) = (Vec::new(), Vec::new(), HashMap::new());
        let mut failed = None;
        for m in &mail {
            let one = post.vault.lock().unwrap().open_mail(m);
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
        for pc in bad.into_values() {
            self.start_again(post, &pc).await;
        }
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
            let _ = self.send_copies(post, pc.user, &id, &seen, &[copy]).await;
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

    // -- what the interface asks -------------------------------------------------------------------

    pub(crate) async fn private_call(self: &Arc<Self>, what: &str, a: Value) -> Result<Value> {
        let post = self.post(a["server"].as_str().unwrap_or_default())?;
        let odd = || Error::new("args", "The app asked itself for something odd.");
        let user = a["user"].as_u64().ok_or_else(odd);
        let ed = a["ed"].as_str();
        let vault = || post.vault.lock().unwrap();
        match what {
            "state" => post.state(),
            "messages" => vault().messages(user?, a["before"].as_i64()),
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
                self.deliver_soon(&post, id.into());
                Ok(Value::Null)
            }
            "drop" => vault().delete_one(a["id"].as_str().ok_or_else(odd)?).map(|()| Value::Null),
            "read" => vault().read(user?).map(Value::from),
            "mute" => vault().mute(user?, a["on"] == true).map(|()| Value::Null),
            "delete" => vault().delete(user?).map(|()| Value::Null),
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

impl Post {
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
