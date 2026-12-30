//! A few words over the game, for two seconds: that it's being recorded, that a clip is saved.
//! It never takes the keyboard from the game, isn't in what is recorded, and is left out when
//! a game has the screen to itself. Then there is only the sound.
use crate::Core;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::webview::{NewWindowResponse, PermissionResponse};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const NAME: &str = "note";
/// The last note, so that an older one doesn't take it away.
static LAST: AtomicU64 = AtomicU64::new(0);

fn long(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// What there is to say, and whether it's good.
fn words(note: &Value) -> Option<(String, &'static str)> {
    let seconds = note["seconds"].as_f64().unwrap_or(0.0);
    Some(match note["what"].as_str()? {
        "started" if note["screen"] == true => ("Recording the full screen".into(), "on"),
        "started" => (format!("Recording {}", note["game"].as_str()?), "on"),
        "stopped" => (format!("Recording saved, {}", long(seconds)), "good"),
        "clipped" => (format!("Clipped the last {}", if seconds < 90.0 { format!("{seconds:.0} seconds") } else { format!("{:.0} minutes", seconds / 60.0) }), "good"),
        "marked" => (format!("Marked at {}", long(seconds)), "good"),
        "muted" => ("Your microphone isn't recorded".into(), "on"),
        "unmuted" => ("Your microphone is recorded".into(), "good"),
        "failed" => (note["text"].as_str()?.to_string(), "bad"),
        _ => return None,
    })
}

pub fn show(app: &AppHandle, note: &Value) {
    let Some((text, look)) = words(note) else { return };
    // The app itself says it where it's in front.
    let here = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    let Some(core) = app.try_state::<Core>() else { return };
    if here || !core.capture.settings().note || real::has_the_screen() {
        return;
    }
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let hash: String = url::form_urlencoded::byte_serialize(format!("{look} {text}").as_bytes()).collect::<String>().replace('+', "%20");
    let app = app.clone();
    // Windows are made on the main thread; waiting for that here would hold it up.
    std::thread::spawn(move || {
        let window = match app.get_webview_window(NAME) {
            Some(w) => w.eval(format!("location.hash = '{hash}'")).map(|()| w),
            None => make(&app, &hash),
        };
        let Ok(window) = window else { return };
        // It draws them before it's seen.
        std::thread::sleep(Duration::from_millis(120));
        let _ = app.run_on_main_thread({ let w = window.clone(); move || real::put(&w, true) });
        std::thread::sleep(Duration::from_secs(2));
        if LAST.load(Ordering::Relaxed) == number {
            let _ = app.run_on_main_thread(move || real::put(&window, false));
        }
    });
}

fn make(app: &AppHandle, hash: &str) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, NAME, WebviewUrl::App(format!("note.html#{hash}").into()))
        .title("Hearth")
        .inner_size(340.0, 46.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .content_protected(true)
        .background_color(tauri::window::Color(23, 49, 80, 255))
        .additional_browser_args(crate::windows::BROWSER)
        .on_navigation(crate::windows::is_ours)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .build()?;
    let _ = window.set_ignore_cursor_events(true);
    // Its page, the first time.
    std::thread::sleep(Duration::from_millis(400));
    Ok(window)
}

/// Nothing is recorded any more: its browser isn't kept in memory.
pub fn over(app: &AppHandle) {
    let (app, number) = (app.clone(), LAST.load(Ordering::Relaxed));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let live = app.try_state::<Core>().is_some_and(|c| c.capture.is_live());
        if !live && LAST.load(Ordering::Relaxed) == number && let Some(w) = app.get_webview_window(NAME) {
            let _ = w.destroy();
        }
    });
}

