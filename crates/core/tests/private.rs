//! Private messages between whole apps, through a running Fireshare that has them on. Skipped
//! without one: the same variables as for `server`. The account in them is an administrator's.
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

#[tokio::test(flavor = "multi_thread")]
async fn two_people_and_their_pcs() {
    let (Ok(address), Ok(login)) = (std::env::var("FIRESHARE_TEST_SERVER"), std::env::var("FIRESHARE_TEST_LOGIN")) else { return eprintln!("skipped: no server") };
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
    let (sam_id, ana_id) = (ids[0], ids[1]);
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
