//! Hearth's window: what fireshare-core does, with an interface in front of it.
//!
//! Four kinds of content are kept apart in it.
//! - The interface (ui/src), at the app's own address. It may call the commands below.
//! - The voice frame (ui/voice), which runs LiveKit's client and connects to servers. It is on
//!   an address of its own that Tauri takes for another site, so it can call nothing. On a Mac
//!   Tauri takes it for the app's, but gives the key that each call needs to the window's own
//!   page alone and not to the frames in it.
//! - Pictures and videos from servers and of links, at fsmedia:, which are never documents.
//! - The players of a few video sites, in a frame of their own (ui/src/PageCard.tsx). They're
//!   on their site's address, so they can call nothing either.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod clipboard;
#[cfg(windows)]
mod drag;
mod helper;
mod idle;
mod keys;
mod note;
mod protocols;
mod windows;

use fireshare_core::app::App;
use fireshare_core::share::Places;
use fireshare_core::store::SystemSecrets;
use fireshare_core::{Error, address};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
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
async fn pick_files(app: AppHandle, core: State<'_, Core>, any: bool) -> Result<Value, Error> {
    let (tx, rx) = std::sync::mpsc::channel();
    let kinds: Vec<&str> = fireshare_core::upload::VIDEOS.into_iter().chain(fireshare_core::upload::IMAGES).collect();
    let dialog = app.dialog().file();
    // A private message takes any kind of file.
    let dialog = if any { dialog } else { dialog.add_filter("Videos and images", &kinds) };
    dialog.pick_files(move |files| {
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

/// A private message came while the window isn't in front.
#[tauri::command]
fn notify(app: AppHandle, core: State<'_, Core>, title: String, text: String, server: String, user: u64) {
    if core.has_server(&server) {
        note::message(&app, &title, &text, &format!("fireshare://private/{server}/{user}"));
    }
}

/// Someone was mentioned in a room while the window isn't in front.
#[tauri::command]
fn notify_room(app: AppHandle, core: State<'_, Core>, title: String, text: String, server: String, room: u64, message: u64) {
    if core.has_server(&server) {
        note::message(&app, &title, &text, &format!("fireshare://room/{server}/{room}/{message}"));
    }
}

/// The push-to-talk key is only ever looked at during a call.
#[tauri::command]
fn in_voice(app: AppHandle, on: bool) {
    app.state::<keys::Keys>().in_voice(on);
}

/// The helper that hears keys in games that run as administrator: "on" and "off", for which Windows asks, and "again".
/// With nothing to do it only tells how the helper stands.
#[tauri::command]
async fn key_helper(app: AppHandle, act: String) -> Result<String, Error> {
    let helper = app.state::<keys::Keys>().helper();
    tauri::async_runtime::spawn_blocking(move || if act.is_empty() { Ok(()) } else { helper.act(&act) }.map(|()| helper.state())).await.unwrap_or_else(|_| Err(Error::new("app", "Something in the app went wrong. Try again.")))
}

/// Whether any of the window can be seen, for what is only worth doing then.
#[tauri::command]
fn in_sight(window: tauri::WebviewWindow) -> bool {
    windows::in_sight(&window)
}

/// Whether Windows turns other apps down during calls, which it does unless told otherwise. `open` also opens its
/// settings for that.
#[tauri::command]
fn calls_quiet(open: bool) -> Result<bool, Error> {
    #[cfg(windows)]
    {
        use ::windows::{Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW}, core::w};
        if open {
            std::process::Command::new("control.exe").arg("mmsys.cpl,,3").spawn().map_err(|_| Error::new("app", "Windows' sound settings would not open."))?;
        }
        let (mut is, mut size) = (1u32, 4u32);
        let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Multimedia\\Audio"), w!("UserDuckingPreference"), RRF_RT_REG_DWORD, None, Some((&raw mut is).cast()), Some(&mut size)) };
        Ok(is != 3)
    }
    #[cfg(not(windows))]
    {
        let _ = open;
        Ok(false)
    }
}

/// A clip, picture or shared screen in a window of its own. Not on the main thread, which has to be free for
/// a window to be made.
#[tauri::command]
async fn pop_out(app: AppHandle, title: String, about: String, width: f64, height: f64) -> Result<String, Error> {
    windows::pop_out(&app, &title, &about, width, height)
}

#[tauri::command]
async fn stop_sharing(core: State<'_, Core>) -> Result<(), Error> {
    core.call("share_stop", Value::Null).await.map(|_| ())
}

/// Only the bar may call this, and it's the window that asks which is hidden.
#[tauri::command]
fn hide_bar(window: tauri::WebviewWindow) {
    let _ = window.hide();
}

/// The folder recordings go to, or a program that is a game, from Windows' own dialog. False
/// when nothing was chosen.
#[tauri::command]
async fn capture_pick(app: AppHandle, core: State<'_, Core>, what: String) -> Result<bool, Error> {
    let (tx, rx) = std::sync::mpsc::channel();
    let done = move |path| {
        let _ = tx.send(path);
    };
    let folder = what == "folder";
    if folder {
        app.dialog().file().set_directory(core.capture.root()).pick_folder(done);
    } else {
        app.dialog().file().set_title("Choose the program that starts the game").add_filter("Programs", &["exe"]).pick_file(done);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await.ok().flatten().and_then(|p| p.into_path().ok());
    let Some(path) = picked else { return Ok(false) };
    if folder { core.capture.folder(&path) } else { core.capture.add_game(&path) }.map(|()| true)
}

/// Opens one of the folders recordings are in: "sessions" or "clips", and a game's in those.
#[tauri::command]
fn capture_open(app: AppHandle, core: State<'_, Core>, inside: String, folder: String) -> Result<(), Error> {
    let missing = || Error::new("folder", "That folder isn't there.");
    let mut path = core.capture.root();
    if !["", "sessions", "clips"].contains(&inside.as_str()) || folder.contains(['/', '\\', ':']) || folder == ".." {
        return Err(missing());
    }
    for part in [inside, folder].iter().filter(|p| !p.is_empty()) {
        path.push(part);
    }
    // Made with the first recording.
    while !path.is_dir() {
        if !path.pop() {
            return Err(missing());
        }
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|_| missing())
}

#[tauri::command]
fn capture_show(app: AppHandle, core: State<'_, Core>, id: u64) -> Result<(), Error> {
    app.opener().reveal_item_in_dir(core.capture.path(id)?).map_err(|_| Error::new("file", "That file isn't there any more."))
}

/// Something that was downloaded, in its folder.
#[tauri::command]
fn download_show(app: AppHandle, core: State<'_, Core>, id: u64) -> Result<(), Error> {
    app.opener().reveal_item_in_dir(core.saved(id)?).map_err(|_| Error::new("file", "That file isn't there any more."))
}

/// The server, room and message that a notification of the app's own opens.
fn room_link(url: &str) -> Option<(&str, u64, u64)> {
    let mut parts = url.strip_prefix("fireshare://room/")?.trim_end_matches('/').split('/');
    let found = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some(found)
}

/// An invite only fills in the screen that asks. Anything else that opens the app just opens
/// it: a web page can send any link here.
fn opened_with(app: &AppHandle, urls: impl IntoIterator<Item = String>) {
    windows::show(app);
    let urls: Vec<String> = urls.into_iter().collect();
    // From the app's own notification. It opens a page of the app, and does nothing there.
    if let Some(page) = urls.iter().find_map(|u| u.strip_prefix("fireshare://capture/")).map(|p| p.trim_end_matches('/')) && ["sessions", "storage"].contains(&page) {
        let _ = app.emit_to("main", "capture_page", page);
    }
    if let Some((server, user)) = urls.iter().find_map(|u| u.strip_prefix("fireshare://private/")?.trim_end_matches('/').split_once('/')) && let Ok(user) = user.parse::<u64>() {
        let _ = app.emit_to("main", "open_private", serde_json::json!({"server": server, "user": user}));
    }
    if let Some((server, room, message)) = urls.iter().find_map(|u| room_link(u)) {
        let _ = app.emit_to("main", "open_room", serde_json::json!({"server": server, "room": room, "message": message}));
    }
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
        .invoke_handler(tauri::generate_handler![call, pick_files, paste_files, paste_picture, open_link, take_link, notify, notify_room, in_voice, key_helper, in_sight, calls_quiet, pop_out, stop_sharing, hide_bar, capture_pick, capture_open, capture_show, download_show])
        .setup(|app| {
            let handle = app.handle().clone();
            let emit = {
                let handle = handle.clone();
                Arc::new(move |event: &str, payload: Value| {
                    if event == "share" {
                        windows::follow_share(&handle, &payload["event"]);
                    }
                    if event == "capture" {
                        windows::follow_capture(&handle, &payload);
                    }
                    let _ = handle.emit_to("main", event, payload);
                })
            };
            // None on a Mac: the parts of OBS that the app downloads are for Windows.
            let beside = if cfg!(target_os = "macos") { Default::default() } else { std::env::current_exe()?.with_file_name(if cfg!(windows) { "hearth-share.exe" } else { "hearth-share" }) };
            let places = Places {
                helper: beside, data: app.path().app_local_data_dir()?,
                obs: if cfg!(debug_assertions) { std::env::var_os("FIRESHARE_OBS").map(Into::into) } else { None },
            };
            // What the account's list of devices calls this one. Not the PC's name, which is
            // often the name of whoever owns it.
            let name = if cfg!(target_os = "macos") { "Hearth for Mac" } else { "Hearth for Windows" };
            let core = App::new(&app.path().app_config_dir()?, name, Box::new(SystemSecrets), places, emit);
            // Not when a link opened it, which would be lost.
            let quiet = std::env::args().any(|a| a == "--quiet");
            if core.setting("auto_update") == true && std::env::args().skip(1).all(|a| a == "--quiet") && core.updates.install_waiting(quiet) {
                std::process::exit(0);
            }
            tauri::async_runtime::spawn(core.clone().run());
            app.manage(core);
            app.manage(Link::default());
            app.manage(keys::Keys::new(handle.clone()));
            idle::watch(handle.clone());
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
        .expect("Hearth could not start");
    let ending = AtomicBool::new(false);
    app.run(move |app, event| {
        // Its icon in the Dock, after the window was closed.
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            windows::show(app);
        }
        // What is being recorded is saved before the app ends.
        if let RunEvent::ExitRequested { api, code, .. } = event && app.state::<Core>().capture.is_live() {
            api.prevent_exit();
            if !ending.swap(true, Ordering::Relaxed) {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    app.state::<Core>().capture.finish().await;
                    app.exit(code.unwrap_or(0));
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::room_link;

    #[test]
    fn what_a_notification_of_a_room_opens() {
        assert_eq!(room_link("fireshare://room/s1/4/120"), Some(("s1", 4, 120)));
        assert_eq!(room_link("fireshare://room/s1/4/120/"), Some(("s1", 4, 120)));
        for bad in ["fireshare://room/s1/4", "fireshare://room/s1/4/x", "fireshare://room/s1/4/1/2", "fireshare://private/s1/4"] {
            assert_eq!(room_link(bad), None);
        }
    }
}
