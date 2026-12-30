//! For working on the interface in a browser: the app's core over HTTP, to the development
//! page alone. Not part of the app. It has no sign-in of its own, so it listens on this
//! computer only, keeps tokens in memory, and answers nothing but the page Vite serves.
//!
//!   cargo run -p fireshare-core --example bridge -- <data folder> [files the picker gives]
//!
//! With HEARTH_PAGES, a folder with the interface as `app` and `voice`, it serves that too, and
//! needs no Vite: this is the test build for Linux (tools/linux-test).
//!
//! FIRESHARE_SHARE_HELPER and FIRESHARE_OBS point at a sharing program and an OBS, to share with.
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, Response, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::sse::{Event, Sse};
use axum::routing::{get, post};
use fireshare_core::Error;
use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::Secrets;
use futures_util::stream::unfold;
use serde_json::Value;
use std::collections::HashMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

const PAGE: &str = "http://127.0.0.1:5173";

#[derive(Default)]
struct InMemory(Mutex<HashMap<String, String>>);
impl Secrets for InMemory {
    fn get(&self, id: &str) -> Option<String> {
        self.0.lock().unwrap().get(id).cloned()
    }
    fn set(&self, id: &str, token: &str) -> fireshare_core::Result<()> {
        self.0.lock().unwrap().insert(id.into(), token.into());
        Ok(())
    }
    fn remove(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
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
    let args = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // As in the app: what was asked for goes on, though who asked went away.
    match tokio::spawn(async move { b.app.call(&what, args).await }).await {
        Ok(Ok(v)) => json(StatusCode::OK, &v),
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
    if !ours || headers.get(header::HOST).is_none_or(|h| h != "127.0.0.1:5175") {
        return json(StatusCode::FORBIDDEN, &"no");
    }
    let mut r = if request.method() == Method::OPTIONS { Response::new(Body::empty()) } else { next.run(request).await };
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static(PAGE));
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type"));
    r
}

/// A file of the built interface.
async fn page(State(folder): State<PathBuf>, request: Request) -> Response<Body> {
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
    // The tokens of the last time are gone, so its servers are too.
    let _ = std::fs::remove_file(data.join("servers.json"));
    let (news, _) = broadcast::channel(1000);
    let places = Places {
        helper: std::env::var_os("FIRESHARE_SHARE_HELPER").map(PathBuf::from).unwrap_or_default(),
        data: data.clone(),
        obs: std::env::var_os("FIRESHARE_OBS").map(PathBuf::from),
    };
    let to = news.clone();
    let app = App::new(&data, "Development", Box::<InMemory>::default(), places, Arc::new(move |name: &str, v: Value| {
        let _ = to.send((name.into(), v.to_string()));
    }));
    tokio::spawn(app.clone().run());
    let routes = Router::new().route("/call/{what}", post(call)).route("/events", get(events)).route("/media/{*path}", get(media))
        .layer(from_fn(page_only)).with_state(Bridge { app, news, files: given.collect() });
    let listener = listen(5175).await;
    if let Some(pages) = std::env::var_os("HEARTH_PAGES").map(PathBuf::from) {
        for (port, folder) in [(5173, "app"), (5174, "voice")] {
            let (listener, routes) = (listen(port).await, Router::new().fallback(get(page)).with_state(pages.join(folder)));
            tokio::spawn(async move { axum::serve(listener, routes).await });
        }
    }
    println!("ready");
    axum::serve(listener, routes).await.unwrap();
}
