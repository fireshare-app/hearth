//! A server that means harm, or is broken: what it can get the app to do.
use fireshare_core::address::Address;
use fireshare_core::api::Api;
use fireshare_core::cards::Cards;
use fireshare_core::pages::Pages;
use fireshare_core::rooms::{Event, Rooms};
use fireshare_core::{media, net};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Answers every connection with `reply`, and keeps what it was sent.
async fn server(reply: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static) -> (Address, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (kept, reply) = (seen.clone(), Arc::new(reply));
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let (kept, reply) = (kept.clone(), reply.clone());
            tokio::spawn(async move {
                let mut buf = vec![0; 16 * 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let asked = String::from_utf8_lossy(&buf[..n]).to_string();
                let answer = reply(&asked);
                kept.lock().unwrap().push(asked);
                let _ = s.write_all(&answer).await;
                let _ = s.shutdown().await;
            });
        }
    });
    (address, seen)
}

fn answer(status: &str, headers: &str, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).into_bytes()
}

#[tokio::test]
async fn a_redirect_never_takes_the_token_along() {
    let (other, at_other) = server(|_| answer("200 OK", "content-type: video/mp4\r\n", "video")).await;
    let to = format!("location: {}/secret\r\n", other.origin());
    let (first, _) = server(move |_| answer("302 Found", &to, "")).await;
    let api = Api::new(first).unwrap();
    // An API call goes nowhere else at all.
    let e = api.ask("fsd_token", "GET", "/api/videos", &[], None).await.unwrap_err();
    assert_eq!(e.code, "moved", "{e}");
    assert!(at_other.lock().unwrap().is_empty());
    // Media may, without the token or anything else about where it came from.
    let got = media::get(&api, "fsd_token", "/_content/video/a.mp4", Some("bytes=0-")).await;
    assert!(got.is_err()); // whole and not the part that was asked for
    let seen = at_other.lock().unwrap().join("\n").to_lowercase();
    assert!(seen.contains("get /secret"), "{seen}");
    assert!(!seen.contains("authorization") && !seen.contains("fsd_") && !seen.contains("cookie") && !seen.contains("referer"), "{seen}");
}

