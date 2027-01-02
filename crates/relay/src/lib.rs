//! A shared screen, straight from the PC that shares it to the apps of those who watch.
//!
//! OBS encodes it once and sends it here, over this PC's own loopback, as it would to a server.
//! What comes in is passed on as it is to each who watches, so each takes upload and hardly any
//! work. The server only carries the few lines two apps need to find each other. Someone whose
//! network allows no direct connection gets it over the server: that is then one more place
//! this sends to, and only while someone needs it.
//!
//! One task owns all of it. WebRTC itself is str0m's, which is told of packets and the time and
//! says what to send.
mod net;
mod rate;
mod whip;

use net::{Packet, Socket};
use rate::Rate;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{RtpPacket, RtpWrite};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep_until;

/// Someone who hasn't got through by then won't.
const GIVE_UP: Duration = Duration::from_secs(15);
/// A connection that is gone may come back, for this long.
const BACK_WITHIN: Duration = Duration::from_secs(8);
const ASK_OUTSIDE: Duration = Duration::from_secs(20);
/// How long an offer waits for this PC's address outside to be known.
const KNOW_OUTSIDE: Duration = Duration::from_millis(1500);
/// In the app, and in windows of their own.
const EACH: usize = 3;
/// How often the source is asked for a whole picture at most: each is many times the size of others.
const AFRESH: Duration = Duration::from_millis(400);
/// Of those who can't get it any other way.
const MOST_ONLY: usize = 64;
const MOST_OFFER: usize = 14 * 1024;
const MOST_CANDIDATES: usize = 20;

pub struct Options {
    /// Asked for the address this PC is seen at from outside.
    pub stun: Vec<SocketAddr>,
    /// How many get it from here at once, who shares it not counted: that takes no upload.
    pub most: usize,
    pub own: u64,
    /// What OBS is told to send, and the most it will be.
    pub kbps: u32,
    /// A browser sends it here, and not OBS. It uses this PC's address in the network, from which
    /// not every system lets it reach the loopback.
    pub browser: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// How many watch directly now, and whether it goes to the server as well.
    Sending { direct: usize, server: bool },
    /// What OBS should send from now on.
    Bitrate(u32),
    /// The way to the server is gone, or never came to be.
    ServerLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// As many watch from here as may.
    Full,
    /// It isn't an offer, or none this can answer.
    Odd,
    /// Not someone in the room.
    Stranger,
    /// Sharing is over.
    Over,
}

enum Ask {
    Source { offer: String, answer: oneshot::Sender<Option<String>> },
    SourceOver,
    Watch { user: u64, sid: String, offer: String, only: bool, answer: oneshot::Sender<Result<String, No>> },
    Most(usize),
    Leave { user: u64, sid: String },
    Keep(HashSet<u64>),
    Offer { answer: oneshot::Sender<Option<String>> },
    Answer(String),
    NoServer,
}

pub struct Relay {
    asks: mpsc::UnboundedSender<Ask>,
    pub url: String,
    pub token: String,
    tasks: [tokio::task::JoinHandle<()>; 2],
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.tasks.iter().for_each(|t| t.abort());
    }
}

impl Relay {
    pub async fn start(options: Options, news: impl Fn(News) + Send + Sync + 'static) -> std::io::Result<Relay> {
        str0m::crypto::from_feature_flags().install_process_default();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let url = format!("http://{}/whip", listener.local_addr()?);
        let token = format!("{:032x}", rand::random::<u128>());
        let (asks, asked) = mpsc::unbounded_channel();
        let (packets, incoming) = mpsc::channel(4096);
        let own = net::own();
        let here = own.first().copied().filter(|_| options.browser).unwrap_or(Ipv4Addr::LOCALHOST.into());
        let inside = Socket::open(here, packets.clone())?;
        let sockets: Vec<_> = own.into_iter().filter_map(|ip| Socket::open(ip, packets.clone()).ok()).collect();
        if sockets.is_empty() {
            return Err(std::io::Error::other("there is no network"));
        }
        let now = Instant::now();
        let engine = Engine {
            inside, sockets, source: None, outs: Vec::new(), pending: None, allowed: HashSet::new(), told: None,
            rate: Rate::new(options.kbps, now), looked: now, asked_afresh: now, waiting: Vec::new(), begun: now, options, news: Arc::new(news),
        };
        let tasks = [tokio::spawn(whip::serve(listener, token.clone(), asks.clone())), tokio::spawn(engine.run(asked, incoming))];
        Ok(Relay { asks, url, token, tasks })
    }

