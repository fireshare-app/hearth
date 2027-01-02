//! The whole way, over real sockets on this PC: a stand-in for OBS sends, others watch.
use fireshare_relay::{News, No, Options, Relay};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::media::{Direction, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::RtpWrite;
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

struct Peer {
    rtc: Rtc,
    socket: UdpSocket,
    mids: Vec<(MediaKind, Mid)>,
    connected: bool,
    got: Vec<(MediaKind, Vec<u8>)>,
    /// Goes past 65535 while a test runs, which only 16 bits of are sent.
    number: u64,
}

fn own() -> IpAddr {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    s.connect("192.0.2.1:9").unwrap();
    s.local_addr().unwrap().ip()
}

impl Peer {
    async fn new(ip: IpAddr) -> Peer {
        str0m::crypto::from_feature_flags().install_process_default();
        let socket = UdpSocket::bind((ip, 0)).await.unwrap();
        let mut rtc = Rtc::builder().set_rtp_mode(true).clear_codecs().enable_opus(true, false).enable_h264(true).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
        Peer { rtc, socket, mids: Vec::new(), connected: false, got: Vec::new(), number: 65_525 }
    }

    fn offer(&mut self, direction: Direction) -> (String, str0m::change::SdpPendingOffer) {
        let mut api = self.rtc.sdp_api();
        self.mids = [MediaKind::Audio, MediaKind::Video].map(|k| (k, api.add_media(k, direction, None, None, None))).into();
        let (offer, pending) = api.apply().unwrap();
        (offer.to_sdp_string(), pending)
    }

    /// Lets it do what it has to for this long.
    async fn run(&mut self, time: Duration) {
        let end = Instant::now() + time;
        let mut buffer = [0; 2048];
        loop {
            let due = loop {
                match self.rtc.poll_output().unwrap() {
                    Output::Timeout(at) => break at,
                    Output::Transmit(t) => drop(self.socket.send_to(&t.contents, t.destination).await),
                    Output::Event(Event::Connected) => self.connected = true,
                    Output::Event(Event::MediaAdded(m)) => self.mids.push((m.kind, m.mid)),
                    Output::Event(Event::RtpPacket(p)) => {
                        let mid = self.rtc.direct_api().stream_rx(&p.header.ssrc).unwrap().mid();
                        let kind = self.mids.iter().find(|m| m.1 == mid).unwrap().0;
                        self.got.push((kind, p.payload.to_vec()));
                    }
                    Output::Event(_) => {}
                }
            };
            if Instant::now() >= end || !self.rtc.is_alive() {
                return;
            }
            let here = self.socket.local_addr().unwrap();
            if let Ok(Ok((n, from))) = tokio::time::timeout_at(due.min(end).into(), self.socket.recv_from(&mut buffer)).await
                && let Ok(contents) = buffer[..n].try_into()
            {
                self.rtc.handle_input(Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source: from, destination: here, contents })).unwrap();
            }
            self.rtc.handle_input(Input::Timeout(Instant::now())).unwrap();
        }
    }

    async fn connect(&mut self) {
        let start = Instant::now();
        while !self.connected && start.elapsed() < Duration::from_secs(5) {
            self.run(Duration::from_millis(20)).await;
        }
        eprintln!("connected: {} after {:?}", self.connected, start.elapsed());
        assert!(self.connected);
        self.run(Duration::from_millis(50)).await;
    }

    fn send(&mut self, kind: MediaKind, number: u64, payload: &[u8]) {
        let mid = self.mids.iter().find(|m| m.0 == kind).unwrap().1;
        let wanted = self.rtc.media(mid).unwrap().remote_pts().to_vec();
        let pt = self.rtc.codec_config().params().iter().find(|p| wanted.contains(&p.pt()) && p.spec().format.packetization_mode != Some(0)).unwrap().pt();
        self.rtc.direct_api().stream_tx_by_mid(mid, None).unwrap().write_rtp(RtpWrite::new(pt, number.into(), number as u32 * 3000, Instant::now(), payload.to_vec()).marker(true));
    }

    fn pictures(&self) -> Vec<u8> {
        self.got.iter().filter(|g| g.0 == MediaKind::Video).map(|g| g.1[1]).collect()
    }
}