#[tokio::test]
async fn why_something_was_refused_is_passed_on() {
    for (body, says) in [(r#"{"error": "No."}"#, "No."), (r#"{"message": "The video ends at 0:42.", "code": "invalid"}"#, "The video ends at 0:42."), ("{}", "The server had a problem (error 400).")] {
        let (at, _) = server(move |_| answer("400 Bad Request", "content-type: application/json\r\n", body)).await;
        let e = Api::new(at).unwrap().ask("fsd_token", "POST", "/api/video/a/moments", &[], None).await.unwrap_err();
        assert_eq!((e.code, e.text.as_str()), ("invalid", says));
    }
}

/// A server that keeps its files in a bucket, which answers with `status` and `head`.
async fn with_bucket(status: &'static str, head: &'static str) -> Api {
    let (bucket, _) = server(move |_| answer(status, head, "part")).await;
    let to = format!("location: {}/b/videos/a/original.mp4?X-Amz-Signature=1\r\n", bucket.origin());
    let (first, _) = server(move |_| answer("302 Found", &to, "")).await;
    Api::new(first).unwrap()
}

#[tokio::test]
async fn files_in_a_bucket_play() {
    let path = "/_content/video/a.mp4";
    for head in ["content-type: video/mp4\r\ncontent-range: bytes 0-3/4\r\n", "content-type: binary/octet-stream\r\ncontent-range: bytes 0-3/4\r\n", "content-range: bytes 0-3/4\r\n"] {
        let api = with_bucket("206 Partial Content", head).await;
        for _ in 0..2 {
            let got = media::get(&api, "fsd_t", path, Some("bytes=0-")).await.unwrap();
            assert_eq!((got.status, got.body.as_slice()), (206, &b"part"[..]));
            assert_eq!((got.headers["content-type"].as_bytes(), got.headers["content-range"].as_bytes()), (&b"video/mp4"[..], &b"bytes 0-3/4"[..]));
        }
    }
    // A page is no video, whatever its name says.
    let api = with_bucket("206 Partial Content", "content-type: text/html\r\n").await;
    assert_eq!(media::get(&api, "fsd_t", path, Some("bytes=0-")).await.err().unwrap().code, "type");
    // A bucket that refuses says nothing about the sign-in.
    let api = with_bucket("401 Unauthorized", "content-type: application/json\r\n").await;
    assert_eq!(media::get(&api, "fsd_t", path, Some("bytes=0-")).await.err().unwrap().code, "bucket");
}

#[tokio::test]
async fn a_bucket_can_be_behind_the_servers_own_name() {
    let (a, _) = server(|asked| match asked.starts_with("GET /b/") {
        true => answer("200 OK", "content-type: image/png\r\n", "png"),
        false => answer("302 Found", "location: /b/original.png\r\n", ""),
    }).await;
    let api = Api::new(a).unwrap();
    assert_eq!(media::get(&api, "fsd_t", "/api/image?id=a", None).await.unwrap().body, b"png");
    let (a, _) = server(|_| answer("302 Found", "location: /api/image?again\r\n", "")).await;
    assert_eq!(media::get(&Api::new(a).unwrap(), "fsd_t", "/api/image?id=a", None).await.err().unwrap().code, "redirect");
}

#[tokio::test]
async fn a_public_server_cannot_point_the_app_into_the_home() {
    // An address in numbers, so nothing is looked up.
    let public = Address::parse("https://93.184.215.14").unwrap();
    for to in ["https://192.168.1.1/", "https://127.0.0.1/", "https://[::1]/", "https://[::ffff:10.0.0.1]/", "https://localhost/", "https://169.254.169.254/",
               "https://router.local/", "http://example.com/", "file:///etc/passwd", "https://a@example.com/"] {
        assert!(net::elsewhere(&public, &to.parse().unwrap(), false).await.is_err(), "{to}");
    }
    // A public name that leads to a private address is found out when it is looked up.
    assert!(net::resolve("localhost", 80, net::Leads::PublicOnly).await.is_err());
    assert!(net::resolve("93.184.215.14", 80, net::Leads::PrivateOnly).await.is_err());
}

#[tokio::test]
async fn only_media_comes_through_as_media() {
    for kind in ["text/html", "image/svg+xml", "application/javascript"] {
        let head = format!("content-type: {kind}\r\n");
        let (a, _) = server(move |_| answer("200 OK", &head, "<script>alert(1)</script>")).await;
        let e = media::get(&Api::new(a).unwrap(), "fsd_t", "/_content/derived/x/thumbnail", None).await.err().unwrap();
        assert_eq!(e.code, "type");
    }
    let (a, seen) = server(|_| answer("200 OK", "content-type: image/png\r\nset-cookie: a=b\r\naccess-control-allow-origin: *\r\nx-own: 1\r\n", "png")).await;
    let api = Api::new(a).unwrap();
    let got = media::get(&api, "fsd_t", "/_content/derived/x/thumbnail", None).await.unwrap();
    let names: Vec<_> = got.headers.keys().map(|k| k.as_str()).collect();
    assert!(!names.iter().any(|n| ["set-cookie", "access-control-allow-origin", "x-own"].contains(n)), "{names:?}");
    assert_eq!(got.headers["x-content-type-options"], "nosniff");
    let before = seen.lock().unwrap().len();
    for path in ["/api/app/me", "/_hearth/", "//evil.example/_content/", "/_content/../api/app/me", "/_content/a#b"] {
        assert!(media::get(&api, "fsd_t", path, None).await.is_err(), "{path}");
    }
    assert_eq!(seen.lock().unwrap().len(), before);
}

#[tokio::test]
async fn a_link_in_a_room_cannot_send_the_app_home() {
    const PAGE: &str = r#"<meta property="og:type" content="video"><meta property="og:title" content="Ace"><meta property="og:image" content="https://x.example/_content/derived/abcdef123/poster.jpg">"#;
    let (a, seen) = server(|asked| if asked.starts_with("GET /w/") { answer("200 OK", "content-type: text/html; charset=utf-8\r\n", PAGE) } else { answer("200 OK", "content-type: image/png\r\n", "png") }).await;
    let link = format!("{}/watch/abcdef123?t=4", a.origin());
    // Not when only the link says so, and not under another name for the same.
    let cards = Cards::new();
    for link in [link.as_str(), "https://127.0.0.1/w/abcdef123", "https://[::1]/w/abcdef123", "https://192.168.1.1/w/abcdef123", "https://8.8.8.8/w/abcdef123", "https://nas.local/w/abcdef123", "https://localhost/w/abcdef123"] {
        assert!(cards.get(link, &[]).await.is_err(), "{link}");
    }
    assert!(seen.lock().unwrap().is_empty());
    // A server someone signed in to may be at home. It gets no token along all the same.
    let card = cards.get(&link, std::slice::from_ref(&a)).await.unwrap();
    assert_eq!((card.kind, card.title.as_str()), ("video", "Ace"));
    assert_eq!(cards.picture(&card.picture).await.unwrap().body, b"png");
    assert_eq!(cards.picture("nothing").await.err().unwrap().code, "gone");
    cards.get(&link, std::slice::from_ref(&a)).await.unwrap();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.iter().map(|s| s.split(' ').nth(1).unwrap()).collect::<Vec<_>>(), ["/w/abcdef123", "/_content/derived/abcdef123/poster.jpg"]);
    assert!(!seen.iter().any(|s| s.to_lowercase().contains("authorization") || s.to_lowercase().contains("cookie")));
    // Nor where a stranger's page would have it go on to, though its own name leads home as well.
    let to = "https://192.168.1.1/".parse().unwrap();
    assert!(net::elsewhere(&a, &to, false).await.is_ok() && net::elsewhere(&a, &to, true).await.is_err());
}