    /// What the sharing program asks by WHIP, for a share the app sends itself.
    pub async fn source(&self, offer: &str) -> Option<String> {
        let (tx, rx) = oneshot::channel();
        let _ = self.asks.send(Ask::Source { offer: offer.into(), answer: tx });
        rx.await.ok().flatten()
    }

    /// Someone's app wants to watch: its offer, and the answer for it. `sid` tells what the same
    /// person watches in several places apart. `only`: the server can't get it to them, so they
    /// are let in past the limit.
    pub async fn watch(&self, user: u64, sid: &str, offer: &str, only: bool) -> Result<String, No> {
        let (tx, rx) = oneshot::channel();
        let _ = self.asks.send(Ask::Watch { user, sid: sid.into(), offer: offer.into(), only, answer: tx });
        rx.await.unwrap_or(Err(No::Over))
    }

    /// How many get it from here at once from now on. Whoever does already goes on.
    pub fn most(&self, most: usize) {
        let _ = self.asks.send(Ask::Most(most));
    }

    pub fn leave(&self, user: u64, sid: &str) {
        let _ = self.asks.send(Ask::Leave { user, sid: sid.into() });
    }

    /// Who is in the room. Nobody else may watch, and who left it doesn't any more.
    pub fn keep(&self, users: HashSet<u64>) {
        let _ = self.asks.send(Ask::Keep(users));
    }

    /// An offer for the server, by WHIP. It is sent there from when `server_said` has the answer.
    pub async fn offer_server(&self) -> Option<String> {
        let (tx, rx) = oneshot::channel();
        let _ = self.asks.send(Ask::Offer { answer: tx });
        rx.await.ok().flatten()
    }

    pub fn server_said(&self, answer: &str) {
        let _ = self.asks.send(Ask::Answer(answer.into()));
    }

    pub fn leave_server(&self) {
        let _ = self.asks.send(Ask::NoServer);
    }
}

/// What is sent of one kind: where it goes, and how its packets are numbered there.
struct Track {
    mid: Mid,
    kind: MediaKind,
    pt: Option<Pt>,
    /// The number and time of the packet that this began with, and what it went out as. The
    /// other end can't know how often the numbers went round before it came.
    began: Option<((u64, u32), (u64, u32))>,
    /// What went out last, and when: after OBS began anew it goes on from there.
    last: Option<(u64, u32, Instant)>,
}

#[derive(PartialEq, Clone, Debug)]
enum To {
    Person(u64, String),
    Server,
}

struct Out {
    to: To,
    rtc: Rtc,
    tracks: Vec<Track>,
    connected: bool,
    /// Since when it isn't connected.
    without: Option<Instant>,
    loss: Option<f32>,
    due: Instant,
    over: bool,
    /// Its picture is broken, or never began.
    needs: bool,
}

struct Source {
    rtc: Rtc,
    /// Once something of it came.
    video: Option<Mid>,
    due: Instant,
}

/// An offer that waits for this PC's address outside.
enum Waiting {
    Watch { user: u64, sid: String, offer: String, only: bool, answer: oneshot::Sender<Result<String, No>> },
    Server { answer: oneshot::Sender<Option<String>> },
}

