//! For working on the interface in a browser: the app's core over HTTP, to the development
//! page alone. Not part of the app for Windows. It has no sign-in of its own, so it listens on this
//! computer only, keeps tokens in memory, and answers nothing but the page Vite serves.
//!
//!   cargo run -p fireshare-core --example bridge -- <data folder> [files the picker gives]
//!
//! With HEARTH_PAGES, a folder with the interface as `app` and `voice`, it serves that too, and
//! needs no Vite: that is Hearth for Linux (linux/hearth). It stays signed in, by a file only its
//! owner can read. Others who use the same PC can reach its port, so it prints a key that is good
//! for one window, and answers that one alone.
//!
//! FIRESHARE_SHARE_HELPER and FIRESHARE_OBS point at a sharing program and an OBS, to share with.
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, Response, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::sse::{Event, Sse};
use axum::routing::{get, post};
use fireshare_core::{Error, disk, peer};
use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::Secrets;
use futures_util::stream::unfold;
use serde_json::Value;
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

const PAGE: &str = "http://127.0.0.1:5173";
/// What the window that was let in is known by. Unset while developing.
static LET_IN: OnceLock<String> = OnceLock::new();
/// Lets one window in, of a browser this account runs.
static KEY: Mutex<Option<String>> = Mutex::new(None);
/// How it ends when a newer version is in its place, for linux/hearth to start.
const ANEW: i32 = 75;

fn let_in(headers: &HeaderMap) -> bool {
    LET_IN.get().is_none_or(|ours| {
        headers.get_all(header::COOKIE).iter().filter_map(|c| c.to_str().ok()).flat_map(|c| c.split("; ")).any(|c| c.strip_prefix("hearth=") == Some(ours))
    })
}

#[derive(Default)]
struct InMemory(Mutex<HashMap<String, String>>);
impl Secrets for InMemory {
    fn get(&self, id: &str) -> fireshare_core::Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }
    fn set(&self, id: &str, token: &str) -> fireshare_core::Result<()> {
        self.0.lock().unwrap().insert(id.into(), token.into());
        Ok(())
    }
    fn remove(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

/// In a file of the data folder, as programs do on a Linux without a keyring to rely on.
struct InFile(PathBuf, Mutex<HashMap<String, String>>);
impl InFile {
    fn open(file: PathBuf) -> InFile {
        // The keys of the private messages are in it. One that is there and can't be opened
        // isn't started without, or the next save would take its place.
        if let Err(e) = std::fs::read(&file) && e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("Hearth can't read {}: {e}.", file.display());
            std::process::exit(1);
        }
        let all = disk::read(&file).unwrap_or_default();
        InFile(file, Mutex::new(all))
    }
    fn save(&self, all: &HashMap<String, String>) -> std::io::Result<()> {
        disk::write(&self.0, &serde_json::to_vec(all)?)
    }
}
impl Secrets for InFile {
    fn get(&self, id: &str) -> fireshare_core::Result<Option<String>> {
        Ok(self.1.lock().unwrap().get(id).cloned())
    }
    fn set(&self, id: &str, token: &str) -> fireshare_core::Result<()> {
        let mut all = self.1.lock().unwrap();
        all.insert(id.into(), token.into());
        self.save(&all).map_err(|_| Error::new("store", "The sign-in couldn't be saved. Is the disk full?"))
    }
    fn remove(&self, id: &str) {
        let mut all = self.1.lock().unwrap();
        all.remove(id);
        let _ = self.save(&all);
    }
}

#[derive(Clone)]
struct Bridge {
    app: Arc<App>,
    news: broadcast::Sender<(String, String)>,
    files: Vec<PathBuf>,
}

fn json(status: StatusCode, v: &impl serde::Serialize) -> Response<Body> {
    Response::builder().status(status).header(header::CONTENT_TYPE, "application/json").body(serde_json::to_vec(v).unwrap().into()).unwrap()
}