#[tokio::test]
async fn a_preview_is_never_of_something_at_home() {
    let (a, seen) = server(|_| answer("200 OK", "content-type: text/html\r\n", r#"<meta property="og:title" content="Router"><meta name="description" content="At home">"#)).await;
    let pages = Pages::new();
    let port = a.origin().rsplit(':').next().unwrap().to_string();
    for link in [a.origin(), format!("https://localhost:{port}/"), format!("http://localtest.me:{port}/")] {
        assert_eq!(pages.get(&link).await.unwrap_err().code, "no_card", "{link}");
    }
    for link in ["https://127.0.0.1/", "https://[::1]/", "https://192.168.1.1/", "https://169.254.169.254/latest/meta-data/", "https://nas.local/", "https://user:pass@example.com/", "file:///etc/passwd", "x"] {
        assert_eq!(pages.get(link).await.unwrap_err().code, "no_card", "{link}");
    }
    assert!(seen.lock().unwrap().is_empty());
    // Only what a preview gave out can be asked for.
    assert_eq!(pages.media("https://example.com/", None).await.err().unwrap().code, "gone");
}

#[tokio::test]
async fn an_endless_or_odd_answer_ends() {
    let (a, _) = server(|_| b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 99999999999\r\n\r\n{".to_vec()).await;
    let e = Api::new(a).unwrap().ask("fsd_t", "GET", "/api/videos", &[], None).await.unwrap_err();
    assert_eq!(e.text, "The server's answer was too large.");
    // A page from something in front of the server isn't shown as if it were a message.
    let (a, _) = server(|_| answer("502 Bad Gateway", "content-type: text/html\r\n", "<html>nginx</html>")).await;
    let e = Api::new(a).unwrap().ask("fsd_t", "GET", "/api/videos", &[], None).await.unwrap_err();
    assert!(e.text.contains("isn't answering"), "{e}");
    let (a, _) = server(|_| answer("200 OK", "content-type: text/html\r\n", "<html>")).await;
    assert_eq!(Api::new(a).unwrap().info().await.unwrap_err().code, "not_fireshare");
    let (a, _) = server(|_| answer("200 OK", "content-type: application/json\r\n", r#"{"fireshare":true,"api":2,"name":"x","hearth":"on","voice":true}"#)).await;
    assert_eq!(Api::new(a).unwrap().info().await.unwrap_err().code, "old_app");
    // A newer one says whether it still works with this app.
    for (oldest, fits) in [("1", true), ("2", false), ("\"1\"", false)] {
        let body = format!(r#"{{"fireshare":true,"api":2,"api_oldest":{oldest},"name":"x","hearth":"on","voice":true}}"#);
        let (a, _) = server(move |_| answer("200 OK", "content-type: application/json\r\n", &body)).await;
        assert_eq!(Api::new(a).unwrap().info().await.is_ok(), fits, "{oldest}");
    }
    let (a, _) = server(|_| answer("200 OK", "content-type: application/json\r\n", r#"{"fireshare":true,"api":0,"name":"x","hearth":"on","voice":true}"#)).await;
    assert_eq!(Api::new(a).unwrap().info().await.unwrap_err().code, "old_server");
    // One whose owner turned the app off, and one from before there was a Hearth.
    let (a, _) = server(|_| answer("200 OK", "content-type: application/json\r\n", r#"{"fireshare":true,"api":1,"name":"x","hearth":"off","voice":false}"#)).await;
    assert_eq!(Api::new(a).unwrap().info().await.unwrap_err().code, "hearth_off");
    let (a, _) = server(|_| answer("200 OK", "content-type: application/json\r\n", r#"{"fireshare":true,"api":1,"name":"x","rooms":true,"voice":true}"#)).await;
    assert_eq!(Api::new(a).unwrap().info().await.unwrap_err().code, "not_fireshare");
}

#[tokio::test]
async fn a_servers_picture_is_a_picture() {
    let long = format!("data:image/webp;base64,{}", "A".repeat(200_000));
    for (said, kept) in [("data:image/webp;base64,UklGRg==", true), ("data:image/svg+xml;base64,PHN2Zz4=", false), ("https://elsewhere.example/a.webp", false),
                         ("data:image/webp;base64,", false), ("data:image/webp;base64,AA')", false), (long.as_str(), false)] {
        let body = format!(r#"{{"fireshare":true,"api":1,"name":"x","hearth":"on","voice":true,"picture":"{said}"}}"#);
        let (a, _) = server(move |_| answer("200 OK", "content-type: application/json\r\n", &body)).await;
        assert_eq!(Api::new(a).unwrap().info().await.unwrap().picture.is_some(), kept, "{}", &said[..said.len().min(40)]);
    }
}

#[tokio::test]
async fn the_rooms_end_when_the_server_says_so() {
    for (status, event) in [("401 Unauthorized", Event::SignedOut), ("403 Forbidden", Event::NoRooms)] {
        let (a, seen) = server(move |_| answer(status, "", "")).await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let rooms = Rooms::connect(a, "fsd_t".into(), move |e| { let _ = tx.send(e); });
        assert_eq!(rx.recv().await, Some(event));
        let asked = seen.lock().unwrap()[0].to_lowercase();
        assert!(asked.contains("authorization: bearer fsd_t") && !asked.contains("origin:"), "{asked}");
        assert!(!rooms.send(serde_json::json!({"type": "nonsense"})));
    }
}

#[tokio::test]
async fn a_proxy_that_blocks_websockets_is_told_from_a_server_that_is_down() {
    for (status, blocked) in [("426 Upgrade Required", true), ("502 Bad Gateway", false), ("200 OK", false)] {
        let (a, _) = server(move |_| answer(status, "", "")).await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let _rooms = Rooms::connect(a, "fsd_t".into(), move |e| { let _ = tx.send(e); });
        // And again: it goes on trying, for when it was set right.
        for _ in 0..2 {
            assert_eq!(rx.recv().await, Some(Event::Offline { blocked }), "{status}");
        }
    }
}