struct Engine {
    inside: Socket,
    sockets: Vec<Socket>,
    source: Option<Source>,
    outs: Vec<Out>,
    pending: Option<(Out, SdpPendingOffer)>,
    allowed: HashSet<u64>,
    told: Option<(usize, bool)>,
    rate: Rate,
    looked: Instant,
    /// When the source was last asked for a picture that needs none before it.
    asked_afresh: Instant,
    waiting: Vec<Waiting>,
    begun: Instant,
    options: Options,
    news: Arc<dyn Fn(News) + Send + Sync>,
}

fn config() -> RtcConfig {
    Rtc::builder().set_rtp_mode(true).clear_codecs().enable_opus(true, false).enable_h264(true).set_stats_interval(Some(Duration::from_secs(1)))
}

/// Without the candidates that can't be used here: a name only the other PC's own network
/// knows, which a browser gives instead of its address, and TCP.
fn plain(sdp: &str) -> Option<String> {
    if sdp.len() > MOST_OFFER {
        return None;
    }
    let mut candidates = 0;
    Some(sdp.lines().filter(|l| {
        let Some(c) = l.strip_prefix("a=candidate:") else { return true };
        let parts: Vec<_> = c.split_whitespace().collect();
        candidates += 1;
        candidates <= MOST_CANDIDATES && parts.len() >= 8 && parts[2].eq_ignore_ascii_case("udp") && parts[4].parse::<IpAddr>().is_ok()
    }).flat_map(|l| [l, "\r\n"]).collect())
}

/// What an answer has places for. One the other side has no use for has no number later.
fn tracks(sdp: &str) -> Vec<Track> {
    let mut kind = None;
    sdp.lines().filter_map(|l| {
        if let Some(m) = l.strip_prefix("m=") {
            kind = [("audio", MediaKind::Audio), ("video", MediaKind::Video)].into_iter().find(|k| m.starts_with(k.0)).map(|k| k.1);
        }
        Some(Track { mid: l.strip_prefix("a=mid:")?.into(), kind: kind?, pt: None, began: None, last: None })
    }).collect()
}

/// Whether a packet of H.264 starts a picture that needs none before it: its parameters come
/// first, by themselves or with others in one packet.
fn starts_afresh(payload: &[u8]) -> bool {
    let kind = |b: Option<&u8>| b.map_or(0, |b| b & 0x1f);
    match kind(payload.first()) {
        7 => true,
        // Several in one, each after its length in two bytes. Some encoders put a mark first.
        24 => {
            let mut rest = &payload[1..];
            while let [a, b, inside @ ..] = rest {
                if kind(inside.first()) == 7 {
                    return true;
                }
                rest = inside.get(u16::from_be_bytes([*a, *b]) as usize..).unwrap_or_default();
            }
            false
        }
        _ => false,
    }
}

impl Engine {
    async fn run(mut self, mut asks: mpsc::UnboundedReceiver<Ask>, mut packets: mpsc::Receiver<Packet>) {
        let mut ask_outside = Instant::now();
        loop {
            let now = Instant::now();
            if now >= ask_outside {
                for s in &mut self.sockets {
                    s.ask(&self.options.stun).await;
                }
                // Again soon while there was no answer: that too can get lost.
                ask_outside = now + if self.knows_outside() { ASK_OUTSIDE } else { Duration::from_millis(500) };
            }
            self.answer_waiting(now).await;
            self.tidy(now);
            let due = self.source.iter().map(|s| s.due).chain(self.outs.iter().map(|o| o.due)).chain([ask_outside, now + Duration::from_millis(500)])
                .chain((!self.waiting.is_empty()).then(|| now + Duration::from_millis(50))).min().unwrap_or(now);
            tokio::select! {
                biased;
                ask = asks.recv() => match ask {
                    Some(ask) => self.asked(ask).await,
                    None => return,
                },
                Some(packet) = packets.recv() => {
                    self.packet(packet).await;
                    // What came in the meantime goes along, before the time is looked at again.
                    for _ in 0..64 {
                        let Ok(packet) = packets.try_recv() else { break };
                        self.packet(packet).await;
                    }
                }
                () = sleep_until(due.into()) => {}
            }
            self.time().await;
        }
    }

