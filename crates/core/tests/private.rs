//! Private messages between whole apps, through a running Fireshare that has them on. Skipped
//! without one: the same variables as for `server`. The account in them is an administrator's.
//! With FIRESHARE_TEST_FILES, the server's folder for files of private messages, it also looks at
//! what is kept there, and spoils some of it.
use fireshare_core::Result;
use fireshare_core::address::Address;
use fireshare_core::api::{Api, SignIn};
use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::Secrets;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default, Clone)]
struct Kept(Arc<Mutex<HashMap<String, String>>>);
impl Secrets for Kept {
    fn get(&self, id: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }
    fn set(&self, id: &str, token: &str) -> Result<()> {
        self.0.lock().unwrap().insert(id.into(), token.into());
        Ok(())
    }
    fn remove(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

/// One PC with the app on it, signed in.
struct Pc { app: Option<Arc<App>>, data: PathBuf, secrets: Kept, server: String }

impl Pc {
    async fn new(address: &str, name: &str, password: &str) -> Pc {
        let data = std::env::temp_dir().join(format!("hearth-private-{:x}", rand::random::<u64>()));
        let mut pc = Pc { app: None, data, secrets: Kept::default(), server: String::new() };
        pc.start();
        let done = pc.call("sign_in", json!({"address": address, "plain_ok": true, "username": name, "password": password})).await.unwrap();
        pc.server = done["server"]["id"].as_str().unwrap().into();
        pc.connect().await;
        pc
    }

    fn start(&mut self) {
        let places = Places { helper: PathBuf::new(), data: self.data.clone(), obs: None };
        self.app = Some(App::new(&self.data, "Test", Box::new(self.secrets.clone()), places, Arc::new(|_: &str, _: Value| ())));
    }

    async fn connect(&self) {
        self.on("rooms_open", json!({})).await.unwrap();
        self.until("private messages", |s| s["device"].is_u64()).await;
    }

    async fn call(&self, what: &str, a: Value) -> Result<Value> {
        self.app.as_ref().unwrap().call(what, a).await
    }

    async fn on(&self, what: &str, mut a: Value) -> Result<Value> {
        a["server"] = self.server.clone().into();
        self.call(what, a).await
    }

    async fn state(&self) -> Value {
        self.on("private_state", json!({})).await.unwrap_or(Value::Null)
    }

    async fn until(&self, what: &str, good: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..150 {
            let state = self.state().await;
            if good(&state) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no {what}: {}", self.state().await)
    }

    async fn messages(&self, user: u64) -> Vec<Value> {
        self.on("private_messages", json!({"user": user})).await.unwrap()["messages"].as_array().unwrap().clone()
    }

    /// Waits until the last message with someone is this, in this state.
    async fn last(&self, user: u64, text: &str, state: &str) -> Value {
        for _ in 0..150 {
            if let Some(m) = self.messages(user).await.last() && m["text"] == text && m["state"] == state {
                return m.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no {text:?} that is {state:?}: {:?}", self.messages(user).await)
    }

    async fn send(&self, user: u64, text: &str) {
        self.on("private_send", json!({"user": user, "text": text})).await.unwrap();
    }

    fn away(&mut self) {
        self.app = None;
    }

    async fn back(&mut self) {
        self.start();
        self.connect().await;
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.app = None;
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

/// Two new accounts, their names and their numbers.
async fn two_people() -> Option<(String, [String; 2], [u64; 2])> {
    let (Ok(address), Ok(login)) = (std::env::var("FIRESHARE_TEST_SERVER"), std::env::var("FIRESHARE_TEST_LOGIN")) else {
        eprintln!("skipped: no server");
        return None;
    };
    let (name, password) = login.split_once(':').unwrap();
    let api = Api::new(Address::parse(&address).unwrap()).unwrap();
    let SignIn::Done { token, .. } = api.sign_in(name, password, "test").await.unwrap() else { panic!() };
    let mut ids = Vec::new();
    let names = ["sam", "ana"].map(|n| format!("{n}{:x}", rand::random::<u32>()));
    for n in &names {
        let made = api.ask(&token, "POST", "/api/app/invites", &[], Some(&json!({"max_uses": 1, "days": 1}))).await.unwrap();
        let SignIn::Done { me, .. } = api.accept(made["code"].as_str().unwrap(), n, "a long password 1", "", "test").await.unwrap() else { panic!() };
        ids.push(me["id"].as_u64().unwrap());
    }
    Some((address, names, [ids[0], ids[1]]))
}

/// The way to a server over which no connection gets further than `most` bytes, for bad lines.
async fn bad_line(address: &str, most: u64) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let to = address.trim_start_matches("http://").trim_end_matches('/').to_string();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let here = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut near, _)) = listener.accept().await {
            let Ok(mut far) = tokio::net::TcpStream::connect(&to).await else { continue };
            tokio::spawn(async move {
                let ((nr, mut nw), (fr, mut fw)) = (near.split(), far.split());
                let (mut up, mut down) = (nr.take(most), fr.take(most));
                tokio::select! { _ = tokio::io::copy(&mut up, &mut fw) => {}, _ = tokio::io::copy(&mut down, &mut nw) => {} }
                let _ = nw.shutdown().await;
            });
        }
    });
    here
}

impl Pc {
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.data.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    async fn send_file(&self, user: u64, path: PathBuf) -> Result<Value> {
        let chosen = self.app.as_ref().unwrap().add_files([path]);
        self.on("private_file_send", json!({"user": user, "file": chosen[0]["file"]})).await
    }

    /// Waits until the last message with someone is this file, this far.
    async fn last_file(&self, user: u64, name: &str, state: &str, is: &str) -> Value {
        for _ in 0..600 {
            if let Some(m) = self.messages(user).await.last() && m["file"]["name"] == name && m["state"] == state && m["file"]["is"] == is {
                return m.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no {name:?} that is {state:?} and {is:?}: {:?}", self.messages(user).await.last())
    }

    /// The file as it is once it is saved.
    async fn saved(&self, m: &Value) -> Vec<u8> {
        let app = self.app.as_ref().unwrap();
        app.save_in(self.data.join("downloads"));
        let id = self.on("private_file_save", json!({"n": m["n"]})).await.unwrap().as_u64().unwrap();
        for _ in 0..100 {
            if let Ok(path) = app.saved(id) {
                return std::fs::read(path).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("not saved")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn files_both_ways() {
    let Some((address, names, [sam_id, ana_id])) = two_people().await else { return };
    let kept = std::env::var("FIRESHARE_TEST_FILES").ok().map(PathBuf::from);
    let on_server = || kept.iter().flat_map(|k| std::fs::read_dir(k).into_iter().flatten().flatten()).map(|f| f.path()).collect::<Vec<_>>();
    // Sam's connection drops after every few MB.
    let sam = Pc::new(&bad_line(&address, 5 << 20).await, &names[0], "a long password 1").await;
    let mut ana = Pc::new(&address, &names[1], "a long password 1").await;
    let small = sam.file("notes.txt", b"what nobody else may read");
    if sam.state().await["files"].is_null() {
        // A server from before there were files, which still passes on messages.
        assert_eq!(sam.send_file(ana_id, small).await.unwrap_err().code, "private_no_files");
        sam.send(ana_id, "hi").await;
        ana.last(sam_id, "hi", "").await;
        return;
    }

    // A large one that takes several parts and connections, and shows as the video it is.
    let mut video = b"\0\0\0\x20ftypisom".to_vec();
    video.extend((0..18_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    sam.send_file(ana_id, sam.file("holiday.mp4", &video)).await.unwrap();
    let m = ana.last_file(sam_id, "holiday.mp4", "", "here").await;
    assert_eq!((&m["file"]["kind"], &m["file"]["size"], &m["text"]), (&json!("video/mp4"), &json!(video.len()), &json!("")));
    assert!(m["file"]["lock"].is_null());
    assert!(ana.saved(&m).await == video);
    let place = format!("/private/{}/{}", ana.server, m["n"]);
    let part = ana.app.as_ref().unwrap().media(&place, Some("bytes=70000-200000")).await.unwrap();
    assert!((part.status, part.body.as_slice()) == (206, &video[70_000..=200_000]));
    sam.last_file(ana_id, "holiday.mp4", "delivered", "up").await;
    assert!(on_server().is_empty(), "{:?}", on_server());

    // The other way, with nobody there to take it. What waits on the server says nothing.
    ana.away();
    sam.send_file(ana_id, small).await.unwrap();
    sam.last_file(ana_id, "notes.txt", "sent", "up").await;
    if kept.is_some() {
        let waits = on_server();
        assert_eq!(waits.len(), 1);
        assert!(!std::fs::read(&waits[0]).unwrap().windows(6).any(|w| w == b"nobody"));
    }
    ana.back().await;
    let m = ana.last_file(sam_id, "notes.txt", "", "here").await;
    assert_eq!((&m["file"]["kind"], ana.saved(&m).await.as_slice()), (&json!(null), &b"what nobody else may read"[..]));
    // It is no picture or video, and so isn't shown at all.
    assert!(ana.app.as_ref().unwrap().media(&format!("/private/{}/{}", ana.server, m["n"]), None).await.is_err());
    sam.last_file(ana_id, "notes.txt", "delivered", "up").await;
    ana.send_file(sam_id, ana.file("back.txt", b"thanks")).await.unwrap();
    let m = sam.last_file(ana_id, "back.txt", "", "here").await;
    assert_eq!(sam.saved(&m).await, b"thanks");
    assert!(on_server().is_empty());

    // On the PCs it isn't in the open either.
    for f in std::fs::read_dir(ana.data.join("private")).unwrap().flatten() {
        let all = std::fs::read(f.path()).unwrap();
        assert!(!all.windows(6).any(|w| w == b"nobody") && !all.windows(9).any(|w| w == b"notes.txt"), "{:?}", f.path());
    }

    // What the server won't take isn't sent, and what was stopped never was.
    let before = sam.messages(ana_id).await.len();
    assert_eq!(sam.send_file(ana_id, sam.file("empty", b"")).await.unwrap_err().code, "file");
    let large = std::fs::File::create(sam.data.join("large.mp4")).unwrap();
    large.set_len(sam.state().await["files"]["max"].as_u64().unwrap() + 1).unwrap();
    assert_eq!(sam.send_file(ana_id, sam.data.join("large.mp4")).await.unwrap_err().code, "private_large");
    sam.send_file(ana_id, sam.file("stopped.mp4", &video)).await.unwrap();
    let m = sam.last_file(ana_id, "stopped.mp4", "sending", "ready").await;
    sam.on("private_file_stop", json!({"n": m["n"]})).await.unwrap();
    assert_eq!(sam.messages(ana_id).await.len(), before);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(on_server().is_empty());

    if kept.is_some() {
        // Someone changed it where it waited: it is refused, and says so.
        ana.away();
        sam.send_file(ana_id, sam.file("changed.txt", b"as it was")).await.unwrap();
        sam.last_file(ana_id, "changed.txt", "sent", "up").await;
        let mut bytes = std::fs::read(&on_server()[0]).unwrap();
        bytes[3] ^= 1;
        std::fs::write(&on_server()[0], bytes).unwrap();
        ana.back().await;
        let m = ana.last_file(sam_id, "changed.txt", "", "bad").await;
        assert!(ana.on("private_file_save", json!({"n": m["n"]})).await.is_err());
        sam.last_file(ana_id, "changed.txt", "sent", "up").await;
        ana.on("private_file_remove", json!({"n": m["n"]})).await.unwrap();
        sam.last_file(ana_id, "changed.txt", "delivered", "up").await;
        assert!(on_server().is_empty());
    }

    // From a PC nobody vouched for it isn't downloaded before someone asks for it.
    let laptop = Pc::new(&address, &names[0], "a long password 1").await;
    laptop.send_file(ana_id, laptop.file("from the laptop.txt", b"really me")).await.unwrap();
    let m = ana.last_file(sam_id, "from the laptop.txt", "", "ask").await;
    assert_eq!(m["doubt"], true);
    laptop.last_file(ana_id, "from the laptop.txt", "sent", "up").await;
    ana.on("private_file_get", json!({"n": m["n"]})).await.unwrap();
    ana.last_file(sam_id, "from the laptop.txt", "", "here").await;
    laptop.last_file(ana_id, "from the laptop.txt", "delivered", "up").await;

    // Blocked: nothing arrives, and whoever sends it isn't told.
    ana.on("private_block", json!({"user": sam_id, "on": true})).await.unwrap();
    let before = ana.messages(sam_id).await.len();
    sam.send_file(ana_id, sam.file("hello.txt", b"hello?")).await.unwrap();
    sam.last_file(ana_id, "hello.txt", "sent", "up").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(ana.messages(sam_id).await.len(), before);
    assert!(on_server().is_empty());

    // With the conversation go the files.
    let left = |pc: &Pc| std::fs::read_dir(pc.data.join("private")).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e != "db")).count();
    assert!(left(&ana) > 0);
    ana.on("private_delete", json!({"user": sam_id})).await.unwrap();
    assert_eq!(left(&ana), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_and_their_pcs() {
    let Some((address, names, [sam_id, ana_id])) = two_people().await else { return };
    let pc = |i: usize| Pc::new(&address, &names[i], "a long password 1");
    let (sam, mut ana) = (pc(0).await, pc(1).await);

    // Both are there.
    sam.send(ana_id, "hi Ana").await;
    ana.last(sam_id, "hi Ana", "").await;
    sam.last(ana_id, "hi Ana", "delivered").await;
    ana.send(sam_id, "hi Sam").await;
    sam.last(ana_id, "hi Sam", "").await;
    assert_eq!(ana.state().await["people"][0]["name"], names[0].as_str());

    // One isn't, for a while.
    ana.away();
    for i in 0..33 {
        sam.send(ana_id, &format!("while away {i}")).await;
    }
    sam.last(ana_id, "while away 32", "sent").await;
    ana.back().await;
    ana.last(sam_id, "while away 32", "").await;
    let texts: Vec<_> = ana.messages(sam_id).await.iter().filter_map(|m| m["text"].as_str().map(String::from)).collect();
    assert_eq!(texts[2..], (0..33).map(|i| format!("while away {i}")).collect::<Vec<_>>());
    sam.last(ana_id, "while away 32", "delivered").await;
    let person = sam.on("private_person", json!({"user": ana_id})).await.unwrap();
    assert_eq!((&person["waiting"], &person["trust"], &person["pcs"]), (&json!(0), &json!("known"), &json!(1)));

    // A second PC of Sam's gets nothing before the first lets it in, and Ana is warned of it.
    let laptop = pc(0).await;
    let state = sam.until("second PC", |s| s["pcs"].as_array().is_some_and(|p| p.len() == 2)).await;
    let of = |s: &Value, here: bool| s["pcs"].as_array().unwrap().iter().find(|p| p["here"] == here).unwrap().clone();
    let (other, first) = (of(&state, false), of(&laptop.state().await, false));
    assert_eq!((&other["trust"], &other["code"]), (&json!("new"), &first["code"]));
    sam.send(ana_id, "not on the laptop").await;
    ana.last(sam_id, "not on the laptop", "").await;
    ana.send(sam_id, "seen").await;
    sam.last(ana_id, "seen", "").await;
    assert_eq!(ana.on("private_person", json!({"user": sam_id})).await.unwrap()["trust"], "new");
    assert!(laptop.state().await["people"].as_array().unwrap().is_empty());
    sam.on("private_approve", json!({"ed": other["ed"]})).await.unwrap();
    laptop.on("private_approve", json!({"ed": first["ed"]})).await.unwrap();
    sam.until("word from the laptop", |s| s["pcs"].as_array().unwrap().iter().all(|p| p["back"] == true && p["trust"] == "verified")).await;
    sam.send(ana_id, "on both").await;
    laptop.last(ana_id, "on both", "sent").await;
    ana.on("private_code", json!({"user": sam_id})).await.unwrap();
    ana.send(sam_id, "to both").await;
    laptop.last(ana_id, "to both", "").await;
    sam.last(ana_id, "to both", "").await;

    // Everyone sees the same code, and it can be said to match.
    let code = ana.on("private_code", json!({"user": sam_id})).await.unwrap();
    for pc in [&sam, &laptop] {
        assert_eq!(pc.on("private_code", json!({"user": ana_id})).await.unwrap(), code);
    }
    ana.on("private_match", json!({"user": sam_id, "code": code})).await.unwrap();
    assert_eq!(ana.on("private_person", json!({"user": sam_id})).await.unwrap()["trust"], "verified");

    // The server holds nothing of it. What it still has is the administrator's to look at in
    // its database; here, that nothing is left to come: a new start brings no messages again.
    let before = ana.messages(sam_id).await.len();
    ana.away();
    ana.back().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(ana.messages(sam_id).await.len(), before);

    // Blocking: who wrote isn't told, who blocked can't write either.
    ana.on("private_block", json!({"user": sam_id, "on": true})).await.unwrap();
    sam.send(ana_id, "hello?").await;
    sam.last(ana_id, "hello?", "sent").await;
    ana.send(sam_id, "no").await;
    let said = ana.last(sam_id, "no", "failed").await;
    assert_eq!(said["why"], "You blocked them.");
    ana.on("private_block", json!({"user": sam_id, "on": false})).await.unwrap();
    ana.on("private_retry", json!({"user": sam_id, "id": said["id"]})).await.unwrap();
    ana.last(sam_id, "no", "delivered").await;

    // Only from people one has written to.
    ana.on("private_who", json!({"who": "known"})).await.unwrap();
    sam.send(ana_id, "still allowed").await;
    ana.last(sam_id, "still allowed", "").await;

    // A PC that is taken off is signed out, and gets nothing more.
    sam.on("private_remove", json!({"ed": other["ed"]})).await.unwrap();
    assert_eq!(sam.state().await["pcs"].as_array().unwrap().len(), 1);
    sam.send(ana_id, "just me").await;
    sam.last(ana_id, "just me", "delivered").await;
    assert!(laptop.on("ask", json!({"method": "GET", "path": "/api/app/me"})).await.is_err());

    // Signing out leaves nothing on the PC.
    assert_eq!(std::fs::read_dir(sam.data.join("private")).unwrap().count(), 1);
    sam.on("sign_out", json!({})).await.unwrap();
    assert!(!sam.secrets.0.lock().unwrap().keys().any(|k| k.starts_with("private:")));
}