async fn http(url: &str, method: &str, token: &str, body: &str) -> String {
    let at: SocketAddr = url.trim_start_matches("http://").trim_end_matches("/whip").parse().unwrap();
    let mut s = TcpStream::connect(at).await.unwrap();
    s.write_all(format!("{method} /whip HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    let mut said = String::new();
    s.read_to_string(&mut said).await.unwrap();
    said
}

type Heard = Arc<Mutex<Vec<News>>>;

async fn relay(most: usize) -> (Relay, Heard) {
    let heard = Heard::default();
    let to = heard.clone();
    let relay = Relay::start(Options { stun: Vec::new(), most, own: 9, kbps: 6000, browser: false }, move |n| to.lock().unwrap().push(n)).await.unwrap();
    (relay, heard)
}

/// The stand-in for OBS, connected.
async fn source(relay: &Relay) -> Peer {
    let mut obs = Peer::new("127.0.0.1".parse().unwrap()).await;
    let (offer, pending) = obs.offer(Direction::SendOnly);
    let said = http(&relay.url, "POST", &relay.token, &offer).await;
    assert!(said.starts_with("HTTP/1.1 201") && said.contains("Location: "), "{said}");
    obs.rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(said.split_once("\r\n\r\n").unwrap().1).unwrap()).unwrap();
    obs.connect().await;
    obs
}

async fn watch(relay: &Relay, user: u64, sid: &str) -> Result<Peer, No> {
    let mut peer = Peer::new(own()).await;
    let (offer, pending) = peer.offer(Direction::RecvOnly);
    let answer = relay.watch(user, sid, &offer, false).await?;
    peer.rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&answer).unwrap()).unwrap();
    Ok(peer)
}