    fn knows_outside(&self) -> bool {
        self.sockets.iter().all(|s| s.outside.is_some() || !self.options.stun.iter().any(|a| a.is_ipv4() == s.at.is_ipv4()))
    }

    async fn asked(&mut self, ask: Ask) {
        match ask {
            Ask::Source { offer, answer } => {
                let _ = answer.send(self.take_source(&offer).await);
            }
            Ask::SourceOver => self.source = None,
            Ask::Watch { user, sid, offer, only, answer } => self.waiting.push(Waiting::Watch { user, sid, offer, only, answer }),
            Ask::Most(most) => self.options.most = most,
            Ask::Offer { answer } => self.waiting.push(Waiting::Server { answer }),
            Ask::Leave { user, sid } => self.end(|to| *to == To::Person(user, sid.clone())).await,
            Ask::Keep(users) => {
                self.allowed = users;
                let allowed = self.allowed.clone();
                self.end(|to| matches!(to, To::Person(user, _) if !allowed.contains(user))).await;
            }
            Ask::Answer(answer) => {
                let Some((mut out, pending)) = self.pending.take() else { return };
                let took = plain(&answer).and_then(|a| SdpAnswer::from_sdp_string(&a).ok()).is_some_and(|a| out.rtc.sdp_api().accept_answer(pending, a).is_ok());
                if !took {
                    return (self.news)(News::ServerLost);
                }
                out.learn();
                Self::drain(&mut out, &self.sockets).await;
                self.outs.push(out);
            }
            Ask::NoServer => {
                self.pending = None;
                self.end(|to| *to == To::Server).await;
                // Ended here, and not lost: that would be taken for the end of the next one.
                self.outs.retain(|o| o.to != To::Server);
            }
        }
    }

    /// Ends these properly, so the other side knows at once.
    async fn end(&mut self, which: impl Fn(&To) -> bool) {
        for out in self.outs.iter_mut().filter(|o| which(&o.to)) {
            let _ = out.rtc.close();
            Self::drain(out, &self.sockets).await;
            out.over = true;
        }
    }

    async fn take_source(&mut self, offer: &str) -> Option<String> {
        let offer = SdpOffer::from_sdp_string(&plain(offer)?).ok()?;
        let mut rtc = config().build(Instant::now());
        rtc.add_local_candidate(Candidate::host(self.inside.at, "udp").ok()?);
        let answer = rtc.sdp_api().accept_offer(offer).ok()?.to_sdp_string();
        let mut source = Source { rtc, video: None, due: Instant::now() };
        Self::drain_source(&mut source, &self.inside).await;
        self.source = Some(source);
        // A new one numbers its packets anew.
        self.outs.iter_mut().for_each(|o| o.tracks.iter_mut().for_each(|t| t.began = None));
        Some(answer)
    }

    fn reachable(&self) -> Rtc {
        let mut rtc = config().build(Instant::now());
        for s in &self.sockets {
            if let Ok(c) = Candidate::host(s.at, "udp") {
                rtc.add_local_candidate(c);
            }
            if let Some(c) = s.outside.filter(|o| *o != s.at).and_then(|o| Candidate::server_reflexive(o, s.at, "udp").ok()) {
                rtc.add_local_candidate(c);
            }
        }
        rtc
    }

