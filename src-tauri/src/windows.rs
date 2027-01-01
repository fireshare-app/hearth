//! The window, the tray, and the bar that is there while sharing.
use crate::{Core, note};
use fireshare_core::Error;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{App, AppHandle, DragDropEvent, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The same for all windows, which share a browser. Tauri's own, and sound without a click:
/// the voice frame is never clicked. LocalNetworkAccess keeps websites off the machines of a
/// home network, and would keep voice off a server that is one. The only websites here are the
/// players in tauri.conf.json's `frame-src`, once someone plays a video of theirs.
pub const BROWSER: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,LocalNetworkAccessChecks,\
                       LocalNetworkAccessChecksWebSockets,LocalNetworkAccessChecksWebRTC --autoplay-policy=no-user-gesture-required";

pub fn is_ours(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        // Windows asks about the page alone, other systems about the frames in it as well.
        "fsvoice" => cfg!(not(windows)),
        "http" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

/// Not when it's minimized, in the tray, or behind others: a page isn't told of the last. It's looked for at nine
/// places, as a window that leaves only a sliver of it may as well hide it.
#[cfg(windows)]
pub fn in_sight(window: &tauri::WebviewWindow) -> bool {
    use ::windows::Win32::Foundation::{POINT, RECT};
    use ::windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowRect, IsIconic, IsWindowVisible, WindowFromPoint};
    let Ok(ours) = window.hwnd() else { return true };
    // Tauri has another version of the same type.
    let ours = ::windows::Win32::Foundation::HWND(ours.0);
    let mut r = RECT::default();
    unsafe {
        if !IsWindowVisible(ours).as_bool() || IsIconic(ours).as_bool() || GetWindowRect(ours, &mut r).is_err() {
            return false;
        }
        let at = |n: i32| POINT { x: r.left + (r.right - r.left) * (1 + 2 * (n % 3)) / 6, y: r.top + (r.bottom - r.top) * (1 + 2 * (n / 3)) / 6 };
        (0..9).any(|n| GetAncestor(WindowFromPoint(at(n)), GA_ROOT) == ours)
    }
}

#[cfg(not(windows))]
pub fn in_sight(_: &tauri::WebviewWindow) -> bool {
    true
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
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Hearth")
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
        });
    // A Mac's own three buttons, over the app's title bar.
    #[cfg(target_os = "macos")]
    let builder = builder.decorations(true).title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    let window = builder.build()?;
    keep_movable(&window);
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

    let open = MenuItem::with_id(app, "open", "Open Hearth", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let tray = TrayIconBuilder::with_id("tray").tooltip("Hearth").menu(&Menu::with_items(app, &[&open, &quit])?)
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
    tray.icon(TRAY).build(app)?;
    Ok(())
}

/// On the main thread. See drag.rs.
fn keep_movable(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Ok(handle) = window.hwnd() {
        crate::drag::keep(handle.0);
    }
    #[cfg(not(windows))]
    let _ = window;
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

/// A clip, a picture or a shared screen in a window of its own, which this gives the label of. It
/// has no capability, so it can call nothing: what it shows is in its address, which the interface
/// wrote (`encodeURIComponent`).
pub fn pop_out(app: &AppHandle, title: &str, about: &str, width: f64, height: f64) -> Result<String, Error> {
    static COUNT: AtomicU32 = AtomicU32::new(1);
    let encoded = about.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.!~*'()%".contains(&b));
    if !encoded || about.len() > 8 * 1024 || !width.is_finite() || !height.is_finite() {
        return Err(Error::new("args", "That can't be opened in a window."));
    }
    let title: String = title.chars().filter(|c| !c.is_control()).take(120).collect();
    let label = format!("{POPOUT}{}", COUNT.fetch_add(1, Ordering::Relaxed));
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App(format!("popout.html#{about}").into()))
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
        .map(|_| label)
        .map_err(|_| Error::new("app", "The window couldn't be opened. Try again."))
}

/// What a recording does that someone should see outside the app's window.
pub fn follow_capture(app: &AppHandle, event: &Value) {
    let about = &event["about"];
    match event["is"].as_str() {
        Some("state") => {
            let live = &about["live"];
            if let Some(tray) = app.tray_by_id("tray") {
                let what = if live["screen"] == true { "the full screen" } else { live["game"].as_str().unwrap_or_default() };
                let text = if live["file"] == true { format!("Hearth, recording {what}") } else if live["replay"] == true { "Hearth, replay ready".into() } else { "Hearth".into() };
                // Windows takes no more than 127.
                let _ = tray.set_tooltip(Some(text.chars().take(120).collect::<String>()));
                let _ = tray.set_icon(Some(icon(live["file"] == true)));
            }
            if live.is_null() {
                note::over(app);
            }
        }
        Some("note") => {
            note::show(app, about);
            if about["full"] == true {
                note::toast(app, "Recording stopped and saved", &format!("{} is almost full and no session could be deleted.", about["drive"].as_str().unwrap_or("The drive")));
            }
        }
        _ => {}
    }
}

/// Keys that were pressed and couldn't do it, which is said as any failure is.
pub fn failed(app: &AppHandle, e: &Error) {
    let event = json!({"is": "note", "about": {"what": "failed", "text": e.text}});
    follow_capture(app, &event);
    let _ = app.emit_to("main", "capture", event);
}

/// Drawn for small sizes, with larger eyes. The window's icon is the largest one, made smaller.
const TRAY: tauri::image::Image<'static> = tauri::include_image!("icons/32x32.png");

/// The tray's icon, with a red dot on it while it records.
fn icon(red: bool) -> tauri::image::Image<'static> {
    let (w, h) = (TRAY.width(), TRAY.height());
    let mut rgba = TRAY.rgba().to_vec();
    if red {
        let r = w as f32 * 0.24;
        let (cx, cy) = (w as f32 - r - 1.0, h as f32 - r - 1.0);
        for y in 0..h {
            for x in 0..w {
                let away = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                let at = ((y * w + x) * 4) as usize;
                if away <= r {
                    rgba[at..at + 4].copy_from_slice(&[230, 20, 45, 255]);
                }
            }
        }
    }
    tauri::image::Image::new_owned(rgba, w, h)
}

/// While something is shared a bar on top says so and ends it, until it's hidden. That lasts for
/// this share: it's still there, so nothing makes another. It is left out of the share itself.
pub fn follow_share(app: &AppHandle, event: &Value) {
    match event["event"].as_str() {
        Some("live") if app.get_webview_window("bar").is_none() => {
            let app = app.clone();
            // Windows are made on the main thread; waiting for that here would hold it up.
            std::thread::spawn(move || {
                let (width, height) = (320.0, 48.0);
                let mut bar = WebviewWindowBuilder::new(&app, "bar", WebviewUrl::App("bar.html".into()))
                    .title("You're sharing your screen")
                    .inner_size(width, height)
                    .resizable(false)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focused(false)
                    .content_protected(true)
                    .background_color(tauri::window::Color(16, 36, 58, 255))
                    .additional_browser_args(BROWSER)
                    .on_navigation(is_ours)
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .on_download(|_, _| false)
                    .on_permission_request(|_, _| PermissionResponse::Deny);
                if let Ok(Some(screen)) = app.primary_monitor() {
                    let size = screen.size().to_logical::<f64>(screen.scale_factor());
                    bar = bar.position((size.width - width) / 2.0, 8.0);
                }
                if let Ok(bar) = bar.build() {
                    let _ = app.run_on_main_thread(move || keep_movable(&bar));
                }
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
