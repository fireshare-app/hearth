//! The way in for the sharing program, on this PC only. OBS sends by WHIP: one request that
//! offers, and one that ends it. This is as much of a web server as that takes.
use crate::Ask;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

const MOST: usize = 64 * 1024;

pub async fn serve(listener: TcpListener, token: String, asks: mpsc::UnboundedSender<Ask>) {
    while let Ok((stream, from)) = listener.accept().await {
        if from.ip().is_loopback() {
            let (token, asks) = (token.clone(), asks.clone());
            tokio::spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(10), one(stream, &token, &asks)).await;
            });
        }
    }
}

async fn one(mut stream: TcpStream, token: &str, asks: &mpsc::UnboundedSender<Ask>) -> std::io::Result<()> {
    let mut got = Vec::new();
    let head = loop {
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if got.len() > MOST || stream.read_buf(&mut got).await? == 0 {
            return Ok(());
        }
    };
    let text = String::from_utf8_lossy(&got[..head]).into_owned();
    let header = |name: &str| text.lines().skip(1).find_map(|l| {
        let (n, v) = l.split_once(':')?;
        n.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    });
    let mut first = text.split_whitespace();
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    // Any page open in a browser on this PC can send a request here, and none knows this.
    let allowed = header("authorization") == Some(&format!("Bearer {token}")) && path.starts_with("/whip");
    let (status, more, body) = match method {
        _ if !allowed => ("403 Forbidden", "", String::new()),
        "POST" => {
            let long: usize = header("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
            if long > MOST {
                return Ok(());
            }
            if header("expect").is_some() {
                stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
            }
            while got.len() < head + long {
                if stream.read_buf(&mut got).await? == 0 {
                    return Ok(());
                }
            }
            let (tx, rx) = oneshot::channel();
            let _ = asks.send(Ask::Source { offer: String::from_utf8_lossy(&got[head..head + long]).into_owned(), answer: tx });
            match rx.await {
                Ok(Some(answer)) => ("201 Created", "Location: /whip/one\r\nContent-Type: application/sdp\r\n", answer),
                _ => ("400 Bad Request", "", String::new()),
            }
        }
        "DELETE" => {
            let _ = asks.send(Ask::SourceOver);
            ("200 OK", "", String::new())
        }
        _ => ("405 Method Not Allowed", "", String::new()),
    };
    stream.write_all(format!("HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await?;
    stream.shutdown().await
}
