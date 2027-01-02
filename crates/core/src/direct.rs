//! A shared screen that goes straight to the apps of those who watch (crates/relay), and over
//! the server as well only while someone there gets it no other way. The server's rooms
//! connection carries the offers and answers, tells who is in the room, and has the last word.
use crate::api::Api;
use crate::app::App;
use crate::net::{self, Leads};
use crate::{Error, Result};
use fireshare_relay::{News, No, Options, Relay};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, watch};
use tokio::time::{sleep, timeout};

/// More than these get it over the server, where there is one to send it to: a home's upload
/// is shared by all who watch, and is mostly the smaller part of its connection.
const WITH_A_SERVER: usize = 4;
const WITHOUT: usize = 64;
/// How long it still goes to the server once nobody there needs it: they may look again.
const LINGER: Duration = Duration::from_secs(15);

pub struct Direct {
    pub server: String,
    pub room: u64,
    pub relay: Relay,
    live: AtomicBool,
    said: Mutex<Option<Instant>>,
    needed: watch::Sender<bool>,
    forced: bool,
}

impl Direct {
    /// Whether this PC gets through to the server's voice. Without, nobody can be left to it.
    pub(crate) fn reach(&self, server: bool) {
        if !self.forced {
            self.relay.most(if server { WITH_A_SERVER } else { WITHOUT });
        }
    }
}

/// What the rooms connection last said of who this is and who is in voice.
#[derive(Default, Clone)]
pub struct Lately {
    me: u64,
    voice: Value,
}

impl Lately {
    fn people(&self, room: u64) -> impl Iterator<Item = &Value> {
        self.voice[room.to_string()].as_array().into_iter().flatten()
    }

    fn users(&self, room: u64) -> HashSet<u64> {
        self.people(room).filter_map(|p| p["user"].as_u64()).collect()
    }

    /// Whether this account shares a screen, in whichever room.
    fn shares(&self) -> bool {
        self.voice.as_object().into_iter().flat_map(|rooms| rooms.values()).filter_map(Value::as_array).flatten()
            .any(|p| p["user"] == self.me && p["sharing"] == true)
    }
}

/// The STUN servers this server names, as "host:port". One inside someone's own network
/// couldn't tell what it looks like from outside, and is no place for a server to send the app.
async fn stun(named: &Value) -> Vec<SocketAddr> {
    let mut found = Vec::new();
    for name in named.as_array().into_iter().flatten().filter_map(Value::as_str).take(4) {
        if let Some((host, port)) = name.rsplit_once(':') && let Ok(port) = port.parse()
            && let Ok(Ok(at)) = timeout(Duration::from_secs(2), net::resolve(host, port, Leads::PublicOnly)).await
        {
            // One of each kind: any of a server's addresses gives the same answer.
            found.extend(at.iter().find(|a| a.is_ipv4()).into_iter().chain(at.iter().find(|a| a.is_ipv6())));
        }
    }
    found
}

impl App {
    /// Opens the way for a share in `room`. `forced` when it may not go over the server.
    pub(crate) async fn open_direct(self: &Arc<Self>, server: &str, room: u64, leave: &Value, kbps: u32, forced: bool) -> Result<Arc<Direct>> {
        let lately = self.lately(server);
        let lost = Arc::new(Notify::new());
        let (app, gone, whose) = (Arc::downgrade(self), lost.clone(), server.to_string());
        let options = Options { stun: stun(&leave["stun"]).await, most: if forced { WITHOUT } else { WITH_A_SERVER }, own: lately.me, kbps, browser: self.sharer().places().by_page() };
        let relay = Relay::start(options, move |news| {
            let Some(app) = app.upgrade() else { return };
            match news {
                News::Bitrate(kbps) => {
                    app.tell("share", json!({"server": whose, "room": room, "event": {"event": "bitrate", "kbps": kbps}}));
                    tokio::spawn(async move { app.sharer().set_bitrate(kbps).await });
                }
                News::ServerLost => gone.notify_one(),
                News::Sending { direct, server } => app.tell("share", json!({"server": whose, "room": room, "event": {"event": "sending", "direct": direct, "server": server}})),
            }
        }).await.map_err(|_| Error::new("share", "The app could not open a connection for others to watch over. Security software may be holding it back."))?;
        relay.keep(lately.users(room));
        let (needed, needs) = watch::channel(false);
        let direct = Arc::new(Direct { server: server.into(), room, relay, live: false.into(), said: Mutex::new(None), needed, forced });
        if !forced {
            tokio::spawn(over_the_server(Arc::downgrade(self), Arc::downgrade(&direct), needs, lost));
        }
        Ok(direct)
    }