    async fn answer_waiting(&mut self, now: Instant) {
        if self.waiting.is_empty() || (!self.knows_outside() && now - self.begun < KNOW_OUTSIDE) {
            return;
        }
        for waiting in std::mem::take(&mut self.waiting) {
            match waiting {
                Waiting::Watch { user, sid, offer, only, answer } => {
                    let _ = answer.send(self.let_watch(user, sid, &offer, only).await);
                }
                Waiting::Server { answer } => {
                    let mut rtc = self.reachable();
                    let mut change = rtc.sdp_api();
                    let mids = [MediaKind::Audio, MediaKind::Video].map(|kind| (change.add_media(kind, Direction::SendOnly, Some("share".into()), None, None), kind));
                    let offer = change.apply().map(|(offer, pending)| {
                        let mut out = Out::new(To::Server, rtc);
                        out.tracks = mids.map(|(mid, kind)| Track { mid, kind, pt: None, began: None, last: None }).into();
                        self.pending = Some((out, pending));
                        offer.to_sdp_string()
                    });
                    if let Some((out, _)) = &mut self.pending {
                        Self::drain(out, &self.sockets).await;
                    }
                    let _ = answer.send(offer);
                }
            }
        }
    }

    async fn let_watch(&mut self, user: u64, sid: String, offer: &str, only: bool) -> Result<String, No> {
        if !self.allowed.contains(&user) {
            return Err(No::Stranger);
        }
        let to = To::Person(user, sid);
        // The same again is another try, in place of the first.
        self.end(|t| *t == to).await;
        self.outs.retain(|o| !o.over);
        let own = self.options.own;
        let people = self.outs.iter().filter(|o| o.to != To::Server);
        let others = people.clone().filter(|o| !matches!(o.to, To::Person(u, _) if u == own)).count();
        if (others >= self.options.most.max(if only { MOST_ONLY } else { 0 }) && user != own) || people.filter(|o| matches!(o.to, To::Person(u, _) if u == user)).count() >= EACH {
            return Err(No::Full);
        }
        let offer = SdpOffer::from_sdp_string(&plain(offer).ok_or(No::Odd)?).map_err(|_| No::Odd)?;
        let mut out = Out::new(to, self.reachable());
        let answer = out.rtc.sdp_api().accept_offer(offer).map_err(|_| No::Odd)?.to_sdp_string();
        out.tracks = tracks(&answer);
        out.learn();
        Self::drain(&mut out, &self.sockets).await;
        if !out.tracks.iter().any(|t| t.kind == MediaKind::Video && t.pt.is_some()) {
            return Err(No::Odd);
        }
        self.outs.push(out);
        Ok(answer)
    }

    async fn packet(&mut self, p: Packet) {
        let now = Instant::now();
        if p.to != self.inside.at && let Some(s) = self.sockets.iter_mut().find(|s| s.at == p.to) && self.options.stun.contains(&p.from) && s.told(&p.bytes) {
            return;
        }
        let Ok(contents) = p.bytes.as_slice().try_into() else { return };
        let input = Input::Receive(now, Receive { proto: Protocol::Udp, source: p.from, destination: p.to, contents });
        if p.to == self.inside.at {
            let Some(source) = self.source.as_mut().filter(|s| s.rtc.accepts(&input)) else { return };
            if source.rtc.handle_input(input).is_err() {
                self.source = None;
                return;
            }
            let came = Self::drain_source(source, &self.inside).await;
            for (kind, packet) in came {
                for out in self.outs.iter_mut().filter(|o| o.connected) {
                    out.pass_on(kind, &packet);
                    Self::drain(out, &self.sockets).await;
                }
            }
        } else if let Some(out) = self.outs.iter_mut().find(|o| o.rtc.accepts(&input)) {
            out.over |= out.rtc.handle_input(input).is_err();
            Self::drain(out, &self.sockets).await;
        }
    }

    /// A browser sends a whole picture only when asked. OBS does so every second, and doesn't listen.
    fn afresh(&mut self, now: Instant) {
        let waits = |o: &Out| o.connected && (o.needs || o.tracks.iter().any(|t| t.kind == MediaKind::Video && t.pt.is_some() && t.began.is_none()));
        if now - self.asked_afresh < AFRESH || !self.outs.iter().any(waits) {
            return;
        }
        let Some(source) = self.source.as_mut() else { return };
        let mut api = source.rtc.direct_api();
        let Some(stream) = source.video.and_then(|mid| api.stream_rx_by_mid(mid, None)) else { return };
        stream.request_keyframe(KeyframeRequestKind::Pli);
        self.asked_afresh = now;
        self.outs.iter_mut().for_each(|o| o.needs = false);
        // It goes out when its time is next looked at, which is now.
        source.due = now;
    }