/// Ten pictures that start afresh every fifth, numbered from `from`, with sound beside them.
async fn play(obs: &mut Peer, from: u8, others: &mut [&mut Peer]) {
    for n in from..from + 10 {
        let number = obs.number;
        obs.number += 1;
        obs.send(MediaKind::Video, number, &[if n % 5 == 0 { 0x67 } else { 0x41 }, n, 1, 2]);
        obs.send(MediaKind::Audio, number, &[9, n]);
        obs.run(Duration::from_millis(10)).await;
        for o in others.iter_mut() {
            o.run(Duration::from_millis(5)).await;
        }
    }
    for o in others.iter_mut() {
        o.run(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_reaches_all_who_watch() {
    let (relay, heard) = relay(4).await;
    relay.keep(HashSet::from([1, 2]));
    let mut obs = source(&relay).await;
    let (mut one, mut two) = (watch(&relay, 1, "a").await.unwrap(), watch(&relay, 2, "a").await.unwrap());
    tokio::join!(one.connect(), two.connect());
    // Whoever comes amid a picture's group gets nothing of it that can't be shown.
    play(&mut obs, 3, &mut [&mut one, &mut two]).await;
    assert_eq!(one.pictures(), (5..13).collect::<Vec<u8>>());
    assert_eq!(two.pictures(), one.pictures());
    assert_eq!(one.got.iter().filter(|g| g.0 == MediaKind::Audio).count(), 10);
    assert!(heard.lock().unwrap().contains(&News::Sending { direct: 2, server: false }));

    // One leaves the room: it ends for them alone.
    relay.keep(HashSet::from([2]));
    one.run(Duration::from_millis(200)).await;
    two.got.clear();
    one.got.clear();
    play(&mut obs, 20, &mut [&mut two]).await;
    assert_eq!(two.pictures().len(), 10);
    assert!(one.got.is_empty());
    assert_eq!(heard.lock().unwrap().last(), Some(&News::Sending { direct: 1, server: false }));

    // Someone who comes once the numbers have gone round.
    relay.keep(HashSet::from([2, 3]));
    let mut three = watch(&relay, 3, "a").await.unwrap();
    three.connect().await;
    play(&mut obs, 30, &mut [&mut three]).await;
    assert_eq!(three.pictures(), (30..40).collect::<Vec<u8>>());

    // OBS started anew, with other numbers: whoever watched goes on.
    assert!(http(&relay.url, "DELETE", &relay.token, "").await.starts_with("HTTP/1.1 200"));
    let mut obs = source(&relay).await;
    two.run(Duration::from_millis(50)).await;
    two.got.clear();
    play(&mut obs, 40, &mut [&mut two]).await;
    assert_eq!(two.pictures(), (40..50).collect::<Vec<u8>>(), "after OBS came back");
}

#[tokio::test(flavor = "multi_thread")]
async fn who_may_not() {
    let (relay, _) = relay(4).await;
    let offer = Peer::new(own()).await.offer(Direction::RecvOnly).0;
    assert_eq!(relay.watch(1, "a", &offer, false).await, Err(No::Stranger));
    relay.keep((1..9).collect());
    assert_eq!(relay.watch(1, "a", "hello", false).await, Err(No::Odd));
    for sid in ["a", "b", "c", "c"] {
        assert!(relay.watch(1, sid, &offer, false).await.is_ok(), "{sid}");
    }
    // No more for one person, though there is room for another.
    assert_eq!(relay.watch(1, "d", &offer, false).await, Err(No::Full));
    assert!(relay.watch(2, "a", &offer, false).await.is_ok());
    assert_eq!(relay.watch(3, "a", &offer, false).await, Err(No::Full));
    relay.keep((1..10).collect());
    assert!(relay.watch(9, "a", &offer, false).await.is_ok(), "one's own takes nobody's place");
    // Whoever can't get it from the server is let in all the same, but no more often than others.
    assert!(relay.watch(4, "a", &offer, true).await.is_ok());
    assert_eq!(relay.watch(1, "d", &offer, true).await, Err(No::Full));
    relay.leave(4, "a");
    relay.leave(1, "b");
    assert!(relay.watch(3, "a", &offer, false).await.is_ok());
    // And everyone, once the server can't be reached from here to pass it on.
    assert_eq!(relay.watch(5, "a", &offer, false).await, Err(No::Full));
    relay.most(64);
    assert!(relay.watch(5, "a", &offer, false).await.is_ok());
    for (method, token, status) in [("POST", "guess", "403"), ("DELETE", "", "403"), ("GET", relay.token.as_str(), "405"), ("POST", relay.token.as_str(), "400")] {
        assert!(http(&relay.url, method, token, "no offer").await.starts_with(&format!("HTTP/1.1 {status}")), "{method}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn over_the_server_as_well_while_someone_needs_it() {
    let (relay, heard) = relay(4).await;
    let mut obs = source(&relay).await;
    let mut server = Peer::new(own()).await;
    let offer = relay.offer_server().await.unwrap();
    let answer = server.rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&offer).unwrap()).unwrap();
    relay.server_said(&answer.to_sdp_string());
    server.connect().await;
    play(&mut obs, 0, &mut [&mut server]).await;
    assert_eq!(server.pictures(), (0..10).collect::<Vec<u8>>());
    assert_eq!(heard.lock().unwrap().last(), Some(&News::Sending { direct: 0, server: true }));
    relay.leave_server();
    server.run(Duration::from_millis(100)).await;
    server.got.clear();
    play(&mut obs, 10, &mut [&mut server]).await;
    assert!(server.got.is_empty());
    assert!(!heard.lock().unwrap().contains(&News::ServerLost), "it was ended, not lost");
    // And again, for the next who needs it.
    let mut server = Peer::new(own()).await;
    let offer = relay.offer_server().await.unwrap();
    let answer = server.rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&offer).unwrap()).unwrap();
    relay.server_said(&answer.to_sdp_string());
    server.connect().await;
    play(&mut obs, 20, &mut [&mut server]).await;
    assert_eq!(server.pictures(), (20..30).collect::<Vec<u8>>());
    assert!(!heard.lock().unwrap().contains(&News::ServerLost));
    relay.leave_server();
    // An answer that is none is told of, so that it can be tried again.
    relay.offer_server().await.unwrap();
    relay.server_said("no");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(heard.lock().unwrap().last(), Some(&News::ServerLost));
}
