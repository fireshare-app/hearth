//! Fireshare's window: what fireshare-core does, with an interface in front of it.
//!
//! Three kinds of content are kept apart in it.
//! - The interface (ui/src), at the app's own address. It may call the commands below.
//! - The voice frame (ui/voice), which runs LiveKit's client and connects to servers. It is on
//!   an address of its own that Tauri takes for another site, so it can call nothing.
//! - Pictures and videos from servers, at fsmedia:, which are never documents.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod clipboard;
mod keys;
mod protocols;
mod windows;

use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::SystemSecrets;
use fireshare_core::{Error, address};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_deep_link::DeepLinkExt as _;
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;

type Core = Arc<App>;
/// An invite the app was opened with, until the interface asks for it.
#[derive(Default)]
struct Link(Mutex<Option<String>>);

#[tauri::command]
async fn call(app: AppHandle, core: State<'_, Core>, what: String, args: Value) -> Result<Value, Error> {
    let (saved, installing) = (what == "settings_save", what == "update_install");
    let result = core.call(&what, args).await;
    if saved && result.is_ok() {
        follow_settings(&app);
    }
    // The installer is running, and waits for the app to end.
    if installing && result.is_ok() {
        app.exit(0);
    }
    result
}

/// The files the person picks. The interface gets their names, and a number to name them by.
#[tauri::command]
async fn pick_files(app: AppHandle, core: State<'_, Core>) -> Result<Value, Error> {
    let (tx, rx) = std::sync::mpsc::channel();
    let kinds: Vec<&str> = fireshare_core::upload::VIDEOS.into_iter().chain(fireshare_core::upload::IMAGES).collect();
    app.dialog().file().add_filter("Videos and images", &kinds).pick_files(move |files| {
        let _ = tx.send(files);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await.ok().flatten().unwrap_or_default();
    Ok(core.add_files(picked.into_iter().filter_map(|f| f.into_path().ok())))
}

/// The files that were copied, when someone pastes. As with picked ones, no path is told.
#[tauri::command]
fn paste_files(core: State<'_, Core>) -> Value {
    core.add_files(clipboard::files())
}

/// A picture that was copied and is no file, a screenshot say, as the bytes of a PNG.
#[tauri::command]
fn paste_picture(core: State<'_, Core>, request: tauri::ipc::Request<'_>) -> Result<Value, Error> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else { return Err(Error::new("args", "That isn't a picture.")) };
    core.add_picture(png)
}

/// Links are for the browser, and only those a browser opens.
#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Result<(), Error> {
    let bad = || Error::new("link", "That link can't be opened.");
    let url = url::Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "https" | "http") && u.host().is_some()).ok_or_else(bad)?;
    app.opener().open_url(url.as_str(), None::<&str>).map_err(|_| bad())
}

#[tauri::command]
fn take_link(link: State<'_, Link>) -> Option<String> {
    link.0.lock().unwrap().take()
}

/// The push-to-talk key is only ever looked at during a call.
#[tauri::command]
fn in_voice(app: AppHandle, on: bool) {
    app.state::<keys::Keys>().in_voice(on);
}

/// A clip or picture in a window of its own. Not on the main thread, which has to be free for
/// a window to be made.
#[tauri::command]
async fn pop_out(app: AppHandle, title: String, about: String, width: f64, height: f64) -> Result<(), Error> {
    windows::pop_out(&app, &title, &about, width, height)
}

#[tauri::command]
async fn stop_sharing(core: State<'_, Core>) -> Result<(), Error> {
    core.call("share_stop", Value::Null).await.map(|_| ())
}

/// An invite only fills in the screen that asks. Anything else that opens the app just opens
/// it: a web page can send any link here.
fn opened_with(app: &AppHandle, urls: impl IntoIterator<Item = String>) {
    windows::show(app);
    if let Some(url) = urls.into_iter().find(|u| address::invite(u).is_ok()) {
        *app.state::<Link>().0.lock().unwrap() = Some(url);
        let _ = app.emit_to("main", "link", ());
    }
}

/// What the settings change outside the interface.
fn follow_settings(app: &AppHandle) {
    let core = app.state::<Core>();
    let start = core.setting("start_with_windows") == true;
    let auto = app.autolaunch();
    if auto.is_enabled().unwrap_or(false) != start {
        let _ = if start { auto.enable() } else { auto.disable() };
    }
    let key = if core.setting("push_to_talk") == true { core.setting("push_to_talk_key").as_u64() } else { None };
    app.state::<keys::Keys>().set(key.and_then(|k| u16::try_from(k).ok()));
}

fn main() {
    let app = tauri::Builder::default()
        // First, so a second start hands over its link and ends before it does anything.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::show(app)))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--quiet"])))
        .register_asynchronous_uri_scheme_protocol("fsmedia", protocols::media)
        .register_uri_scheme_protocol("fsvoice", |_, request| protocols::voice(&request))
        .invoke_handler(tauri::generate_handler![call, pick_files, paste_files, paste_picture, open_link, take_link, in_voice, pop_out, stop_sharing])
        .setup(|app| {
            let handle = app.handle().clone();
            let emit = {
                let handle = handle.clone();
                Arc::new(move |event: &str, payload: Value| {
                    if event == "share" {
                        windows::follow_share(&handle, &payload["event"]);
                    }
                    let _ = handle.emit_to("main", event, payload);
                })
            };
            let beside = std::env::current_exe()?.with_file_name(if cfg!(windows) { "fireshare-share.exe" } else { "fireshare-share" });
            let places = Places {
                helper: beside, data: app.path().app_local_data_dir()?,
                obs: if cfg!(debug_assertions) { std::env::var_os("FIRESHARE_OBS").map(Into::into) } else { None },
            };
            // What the account's list of devices calls this one. Not the PC's name, which is
            // often the name of whoever owns it.
            let core = App::new(&app.path().app_config_dir()?, "Fireshare for Windows", Box::new(SystemSecrets), places, emit);
            // Not when a link opened it, which would be lost.
            let quiet = std::env::args().any(|a| a == "--quiet");
            if core.setting("auto_update") == true && std::env::args().skip(1).all(|a| a == "--quiet") && core.updates.install_waiting(quiet) {
                std::process::exit(0);
            }
            tauri::async_runtime::spawn(core.clone().run());
            app.manage(core);
            app.manage(Link::default());
            app.manage(keys::Keys::new(handle.clone()));
            windows::open(app)?;
            follow_settings(&handle);
            #[cfg(debug_assertions)]
            let _ = app.deep_link().register_all();
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                opened_with(&handle, urls.into_iter().map(String::from));
            }
            app.deep_link().on_open_url(move |event| opened_with(&handle, event.urls().into_iter().map(String::from)));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Fireshare could not start");
    app.run(|_, _| {});
}