    async fn time(&mut self) {
        let now = Instant::now();
        self.afresh(now);
        if let Some(source) = self.source.as_mut().filter(|s| s.due <= now) {
            let _ = source.rtc.handle_input(Input::Timeout(now));
            Self::drain_source(source, &self.inside).await;
        }
        for out in self.outs.iter_mut().filter(|o| o.due <= now) {
            out.over |= out.rtc.handle_input(Input::Timeout(now)).is_err();
            Self::drain(out, &self.sockets).await;
        }
    }

    fn tidy(&mut self, now: Instant) {
        for out in &mut self.outs {
            let patience = if out.connected { BACK_WITHIN } else { GIVE_UP };
            out.over |= !out.rtc.is_alive() || out.without.is_some_and(|w| now - w > patience);
        }
        let lost = self.outs.iter().any(|o| o.over && o.to == To::Server);
        self.outs.retain(|o| !o.over);
        if lost {
            (self.news)(News::ServerLost);
        }
        let is = (self.outs.iter().filter(|o| o.connected && o.to != To::Server).count(), self.outs.iter().any(|o| o.connected && o.to == To::Server));
        if self.told != Some(is) {
            self.told = Some(is);
            (self.news)(News::Sending { direct: is.0, server: is.1 });
        }
        if now - self.looked >= Duration::from_secs(1) {
            self.looked = now;
            let mut losses: Vec<_> = self.outs.iter().filter(|o| o.connected).filter_map(|o| o.loss).collect();
            if let Some(kbps) = self.rate.look(&mut losses, now) {
                (self.news)(News::Bitrate(kbps));
            }
        }
    }

    async fn drain_source(source: &mut Source, socket: &Socket) -> Vec<(MediaKind, RtpPacket)> {
        let mut came = Vec::new();
        loop {
            match source.rtc.poll_output() {
                Ok(Output::Timeout(at)) => {
                    source.due = at;
                    return came;
                }
                Ok(Output::Transmit(t)) => socket.send(&t.contents, t.destination).await,
                Ok(Output::Event(Event::RtpPacket(packet))) => {
                    let mid = source.rtc.direct_api().stream_rx(&packet.header.ssrc).map(|s| s.mid());
                    if let Some(kind) = mid.and_then(|m| source.rtc.media(m)).map(|m| m.kind()) {
                        if kind == MediaKind::Video {
                            source.video = mid;
                        }
                        came.push((kind, packet));
                    }
                }
                Ok(Output::Event(_)) => {}
                Err(_) => {
                    source.rtc.disconnect();
                    source.due = Instant::now() + Duration::from_secs(3600);
                    return came;
                }
            }
        }
    }

    async fn drain(out: &mut Out, sockets: &[Socket]) {
        loop {
            match out.rtc.poll_output() {
                Ok(Output::Timeout(at)) => {
                    out.due = at;
                    return;
                }
                Ok(Output::Transmit(t)) => {
                    if let Some(s) = sockets.iter().find(|s| s.at == t.source) {
                        s.send(&t.contents, t.destination).await;
                    }
                }
                Ok(Output::Event(event)) => out.heard(event),
                Err(_) => {
                    out.over = true;
                    out.due = Instant::now() + Duration::from_secs(3600);
                    return;
                }
            }
        }
    }
}

impl Out {
    fn new(to: To, rtc: Rtc) -> Out {
        let now = Instant::now();
        Out { to, rtc, tracks: Vec::new(), connected: false, without: Some(now), loss: None, due: now, over: false, needs: false }
    }

