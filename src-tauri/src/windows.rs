//! The window, the tray, and the bar that is there while sharing.
use crate::Core;
use fireshare_core::Error;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{App, AppHandle, DragDropEvent, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The same for all windows, which share a browser. Tauri's own, and sound without a click:
/// the voice frame is never clicked. LocalNetworkAccess keeps websites off the machines of a
/// home network, and would keep voice off a server that is one. No website is ever open here.
const BROWSER: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,LocalNetworkAccessChecks,\
                       LocalNetworkAccessChecksWebSockets,LocalNetworkAccessChecksWebRTC --autoplay-policy=no-user-gesture-required";

fn is_ours(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        // Windows asks about the page alone, other systems about the frames in it as well.
        "fsvoice" => cfg!(not(windows)),
        "http" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

/// Files over the window, and let go there. The page sees to where in it that is.
fn dragged(app: &AppHandle, event: &DragDropEvent) {
    let (name, payload) = match event {
        DragDropEvent::Enter { position, .. } | DragDropEvent::Over { position } => ("dragging", json!([position.x, position.y])),
        DragDropEvent::Drop { paths, position } => {
            ("files", json!({"files": app.state::<Core>().add_files(paths.clone()), "at": [position.x, position.y]}))
        }
        _ => ("dragging", Value::Null),
    };
    let _ = app.emit_to("main", name, payload);
}

pub fn open(app: &App) -> tauri::Result<()> {
    let quiet = std::env::args().any(|a| a == "--quiet");
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Fireshare")
        .inner_size(1280.0, 800.0)
        .min_inner_size(940.0, 560.0)
        .decorations(false)
        .visible(!quiet)
        .background_color(tauri::window::Color(2, 10, 20, 255))
        .additional_browser_args(BROWSER)
        // It shows the app and nothing else, whatever a link or a script tries.
        .on_navigation(is_ours)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Microphone | PermissionKind::Autoplay => PermissionResponse::Allow,
            _ => PermissionResponse::Deny,
        })
        .build()?;
    let app_handle = app.handle().clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            if app_handle.state::<Core>().setting("close_quits") != true {
                api.prevent_close();
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else {
                app_handle.exit(0);
            }
        }
        WindowEvent::DragDrop(event) => dragged(&app_handle, event),
        _ => {}
    });

    let open = MenuItem::with_id(app, "open", "Open Fireshare", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("tray").tooltip("Fireshare").menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// What the labels of these windows begin with.
pub const POPOUT: &str = "popout-";

/// A clip or picture in a window of its own. It has no capability, so it can call nothing: what
/// it shows is in its address, which the interface wrote (`encodeURIComponent`).
pub fn pop_out(app: &AppHandle, title: &str, about: &str, width: f64, height: f64) -> Result<(), Error> {
    static COUNT: AtomicU32 = AtomicU32::new(1);
    let encoded = about.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.!~*'()%".contains(&b));
    if !encoded || about.len() > 8 * 1024 || !width.is_finite() || !height.is_finite() {
        return Err(Error::new("args", "That can't be opened in a window."));
    }
    let title: String = title.chars().filter(|c| !c.is_control()).take(120).collect();
    let label = format!("{POPOUT}{}", COUNT.fetch_add(1, Ordering::Relaxed));
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("popout.html#{about}").into()))
        .title(title)
        .inner_size(width.clamp(320.0, 1100.0), height.clamp(200.0, 720.0))
        .min_inner_size(240.0, 150.0)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .additional_browser_args(BROWSER)
        .on_navigation(is_ours)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .build()
        .map(|_| ())
        .map_err(|_| Error::new("app", "The window couldn't be opened. Try again."))
}

/// While something is shared there is always a bar on top that says so and ends it. It is
/// left out of the share itself.
pub fn follow_share(app: &AppHandle, event: &Value) {
    match event["event"].as_str() {
        Some("live") if app.get_webview_window("bar").is_none() => {
            let app = app.clone();
            // Windows are made on the main thread; waiting for that here would hold it up.
            std::thread::spawn(move || {
                let width = 300.0;
                let mut bar = WebviewWindowBuilder::new(&app, "bar", WebviewUrl::App("bar.html".into()))
                    .title("You're sharing your screen")
                    .inner_size(width, 44.0)
                    .resizable(false)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focused(false)
                    .content_protected(true)
                    .background_color(tauri::window::Color(10, 39, 68, 255))
                    .additional_browser_args(BROWSER)
                    .on_navigation(is_ours)
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .on_download(|_, _| false)
                    .on_permission_request(|_, _| PermissionResponse::Deny);
                if let Ok(Some(screen)) = app.primary_monitor() {
                    let size = screen.size().to_logical::<f64>(screen.scale_factor());
                    bar = bar.position((size.width - width) / 2.0, 8.0);
                }
                let _ = bar.build();
            });
        }
        Some("stopped") => {
            if let Some(bar) = app.get_webview_window("bar") {
                let _ = bar.destroy();
            }
        }
        _ => {}
    }
}
