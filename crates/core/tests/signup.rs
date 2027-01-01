//! Creating an account without an invite, and waiting for an administrator to approve it.
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use fireshare_core::Result;
use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::Secrets;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const TOKEN: &str = "fsd_0123456789";
const CLAIM: &str = "fsw_0123456789";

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

/// What the server answers next, and what it was last asked.
type Says = Arc<Mutex<(StatusCode, Value, Value)>>;

/// A server whose answers to a new account and to the wait for it are set by the test.
async fn server(signup: &'static str) -> (String, Says) {
    let says: Says = Arc::new(Mutex::new((StatusCode::OK, Value::Null, Value::Null)));
    let reply = async |State(says): State<Says>, Json(asked): Json<Value>| {
        let mut says = says.lock().unwrap();
        says.2 = asked;
        (says.0, Json(says.1.clone()))
    };
    let about = json!({"fireshare": true, "api": 1, "api_oldest": 1, "name": "Den", "picture": null, "hearth": "on", "voice": false, "signup": signup});
    let app = axum::Router::new()
        .route("/api/app/info", get(async move || Json(about)))
        .route("/api/app/signup", post(reply)).route("/api/app/signup/check", post(reply)).with_state(says.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (at, says)
}

struct Pc { app: Arc<App>, data: PathBuf, secrets: Kept }
impl Pc {
    fn new() -> Pc {
        let (data, secrets) = (std::env::temp_dir().join(format!("hearth-signup-{:x}", rand::random::<u64>())), Kept::default());
        Pc { app: start(&data, &secrets), data, secrets }
    }
    fn restart(&mut self) {
        self.app = start(&self.data, &self.secrets);
    }
    async fn sign_up(&self, at: &str) -> Result<Value> {
        self.app.call("sign_up", json!({"address": at, "plain_ok": true, "username": "sammy", "password": "long enough", "display_name": "Sam"})).await
    }
    async fn check(&self, id: &str) -> Result<Value> {
        self.app.call("sign_up_check", json!({"server": id})).await
    }
    async fn servers(&self) -> Value {
        self.app.call("servers", Value::Null).await.unwrap()
    }
}
impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}
fn start(data: &Path, secrets: &Kept) -> Arc<App> {
    let places = Places { helper: PathBuf::new(), data: data.to_path_buf(), obs: None };
    App::new(data, "Test", Box::new(secrets.clone()), places, Arc::new(|_: &str, _: Value| ()))
}
fn say(says: &Says, status: StatusCode, answer: Value) {
    let mut says = says.lock().unwrap();
    (says.0, says.1) = (status, answer);
}

#[tokio::test]
async fn an_open_server_lets_one_in_at_once() {
    let (at, says) = server("open").await;
    let pc = Pc::new();
    assert_eq!(pc.app.call("look", json!({"text": at})).await.unwrap()["info"]["signup"], "open");
    // The password goes nowhere unencrypted without a yes.
    let args = json!({"address": at, "username": "sammy", "password": "long enough"});
    assert_eq!(pc.app.call("sign_up", args).await.unwrap_err().code, "needs_yes");
    assert!(says.lock().unwrap().2.is_null());

    say(&says, StatusCode::CREATED, json!({"token": TOKEN, "me": {"username": "sammy"}}));
    let done = pc.sign_up(&at).await.unwrap();
    assert_eq!((&done["server"]["signed_in"], &done["server"]["waiting"]), (&json!(true), &json!(false)));
    assert!(!done.to_string().contains("fsd_"), "{done}");
    assert_eq!(says.lock().unwrap().2, json!({"username": "sammy", "password": "long enough", "display_name": "Sam", "device": "Test"}));
}

#[tokio::test]
async fn a_wait_outlives_the_app_and_ends_in_a_sign_in() {
    let (at, says) = server("approval").await;
    let mut pc = Pc::new();
    say(&says, StatusCode::ACCEPTED, json!({"waiting": true, "claim": CLAIM}));
    let asked = pc.sign_up(&at).await.unwrap();
    let id = asked["server"]["id"].as_str().unwrap().to_string();
    assert_eq!((&asked["server"]["name"], &asked["server"]["signed_in"], &asked["server"]["waiting"]), (&json!("Den"), &json!(false), &json!(true)));
    assert!(!asked.to_string().contains("fsw_"), "{asked}");

    pc.restart();
    assert_eq!(pc.servers().await[0]["waiting"], true);
    // Typed again, it's the one that waits, not a second request.
    assert_eq!(pc.app.call("look", json!({"text": at})).await.unwrap()["known"], id.as_str());
    say(&says, StatusCode::OK, json!({"waiting": true}));
    assert_eq!(pc.check(&id).await.unwrap(), json!({"is": "waiting"}));
    assert_eq!(says.lock().unwrap().2["claim"], CLAIM);

    // Nothing that is no answer ends it.
    for status in [StatusCode::NOT_FOUND, StatusCode::BAD_GATEWAY, StatusCode::TOO_MANY_REQUESTS] {
        say(&says, status, json!({"error": "Hearth is turned off on this server."}));
        assert!(pc.check(&id).await.is_err());
        assert_eq!(pc.servers().await[0]["waiting"], true);
    }
    say(&says, StatusCode::OK, json!({"token": TOKEN, "me": {"username": "sammy"}}));
    let done = pc.check(&id).await.unwrap();
    assert_eq!((&done["is"], &done["server"]["id"], &done["server"]["signed_in"], &done["server"]["waiting"]), (&json!("in"), &json!(id), &json!(true), &json!(false)));
    assert!(!done.to_string().contains("fsd_") && !pc.secrets.0.lock().unwrap().values().any(|s| s == CLAIM));
    assert_eq!(pc.servers().await.as_array().unwrap().len(), 1);
    // Asked twice at once, the second hears the same.
    assert_eq!(pc.check(&id).await.unwrap(), done);
}

#[tokio::test]
async fn turned_down_or_to_be_signed_in_to() {
    for (status, answer, is) in [(StatusCode::NOT_FOUND, json!({"error": "No.", "over": true}), "over"), (StatusCode::OK, json!({"sign_in": true}), "password")] {
        let (at, says) = server("approval").await;
        let pc = Pc::new();
        say(&says, StatusCode::ACCEPTED, json!({"waiting": true, "claim": CLAIM}));
        let id = pc.sign_up(&at).await.unwrap()["server"]["id"].as_str().unwrap().to_string();
        say(&says, status, answer);
        let done = pc.check(&id).await.unwrap();
        assert_eq!((&done["is"], &done["server"]["waiting"], &done["server"]["signed_in"]), (&json!(is), &json!(false), &json!(false)));
        assert!(pc.secrets.0.lock().unwrap().is_empty());
        // Taken off the list, there is nothing left to tell anyone.
        assert_eq!(pc.app.call("sign_out", json!({"server": id})).await.unwrap()["told"], true);
    }
}

#[tokio::test]
async fn a_claim_must_look_like_one() {
    let (at, says) = server("approval").await;
    let pc = Pc::new();
    for claim in [json!(null), json!("x"), json!("fsw_a\nb"), json!(format!("fsw_{}", "a".repeat(300)))] {
        say(&says, StatusCode::ACCEPTED, json!({"waiting": true, "claim": claim}));
        assert_eq!(pc.sign_up(&at).await.unwrap_err().code, "server");
    }
    assert_eq!(pc.servers().await, json!([]));
}