    /// Whether the message was all for this, and nothing for the interface.
    pub(crate) fn direct_news(self: &Arc<Self>, server: &str, m: &Value) -> bool {
        let direct = self.direct(server);
        match m["type"].as_str() {
            Some(kind @ ("hello" | "voice")) => {
                let lately = {
                    let mut all = self.lately.lock().unwrap();
                    let it = all.entry(server.into()).or_default();
                    it.voice = m["voice"].clone();
                    if kind == "hello" {
                        it.me = m["me"]["id"].as_u64().unwrap_or(0);
                    }
                    it.clone()
                };
                if let Some(d) = direct {
                    d.relay.keep(lately.users(d.room));
                    // The server forgot of it while there was no connection to it.
                    if lately.people(d.room).any(|p| p["user"] == lately.me && p["sharing"] != true) {
                        self.say_shared(&d);
                    }
                } else if kind == "hello" && lately.shares() {
                    // From before the app was closed, or stopped while there was no connection. The
                    // server only does this for the PC that shared it.
                    self.say(server, json!({"type": "share", "on": false}));
                }
                false
            }
            Some("signal") => {
                let (from, data) = (m["from"].as_u64().unwrap_or(0), &m["data"]);
                let sid = data["sid"].as_str().filter(|s| s.len() <= 40).unwrap_or_default().to_string();
                match data["kind"].as_str() {
                    Some("watch") => {
                        let only = data["only"] == true;
                        let (app, server, offer) = (self.clone(), server.to_string(), data["sdp"].as_str().unwrap_or_default().to_string());
                        tokio::spawn(async move {
                            let answer = match &direct {
                                Some(d) => d.relay.watch(from, &sid, &offer, only).await,
                                None => Err(No::Over),
                            };
                            let data = match answer {
                                Ok(sdp) => json!({"kind": "watch-answer", "sid": sid, "sdp": sdp}),
                                Err(no) => json!({"kind": "watch-no", "sid": sid, "full": no == No::Full}),
                            };
                            app.say(&server, json!({"type": "signal", "to": from, "data": data}));
                        });
                        true
                    }
                    Some("watch-end") => {
                        if let Some(d) = direct {
                            d.relay.leave(from, &sid);
                        }
                        true
                    }
                    _ => false,
                }
            }
            Some("share_need") => {
                if let Some(d) = direct {
                    d.needed.send_replace(m["server"] == true);
                }
                true
            }
            Some("share_end") => {
                if direct.is_some() {
                    let share = self.sharer();
                    tokio::spawn(async move { share.stop().await });
                }
                false
            }
            _ => false,
        }
    }

    pub(crate) fn direct_live(&self, d: &Direct) {
        d.live.store(true, Ordering::Relaxed);
        self.say_shared(d);
    }

    fn say_shared(&self, d: &Direct) {
        let mut said = d.said.lock().unwrap();
        // What the server says of it is a moment behind.
        if d.live.load(Ordering::Relaxed) && said.is_none_or(|at| at.elapsed() > Duration::from_secs(4))
            && self.say(&d.server, json!({"type": "share", "on": true, "room": d.room}))
        {
            *said = Some(Instant::now());
        }
    }
}

async fn over_the_server(app: Weak<App>, direct: Weak<Direct>, mut needed: watch::Receiver<bool>, lost: Arc<Notify>) {
    let mut pause = Duration::from_secs(2);
    // It ends with the share, which holds the other end of this.
    while needed.wait_for(|n| *n).await.is_ok() {
        let Some((app, d)) = app.upgrade().zip(direct.upgrade()) else { return };
        // Word of an earlier one is not about this one.
        let _ = timeout(Duration::ZERO, lost.notified()).await;
        let went = publish(&app, &d).await;
        let (server, room) = (d.server.clone(), d.room);
        drop(d);
        if went {
            let done = async {
                while needed.wait_for(|n| !*n).await.is_ok() {
                    if timeout(LINGER, needed.wait_for(|n| *n)).await.is_err() {
                        return;
                    }
                }
            };
            tokio::select! { () = done => {}, () = lost.notified() => {} }
            pause = Duration::from_secs(2);
        }
        if let Some(d) = direct.upgrade() {
            d.relay.leave_server();
        }
        // Left standing there, it would keep the next one out.
        if let Ok((api, token)) = app.known(&server) {
            app.clear_share(&api, &token, room).await;
        }
        drop(app);
        sleep(pause).await;
        pause = (pause * 2).min(Duration::from_secs(30));
    }
}

async fn publish(app: &Arc<App>, d: &Direct) -> bool {
    let all = async {
        let (api, token) = app.known(&d.server)?;
        // A pass only lasts a moment, so this is a new one.
        let leave = app.watched(&d.server, &token, api.share(&token, d.room).await)?;
        let pass = leave["token"].as_str().ok_or_else(|| Error::new("server", "The server gave no leave to share."))?;
        let offer = d.relay.offer_server().await.ok_or_else(|| Error::new("share", "Sharing is over."))?;
        d.relay.server_said(&send(&api, pass, offer).await?);
        Ok::<_, Error>(())
    };
    matches!(timeout(Duration::from_secs(20), all).await, Ok(Ok(())))
}

/// An offer to the server's WHIP address, as OBS makes one, and its answer.
pub(crate) async fn send(api: &Api, pass: &str, offer: String) -> Result<String> {
    let request = api.request(http::Method::POST, "/_voice/whip/v1", Some(pass))?.header(http::header::CONTENT_TYPE, "application/sdp").body(offer);
    let response = request.send().await.map_err(net::failed)?;
    if response.status() != http::StatusCode::CREATED {
        return Err(crate::api::answer(response).await.err().unwrap_or_else(|| Error::new("server", "The server didn't take the shared screen.")));
    }
    String::from_utf8(crate::api::read(response, 64 * 1024).await?).map_err(|_| Error::new("server", "The server's answer makes no sense."))
}
