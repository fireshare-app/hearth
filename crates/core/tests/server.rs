//! Against a running Fireshare with rooms on. Skipped without one:
//!   FIRESHARE_TEST_SERVER=http://127.0.0.1:18080 FIRESHARE_TEST_LOGIN=name:password \
//!   FIRESHARE_TEST_VIDEO=/some/clip.mp4 cargo test -p fireshare-core --test server
use fireshare_core::address::Address;
use fireshare_core::api::{Api, SignIn};
use fireshare_core::rooms::{Event, Rooms};
use fireshare_core::{media, upload};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

fn setup() -> Option<(Api, String, String)> {
    let server = std::env::var("FIRESHARE_TEST_SERVER").ok()?;
    let login = std::env::var("FIRESHARE_TEST_LOGIN").ok()?;
    let (name, password) = login.split_once(':')?;
    Some((Api::new(Address::parse(&server).unwrap()).unwrap(), name.into(), password.into()))
}

async fn token(api: &Api, name: &str, password: &str) -> String {
    match api.sign_in(name, password, "test").await.unwrap() {
        SignIn::Done { token, .. } => token,
        SignIn::NeedsCode { .. } => panic!("the test account has two-factor on"),
    }
}

async fn next(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Event>, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(Event::Message(v)) = rx.recv().await && v["type"] == kind {
                return v;
            }
        }
    }).await.unwrap_or_else(|_| panic!("no {kind} came"))
}

fn listen(api: &Api, token: &str) -> (Rooms, tokio::sync::mpsc::UnboundedReceiver<Event>) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    (Rooms::connect(api.address.clone(), token.into(), move |e| { let _ = tx.send(e); }), rx)
}

#[tokio::test]
async fn an_evening_on_a_server() {
    let Some((api, name, password)) = setup() else { return eprintln!("skipped: no server") };
    let info = api.info().await.unwrap();
    assert_eq!(info.hearth, "on", "{info:?}");
    assert_eq!(api.sign_in(&name, "wrong", "test").await.err().unwrap().code, "refused");
    let admin = token(&api, &name, &password).await;

    // An invite, and someone new with it.
    let made = api.ask(&admin, "POST", "/api/app/invites", &[], Some(&json!({"max_uses": 1, "days": 1}))).await.unwrap();
    let code = made["code"].as_str().unwrap();
    let link = format!("{}/join#{code}", api.address.origin());
    let invite = fireshare_core::address::invite(&link).unwrap();
    assert_eq!(invite.server, api.address);
    assert_eq!(api.look(code).await.unwrap()["server"], info.name.as_str());
    let friend_name = format!("friend{}", std::process::id());
    let SignIn::Done { token: friend, me } = api.accept(code, &friend_name, "a long password 1", "", "test").await.unwrap() else { panic!() };
    assert_eq!(me["username"], friend_name.as_str());
    assert_eq!(api.accept(code, "another", "a long password 1", "", "test").await.err().unwrap().code, "gone");

    // Talking.
    let rooms = api.ask(&admin, "GET", "/api/rooms", &[], None).await.unwrap();
    let room = match rooms["rooms"].as_array().unwrap().iter().find(|r| r["kind"] == "text") {
        Some(r) => r["id"].as_u64().unwrap(),
        None => {
            let all = api.ask(&admin, "POST", "/api/rooms", &[], Some(&json!({"kind": "text", "name": "general"}))).await.unwrap();
            all["rooms"][0]["id"].as_u64().unwrap()
        }
    };
    let (one, mut at_one) = listen(&api, &admin);
    let (_two, mut at_two) = listen(&api, &friend);
    next(&mut at_one, "hello").await;
    next(&mut at_two, "hello").await;
    assert!(one.send(json!({"type": "send", "room": room, "text": "hi", "nonce": "n1"})));
    assert_eq!(next(&mut at_one, "message").await["nonce"], "n1");
    assert_eq!(next(&mut at_two, "message").await["message"]["text"], "hi");

    // Looking at a clip, a part at a time.
    let videos = api.ask(&admin, "GET", "/api/videos", &[("sort".into(), "updated_at desc".into())], None).await.unwrap();
    if let Some(v) = videos["videos"].as_array().unwrap().first() {
        let (id, ext) = (v["video_id"].as_str().unwrap(), v["extension"].as_str().unwrap());
        let got = media::get(&api, &admin, &format!("/_content/video/{id}{ext}"), Some("bytes=0-")).await.unwrap();
        assert_eq!((got.status, got.headers["content-type"].to_str().unwrap()), (206, "video/mp4"));
        assert!(got.headers["content-range"].to_str().unwrap().starts_with("bytes 0-"));
        assert!(!got.body.is_empty() && got.body.len() <= 4 * 1024 * 1024);
    }

    // Signing out ends everything of that device within moments.
    api.sign_out(&friend).await.unwrap();
    assert_eq!(api.ask(&friend, "GET", "/api/videos", &[], None).await.unwrap_err().code, "signed_out");
    tokio::time::timeout(Duration::from_secs(5), async { while at_two.recv().await != Some(Event::SignedOut) {} }).await.unwrap();
    api.sign_out(&admin).await.unwrap();
}

#[tokio::test]
async fn an_upload_that_was_cut_off_carries_on() {
    let (Some((api, name, password)), Ok(clip)) = (setup(), std::env::var("FIRESHARE_TEST_VIDEO")) else { return eprintln!("skipped: no server or clip") };
    let admin = token(&api, &name, &password).await;
    let clip = std::path::PathBuf::from(clip);
    let size = std::fs::metadata(&clip).unwrap().len();
    let seen = Arc::new(AtomicU64::new(0));
    let progress: upload::Progress = { let seen = seen.clone(); Arc::new(move |n| { seen.fetch_max(n, Ordering::Relaxed); }) };
    let details = upload::Details { title: Some("Cut off".into()), ..Default::default() };
    {
        // The app is closed once some of it is there.
        let (api, admin, clip, details, progress) = (api.clone(), admin.clone(), clip.clone(), details.clone(), progress.clone());
        let going = tokio::spawn(async move { upload::send(&api, &admin, &clip, &details, progress).await });
        while seen.load(Ordering::Relaxed) < size * 6 / 10 && !going.is_finished() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        assert!(!going.is_finished(), "too quick to cut off: {:?}", going.await);
        going.abort();
    }
    let first = Arc::new(AtomicU64::new(u64::MAX));
    let progress: upload::Progress = { let first = first.clone(); Arc::new(move |n| { first.fetch_min(n, Ordering::Relaxed); }) };
    upload::send(&api, &admin, &clip, &details, progress).await.unwrap();
    assert!(first.load(Ordering::Relaxed) > 0, "it began again from nothing");
    // The same one again is said to be there already.
    let again = upload::send(&api, &admin, &clip, &details, Arc::new(|_| ())).await.unwrap_err();
    assert_eq!(again.code, "conflict", "{again}");
    // And can be known without sending it.
    assert!(upload::known(&api, &admin, &clip, true).await.unwrap().is_some());
    api.sign_out(&admin).await.unwrap();
}