    fn heard(&mut self, event: Event) {
        match event {
            Event::Connected => {
                self.connected = true;
                self.without = None;
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => self.without = Some(Instant::now()),
            Event::IceConnectionStateChange(IceConnectionState::Connected | IceConnectionState::Completed) if self.connected => self.without = None,
            Event::KeyframeRequest(_) => self.needs = true,
            Event::MediaEgressStats(s) if self.tracks.iter().any(|t| t.mid == s.mid && t.kind == MediaKind::Video) => self.loss = s.loss.or(self.loss),
            _ => {}
        }
    }

    /// By what number each kind goes, once both sides agreed on it.
    fn learn(&mut self) {
        for t in &mut self.tracks {
            let Some(theirs) = self.rtc.media(t.mid).filter(|m| m.direction().is_sending()).map(|m| m.remote_pts().to_vec()) else { continue };
            let wanted = if t.kind == MediaKind::Video { Codec::H264 } else { Codec::Opus };
            t.pt = theirs.into_iter().find(|pt| self.rtc.codec_config().params().iter().any(|p| {
                p.pt() == *pt && p.spec().codec == wanted && (wanted == Codec::Opus || p.spec().format.packetization_mode == Some(1))
            }));
        }
    }

    fn pass_on(&mut self, kind: MediaKind, packet: &RtpPacket) {
        let Some(track) = self.tracks.iter_mut().find(|t| t.kind == kind) else { return };
        let Some(pt) = track.pt else { return };
        let (number, time) = (*packet.seq_no, packet.header.timestamp);
        let (from, to) = match track.began {
            Some(began) => began,
            // A picture is sent from where one starts that can be shown by itself: one a second.
            None if kind == MediaKind::Video && !starts_afresh(&packet.payload) => return,
            None => {
                let clock = if kind == MediaKind::Video { 90 } else { 48 };
                let to = track.last.map_or((1, time), |(n, t, at)| (n + 1, t.wrapping_add((packet.timestamp - at).as_millis().max(1) as u32 * clock)));
                *track.began.insert(((number, time), to))
            }
        };
        // One from before that came late.
        let Some(on) = number.checked_sub(from.0) else { return };
        let (number, time) = (to.0 + on, to.1.wrapping_add(time.wrapping_sub(from.1)));
        if track.last.is_none_or(|l| l.0 < number) {
            track.last = Some((number, time, packet.timestamp));
        }
        if let Some(stream) = self.rtc.direct_api().stream_tx_by_mid(track.mid, None) {
            stream.write_rtp(RtpWrite::new(pt, number.into(), time, packet.timestamp, packet.payload.clone())
                .marker(packet.header.marker).nackable(kind == MediaKind::Video));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_candidates_that_can_be_used() {
        let sdp = "v=0\r\na=candidate:1 1 udp 2122260223 192.168.1.5 50000 typ host\r\na=candidate:2 1 udp 2122260223 0c0c7a4e-8d0c-4b8e-bb4c-6d6f0f3f6a3c.local 50000 typ host\r\n\
                   a=candidate:3 1 tcp 1518280447 192.168.1.5 9 typ host tcptype active\r\na=mid:0\r\n";
        assert_eq!(plain(sdp).unwrap(), "v=0\r\na=candidate:1 1 udp 2122260223 192.168.1.5 50000 typ host\r\na=mid:0\r\n");
        assert_eq!(plain(&"a=candidate:1 1 udp 1 10.0.0.1 5 typ host\r\n".repeat(50)).unwrap().lines().count(), MOST_CANDIDATES);
        assert_eq!(plain(&"a".repeat(MOST_OFFER + 1)), None);
    }

    #[test]
    fn where_a_picture_starts() {
        for (payload, starts) in [(&[0x67, 1][..], true), (&[0x78, 0, 9, 0x67], true), (&[0x78, 0, 9, 0x41], false), (&[0x78, 0, 2, 9, 0x10, 0, 3, 0x67], true), (&[0x78, 0, 2, 9], false), (&[0x7c, 0x85], false), (&[0x41], false), (&[], false)] {
            assert_eq!(starts_afresh(payload), starts, "{payload:?}");
        }
    }
}