async fn call(State(b): State<Bridge>, Path(what): Path<String>, body: Bytes) -> Response<Body> {
    if what == "dev_pick_files" {
        return json(StatusCode::OK, &b.app.add_files(b.files));
    }
    if what == "dev_paste_picture" {
        return match b.app.add_picture(&body) {
            Ok(v) => json(StatusCode::OK, &v),
            Err(e) => json(StatusCode::BAD_REQUEST, &e),
        };
    }
    // Windows' own dialogs, for the folder and the program named in the environment.
    if let Some(what) = what.strip_prefix("dev_capture_") {
        let Some(path) = std::env::var_os(if what == "folder" { "FIRESHARE_FOLDER" } else { "FIRESHARE_GAME" }).map(PathBuf::from) else { return json(StatusCode::OK, &false) };
        return match if what == "folder" { b.app.capture.folder(&path) } else { b.app.capture.add_game(&path) } {
            Ok(()) => json(StatusCode::OK, &true),
            Err(e) => json(StatusCode::BAD_REQUEST, &e),
        };
    }
    let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if what == "dev_show_download" {
        let folder = args["id"].as_u64().and_then(|id| b.app.saved(id).ok()).and_then(|f| f.parent().map(PathBuf::from));
        return json(StatusCode::OK, &folder.is_some_and(|f| std::process::Command::new("xdg-open").arg(f).spawn().is_ok()));
    }
    let anew = what == "update_install";
    // As in the app: what was asked for goes on, though who asked went away.
    match tokio::spawn(async move { b.app.call(&what, args).await }).await {
        Ok(Ok(v)) => {
            if anew {
                tokio::spawn(async {
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    std::process::exit(ANEW)
                });
            }
            json(StatusCode::OK, &v)
        }
        Ok(Err(e)) => json(StatusCode::BAD_REQUEST, &e),
        Err(_) => json(StatusCode::INTERNAL_SERVER_ERROR, &Error::new("app", "It fell over.")),
    }
}

async fn events(State(b): State<Bridge>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    Sse::new(unfold(b.news.subscribe(), |mut news| async move {
        loop {
            match news.recv().await {
                Ok((name, data)) => return Some((Ok(Event::default().event(name).data(data)), news)),
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => return None,
            }
        }
    }))
}

async fn media(State(b): State<Bridge>, headers: HeaderMap, request: Request) -> Response<Body> {
    let place = request.uri().path_and_query().map_or("", |p| p.as_str()).trim_start_matches("/media").to_string();
    match b.app.media(&place, headers.get(header::RANGE).and_then(|v| v.to_str().ok())).await {
        Ok(m) => {
            let mut r = Response::new(Body::from(m.body));
            *r.status_mut() = StatusCode::from_u16(m.status).unwrap();
            *r.headers_mut() = m.headers;
            r
        }
        Err(e) => json(StatusCode::BAD_GATEWAY, &e),
    }
}

/// Only the development page: another site open in the browser is told nothing.
async fn page_only(request: Request, next: Next) -> Response<Body> {
    let headers = request.headers();
    let origin = headers.get(header::ORIGIN).cloned();
    let ours = match &origin {
        Some(o) => o == PAGE,
        // <img> and <video> send no Origin.
        None => request.uri().path().starts_with("/media/") && headers.get(header::REFERER).is_some_and(|r| r.as_bytes().starts_with(PAGE.as_bytes())),
    };
    if !ours || (request.method() != Method::OPTIONS && !let_in(headers)) || headers.get(header::HOST).is_none_or(|h| h != "127.0.0.1:5175") {
        return json(StatusCode::FORBIDDEN, &"no");
    }
    let mut r = if request.method() == Method::OPTIONS { Response::new(Body::empty()) } else { next.run(request).await };
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static(PAGE));
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, HeaderValue::from_static("true"));
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type"));
    r
}

