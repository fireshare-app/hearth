//! The connection the text rooms and everything live about them come over. One for each
//! server, which reconnects by itself until it is dropped.
use crate::address::Address;
use crate::net::{self, Leads};
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

/// The server pings every 20 seconds, so nothing at all for this long is a dead line.
const SILENCE: Duration = Duration::from_secs(50);
const MOST: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Connected; the server's "hello" follows as a Message.
    Online,
    /// Not connected, and trying again. `blocked`: the server was reached, but whatever is in
    /// front of it takes the WebSocket out of the request.
    Offline { blocked: bool },
    Message(Value),
    /// The server no longer knows this device. It is over.
    SignedOut,
    /// This account may not use the rooms, or they are off. It is over.
    NoRooms,
}

enum Ended {
    SignedOut,
    NoRooms,
    /// After a connection that worked, so the next try comes quickly.
    Dropped,
    Failed,
    /// The server was asked for a WebSocket by something that left that part out.
    Blocked,
    /// Nobody holds the connection any more.
    Unwanted,
}

/// Only what the interface has a use for sending goes to the server.
fn may_send(v: &Value) -> bool {
    matches!(v["type"].as_str(), Some("send" | "edit" | "delete" | "react" | "pin" | "read" | "typing" | "status" | "idle" | "mod" | "voice" | "watch" | "signal"))
}

pub struct Rooms {
    out: mpsc::Sender<Value>,
    task: tokio::task::JoinHandle<()>,
}

impl Rooms {
    pub fn connect(address: Address, token: String, events: impl Fn(Event) + Send + Sync + 'static) -> Rooms {
        let (out, mut inbox) = mpsc::channel(64);
        let task = tokio::spawn(async move {
            let mut tries = 0u32;
            loop {
                let ended = once(&address, &token, &mut inbox, &events).await;
                let blocked = matches!(ended, Ended::Blocked);
                match ended {
                    Ended::SignedOut => return events(Event::SignedOut),
                    Ended::NoRooms => return events(Event::NoRooms),
                    Ended::Unwanted => return,
                    Ended::Dropped => tries = 0,
                    Ended::Failed | Ended::Blocked => tries += 1,
                }
                events(Event::Offline { blocked });
                // What was typed while offline isn't sent later as if it were new.
                while inbox.try_recv().is_ok() {}
                // Spread out, so everyone doesn't come back to a restarted server at once.
                let most = 1000 * 2u64.pow(tries.min(5));
                let pause = rand::rng().random_range(most / 2..=most);
                sleep(Duration::from_millis(pause)).await;
            }
        });
        Rooms { out, task }
    }

    /// False when it can't be sent now.
    pub fn send(&self, message: Value) -> bool {
        may_send(&message) && self.say(message)
    }

    /// What the app itself has to say, not the interface.
    pub(crate) fn say(&self, message: Value) -> bool {
        self.out.try_send(message).is_ok()
    }
}

impl Drop for Rooms {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn once(address: &Address, token: &str, inbox: &mut mpsc::Receiver<Value>, events: &(impl Fn(Event) + Send + Sync)) -> Ended {
    let connecting = async {
        let url = address.join_socket("/_hearth/").ok()?;
        let host = url.host_str()?.to_string();
        let port = url.port_or_known_default()?;
        let mut request = url.as_str().into_client_request().ok()?;
        let mut auth = http::HeaderValue::from_str(&format!("Bearer {token}")).ok()?;
        auth.set_sensitive(true);
        request.headers_mut().insert(http::header::AUTHORIZATION, auth);
        request.headers_mut().insert(http::header::USER_AGENT, http::HeaderValue::from_static(net::AGENT));
        let places = net::resolve(&host, port, Leads::to(address)).await.ok()?;
        let tcp = TcpStream::connect(&places[..]).await.ok()?;
        let _ = tcp.set_nodelay(true);
        let config = WebSocketConfig::default().max_message_size(Some(MOST)).max_frame_size(Some(MOST));
        Some(tokio_tungstenite::client_async_tls_with_config(request, tcp, Some(config), None).await)
    };
    let mut ws = match timeout(Duration::from_secs(20), connecting).await {
        Ok(Some(Ok((ws, _)))) => ws,
        Ok(Some(Err(WsError::Http(answer)))) => return match answer.status().as_u16() {
            401 => Ended::SignedOut,
            403 | 404 => Ended::NoRooms,
            // Upgrade Required: a proxy that doesn't pass WebSockets on, as Nginx Proxy Manager
            // does until it is told to.
            426 => Ended::Blocked,
            _ => Ended::Failed,
        },
        _ => return Ended::Failed,
    };
    events(Event::Online);
    loop {
        tokio::select! {
            out = inbox.recv() => {
                let Some(out) = out else {
                    let _ = timeout(Duration::from_secs(2), ws.close(None)).await;
                    return Ended::Unwanted;
                };
                if !matches!(timeout(Duration::from_secs(10), ws.send(Message::text(out.to_string()))).await, Ok(Ok(()))) {
                    return Ended::Dropped;
                }
            }
            come = timeout(SILENCE, ws.next()) => match come {
                Ok(Some(Ok(Message::Text(text)))) => {
                    // The interface tells what is for it by the type; nothing without one is.
                    if let Ok(v) = serde_json::from_str::<Value>(&text) && v["type"].is_string() {
                        events(Event::Message(v));
                    }
                }
                Ok(Some(Ok(Message::Close(frame)))) => return closed(frame),
                Ok(Some(Ok(_))) => {}
                _ => return Ended::Dropped,
            }
        }
    }
}

fn closed(frame: Option<CloseFrame>) -> Ended {
    match frame.map(|f| u16::from(f.code)) {
        Some(4401) => Ended::SignedOut,
        Some(4403) => Ended::NoRooms,
        // Too many connections, or too much on one: waiting longer each time is the way.
        Some(4429) => Ended::Failed,
        _ => Ended::Dropped,
    }
}

/// An error in the shape the server's own have, for what never got to it.
pub fn not_sent(nonce: Option<&str>) -> Value {
    json!({"type": "error", "code": "offline", "text": "Not sent: the server can't be reached.", "nonce": nonce})
}