#[cfg(windows)]
mod real {
    use ::windows::Win32::Foundation::HWND;
    use ::windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
    use ::windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use ::windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, HWND_TOPMOST, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos};

    pub fn has_the_screen() -> bool {
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
    }

    /// By Windows' own call: Tauri's gives the window the keyboard as it shows it.
    pub fn put(window: &tauri::WebviewWindow, on: bool) {
        let Ok(handle) = window.hwnd() else { return };
        let handle = HWND(handle.0);
        unsafe {
            if !on {
                let _ = SetWindowPos(handle, None, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW);
                return;
            }
            // In the corner of the screen the game is on.
            let screen = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(screen, &mut about);
            let (mut dpi, mut _y) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y);
            let px = |n: i32| n * dpi as i32 / 96;
            let _ = SetWindowPos(handle, Some(HWND_TOPMOST), about.rcMonitor.right - px(340 + 18), about.rcMonitor.top + px(18), px(340), px(46), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

#[cfg(not(windows))]
mod real {
    pub fn has_the_screen() -> bool {
        true
    }
    pub fn put(_: &tauri::WebviewWindow, _: bool) {}
}

/// Said by Windows, which keeps it until someone is back at the PC: the recording had to end.
#[cfg(windows)]
pub fn toast(app: &AppHandle, title: &str, text: &str) {
    let xml = format!(
        "<toast launch=\"fireshare://capture/sessions\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>\
         <audio silent=\"true\"/><actions><action content=\"Open sessions\" activationType=\"protocol\" arguments=\"fireshare://capture/sessions\"/>\
         <action content=\"Storage settings\" activationType=\"protocol\" arguments=\"fireshare://capture/storage\"/></actions></toast>", safe(title), safe(text));
    say(app, &xml, None);
}

/// A private message or a mention in a room, from Windows. `opens` is what the app is opened with, and one from the same
/// conversation takes the place of the last.
#[cfg(windows)]
pub fn message(app: &AppHandle, title: &str, text: &str, opens: &str) {
    let xml = format!(
        "<toast launch=\"{0}\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>{1}</text><text>{2}</text></binding></visual>\
         <audio silent=\"true\"/></toast>", safe(opens), safe(title), safe(text));
    say(app, &xml, Some(opens));
}

/// Text that someone else wrote, as what it says in Windows' XML and nothing more.
#[cfg(any(windows, test))]
fn safe(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || *c == '\n').take(400).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(windows)]
fn say(app: &AppHandle, xml: &str, of: Option<&str>) {
    use ::windows::Data::Xml::Dom::XmlDocument;
    use ::windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use ::windows::core::HSTRING;
    let show = || -> ::windows::core::Result<()> {
        let page = XmlDocument::new()?;
        page.LoadXml(&HSTRING::from(xml))?;
        // The installer gives the app's shortcut this name, by which Windows knows its picture.
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app.config().identifier.as_str()))?.Show(&{
            let toast = ToastNotification::CreateToastNotification(&page)?;
            if let Some(of) = of {
                // Windows takes no more than 64.
                toast.SetTag(&HSTRING::from(of.chars().rev().take(60).collect::<String>()))?;
            }
            toast
        })
    };
    let _ = show();
}

#[cfg(not(windows))]
pub fn toast(_: &AppHandle, _: &str, _: &str) {}
#[cfg(not(windows))]
pub fn message(_: &AppHandle, _: &str, _: &str, _: &str) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_stays_text() {
        assert_eq!(safe("<a b=\"c\">&\u{1}\n"), "&lt;a b=&quot;c&quot;&gt;&amp;\n");
        assert_eq!(safe(&"x".repeat(9000)).len(), 400);
    }

    #[test]
    fn what_a_note_says() {
        let say = |v: Value| words(&v).map(|w| w.0);
        assert_eq!(say(json!({"what": "started", "game": "Valheim", "screen": false})).unwrap(), "Recording Valheim");
        assert_eq!(say(json!({"what": "stopped", "seconds": 3725.4})).unwrap(), "Recording saved, 1:02:05");
        assert_eq!(say(json!({"what": "clipped", "seconds": 30.0})).unwrap(), "Clipped the last 30 seconds");
        // What the uploads do isn't for the middle of a game.
        assert_eq!(say(json!({"what": "sent", "title": "x"})), None);
    }
}