/// A file of the built interface.
async fn page(State((folder, ours)): State<(PathBuf, SocketAddr)>, ConnectInfo(from): ConnectInfo<SocketAddr>, request: Request) -> Response<Body> {
    if let Some(key) = request.uri().query().and_then(|q| q.strip_prefix("key=")) {
        // It is on the browser's command line, which other accounts can read too.
        let known = matches!((from, ours), (SocketAddr::V4(from), SocketAddr::V4(ours)) if peer::is_ours(from, ours));
        let good = known && KEY.lock().unwrap().take_if(|k| k == key).is_some();
        let answer = Response::builder().status(StatusCode::SEE_OTHER).header(header::LOCATION, "/");
        return match LET_IN.get().filter(|_| good) {
            Some(ours) => answer.header(header::SET_COOKIE, format!("hearth={ours}; HttpOnly; SameSite=Strict; Path=/")),
            None => answer,
        }.body(Body::empty()).unwrap();
    }
    let path = request.uri().path().trim_start_matches('/');
    let path = std::path::Path::new(if path.is_empty() { "index.html" } else { path });
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    };
    let inside = path.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    match if inside { tokio::fs::read(folder.join(path)).await.ok() } else { None } {
        Some(file) => Response::builder().header(header::CONTENT_TYPE, kind).header(header::CACHE_CONTROL, "no-store").body(file.into()).unwrap(),
        None => json(StatusCode::NOT_FOUND, &"no"),
    }
}

async fn listen(port: u16) -> tokio::net::TcpListener {
    tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap_or_else(|e| {
        eprintln!("Port {port} on this computer can't be used: {e}. Is it running already?");
        std::process::exit(1)
    })
}

#[tokio::main]
async fn main() {
    let mut given = std::env::args_os().skip(1).map(PathBuf::from);
    let data = given.next().expect("a folder for data");
    std::fs::create_dir_all(&data).unwrap();
    let pages = std::env::var_os("HEARTH_PAGES").map(PathBuf::from);
    let secrets: Box<dyn Secrets> = if pages.is_some() {
        Box::new(InFile::open(data.join("signed-in.json")))
    } else {
        // The tokens of the last time are gone, so its servers are too.
        for list in ["servers.json", "servers.json.bak"] {
            let _ = std::fs::remove_file(data.join(list));
        }
        Box::<InMemory>::default()
    };
    let (news, _) = broadcast::channel(1000);
    let places = Places {
        helper: std::env::var_os("FIRESHARE_SHARE_HELPER").map(PathBuf::from).unwrap_or_default(),
        data: data.clone(),
        obs: std::env::var_os("FIRESHARE_OBS").map(PathBuf::from),
    };
    let to = news.clone();
    let app = App::new(&data, if pages.is_some() { "Hearth for Linux" } else { "Development" }, secrets, places, Arc::new(move |name: &str, v: Value| {
        let _ = to.send((name.into(), v.to_string()));
    }));
    if let Some(folder) = std::env::var_os("FIRESHARE_DOWNLOADS") {
        app.save_in(folder.into());
    }
    if pages.is_some() && app.setting("auto_update") == true && app.updates.install_waiting(false) {
        std::process::exit(ANEW);
    }
    tokio::spawn(app.clone().run());
    let routes = Router::new().route("/call/{what}", post(call)).route("/events", get(events)).route("/media/{*path}", get(media))
        .layer(from_fn(page_only)).with_state(Bridge { app, news, files: given.collect() });
    let listener = listen(5175).await;
    if let Some(pages) = pages {
        let _ = LET_IN.set(format!("{:032x}", rand::random::<u128>()));
        *KEY.lock().unwrap() = Some(format!("{:032x}", rand::random::<u128>()));
        for (port, folder) in [(5173, "app"), (5174, "voice")] {
            let listener = listen(port).await;
            let routes = Router::new().fallback(get(page)).with_state((pages.join(folder), SocketAddr::from(([127, 0, 0, 1], port))));
            tokio::spawn(async move { axum::serve(listener, routes.into_make_service_with_connect_info::<SocketAddr>()).await });
        }
    }
    println!("ready{}", KEY.lock().unwrap().as_ref().map(|k| format!(" {k}")).unwrap_or_default());
    axum::serve(listener, routes).await.unwrap();
}
