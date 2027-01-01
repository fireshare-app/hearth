//! What there is to share on Windows, and how OBS is told to capture it.
use crate::obs::{Data, Obs, c};
use base64::Engine;
use fireshare_share::about;
use fireshare_share::protocol::{Device, Heard, Record, Screen, Sound, Source, Start, Window};
use fireshare_share::sounds::{self, Process};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY, RECT, SIZE, TRUE};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, eCapture, eCommunications, eConsole, eRender,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, QUNS_RUNNING_D3D_FULL_SCREEN, SHCreateItemFromParsingName, SHQueryUserNotificationState, SIGDN_NORMALDISPLAY,
    SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR};

/// Pictures in the picker are at most this wide.
const PREVIEW: (i32, i32) = (320, 180);
/// Icons there are this wide and high.
const ICON: i32 = 48;
/// What Windows' taskbar knows an app by.
const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
/// Windows Graphics Capture, for both: it needs nothing put into the program captured.
const WGC: i64 = 2;
/// Whatever suits the screen: Windows' desktop duplication, which also shows a game that has
/// the screen to itself, or the one above where that can't be used.
const AUTO: i64 = 0;
const PRIORITY_TITLE: i64 = 1;
const PRIORITY_EXE: i64 = 2;

pub fn prepare() {
    unsafe {
        // Sizes in real pixels, whatever the screen's scaling.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())])
}

fn hwnd(handle: i64) -> HWND {
    HWND(handle as isize as *mut c_void)
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

fn title(w: HWND) -> String {
    let mut buffer = [0u16; 512];
    let n = unsafe { GetWindowTextW(w, &mut buffer) }.max(0) as usize;
    from_wide(&buffer[..n])
}

fn class(w: HWND) -> String {
    let mut buffer = [0u16; 256];
    let n = unsafe { GetClassNameW(w, &mut buffer) }.max(0) as usize;
    from_wide(&buffer[..n])
}

fn pid_of(w: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    pid
}

fn path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(from_wide(&buffer))
    }
}

fn file_of(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn exe(pid: u32) -> Option<String> {
    path(pid).map(|p| file_of(&p).to_string())
}

/// What a program from the Store is known by, or one that is installed like those.
fn packaged(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 256];
        let mut size = buffer.len() as u32;
        let ok = GetApplicationUserModelId(process, &mut size, Some(PWSTR(buffer.as_mut_ptr())));
        let _ = CloseHandle(process);
        ok.is_ok().then(|| from_wide(&buffer))
    }
}

/// The app a window is of, as it is in the Start menu. A window can say so itself: those of many
/// Store apps do, which belong to one program of Windows, and of websites installed as apps.
fn listed(w: HWND) -> Option<IShellItem> {
    unsafe {
        let said = SHGetPropertyStoreForWindow::<IPropertyStore>(w).and_then(|s| s.GetValue(&APP_ID)).map(|v| v.to_string()).unwrap_or_default();
        let id = if said.is_empty() { packaged(pid_of(w))? } else { said };
        SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None).ok()
    }
}

/// The program to name a window by. One that shows another's windows is known by that one:
/// steamwebhelper.exe is Steam to everyone.
fn known_by(pid: u32, all: &HashMap<u32, Process>) -> Option<String> {
    let own = path(pid)?;
    if file_of(&own).to_lowercase().contains("helper") && let Some(parent) = all.get(&pid).and_then(|p| path(p.parent)) {
        let folder = parent[..parent.len() - file_of(&parent).len()].to_lowercase();
        if !folder.is_empty() && own.to_lowercase().starts_with(&folder) {
            return Some(parent);
        }
    }
    Some(own)
}

fn name(w: HWND, all: &HashMap<u32, Process>) -> Option<String> {
    let listed = listed(w).and_then(|item| unsafe {
        let text = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        name.filter(|n| !n.is_empty())
    });
    listed.or_else(|| {
        let path = known_by(pid_of(w), all)?;
        let file = file_of(&path);
        Some(about::says(&path, "FileDescription").unwrap_or_else(|| file.strip_suffix(".exe").unwrap_or(file).to_string()))
    })
}

/// Every window at the top level, frontmost first.
fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, out: LPARAM) -> BOOL {
        unsafe { &mut *(out.0 as *mut Vec<HWND>) }.push(w);
        TRUE
    }
    let mut out: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut out as isize)) };
    out
}

/// One someone would call a window: seen, titled, and not a tool or a hidden store app's.
fn is_shareable(w: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(w).as_bool() || GetWindowTextLengthW(w) == 0 {
            return false;
        }
        let style = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
        if style.contains(WS_EX_TOOLWINDOW) || GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid()) && !style.contains(WS_EX_APPWINDOW) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        cloaked == 0 && !matches!(class(w).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}

/// How OBS is told which window: its title, class and program, with its own way of writing
/// the characters it splits them by.
fn describe(w: HWND) -> Option<String> {
    let escape = |t: String| t.replace('#', "#22").replace(':', "#3A");
    Some(format!("{}:{}:{}", escape(title(w)), escape(class(w)), escape(exe(pid_of(w))?)))
}

pub fn list() -> (Vec<Window>, Vec<Screen>) {
    let all = processes();
    let app = app();
    let mut seen = HashSet::new();
    let windows = all_windows().into_iter().filter(|&w| is_shareable(w)).filter_map(|w| {
        let pid = pid_of(w);
        // OBS finds a window by its description, and the frontmost of several alike: so only
        // that one is offered.
        if app == Some(pid) || !seen.insert(describe(w)?) {
            return None;
        }
        Some(Window {
            handle: w.0 as isize as i64,
            title: title(w),
            program: name(w, &all)?,
            minimized: unsafe { IsIconic(w) }.as_bool(),
        })
    }).collect();
    (windows, screens().into_iter().map(|s| s.0).collect())
}

/// The process that started this one: the app, whose own windows aren't offered.
fn app() -> Option<u32> {
    processes().get(&std::process::id()).map(|p| p.parent)
}

fn bounds(w: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32)
            .or_else(|_| GetWindowRect(w, &mut r)).ok()?;
    }
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

/// Every screen, with its place on the desktop and which graphics card it's on.
fn screens() -> Vec<(Screen, RECT)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { &mut *(out.0 as *mut Vec<HMONITOR>) }.push(m);
        TRUE
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut handles as isize)) };
    let mut out: Vec<(Screen, RECT)> = handles.into_iter().filter_map(|m| unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(m, (&raw mut info).cast()).as_bool() {
            return None;
        }
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // The name OBS knows it by, or the older one, as OBS itself falls back to.
        let named = EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME).as_bool();
        let id = if named { from_wide(&device.DeviceID) } else { from_wide(&info.szDevice) };
        let r = info.monitorInfo.rcMonitor;
        Some((Screen {
            id, name: String::new(), width: (r.right - r.left) as u32, height: (r.bottom - r.top) as u32,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        }, r))
    }).collect();
    out.sort_by_key(|(s, r)| (!s.primary, r.left, r.top));
    for (n, (s, _)) in out.iter_mut().enumerate() {
        s.name = format!("Screen {}", n + 1);
    }
    out
}

// ---------------------------------------------------------------------------
// What the engine asks
// ---------------------------------------------------------------------------

pub fn size(source: &Source) -> Option<(u32, u32)> {
    match source {
        Source::Window { handle } => {
            let w = hwnd(*handle);
            if unsafe { IsIconic(w) }.as_bool() {
                // Its size is a stand-in's while it's minimized; this is what it goes back to.
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                unsafe { GetWindowPlacement(w, &mut p) }.ok()?;
                let r = p.rcNormalPosition;
                return Some(((r.right - r.left).max(2) as u32, (r.bottom - r.top).max(2) as u32));
            }
            bounds(w).map(|r| ((r.right - r.left) as u32, (r.bottom - r.top) as u32))
        }
        Source::Screen { id } => screens().into_iter().find(|(s, _)| s.id == *id).map(|(s, _)| (s.width, s.height)),
    }
}

/// The first graphics card, which OBS uses too. Windows Graphics Capture works across them.
pub fn adapter(_source: &Source) -> u32 {
    0
}

/// How bright Windows shows plain white on the screen this is on, in nits: the "SDR content
/// brightness" of its HDR settings. With it, what isn't HDR looks to others as it does here.
pub fn white(source: &Source) -> Option<f32> {
    unsafe {
        let monitor = monitor(source)?;
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(monitor, (&raw mut info).cast()).as_bool() {
            return None;
        }
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).0 != 0 {
            return None;
        }
        let mut all = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut rest = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, all.as_mut_ptr(), &mut modes, rest.as_mut_ptr(), None).0 != 0 {
            return None;
        }
        all.iter().take(paths as usize).find_map(|path| {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId, id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo((&raw mut name).cast()) != 0 || name.viewGdiDeviceName != info.szDevice {
                return None;
            }
            let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                    adapterId: path.targetInfo.adapterId, id: path.targetInfo.id,
                },
                ..Default::default()
            };
            // In thousandths of 80 nits.
            (DisplayConfigGetDeviceInfo((&raw mut level).cast()) == 0 && level.SDRWhiteLevel > 0).then_some(level.SDRWhiteLevel as f32 * 80.0 / 1000.0)
        })
    }
}

fn monitor(source: &Source) -> Option<HMONITOR> {
    unsafe {
        Some(match source {
            Source::Window { handle } => MonitorFromWindow(hwnd(*handle), MONITOR_DEFAULTTONEAREST),
            Source::Screen { id } => MonitorFromRect(&screens().into_iter().find(|(s, _)| s.id == *id)?.1, MONITOR_DEFAULTTONEAREST),
        })
    }
}

/// Whether the screen this is on is in HDR now. Asked of the graphics driver, as OBS does:
/// Windows also calls a screen with many colours an advanced one.
pub fn is_hdr(source: &Source) -> bool {
    let Some(monitor) = monitor(source) else { return false };
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return false };
        (0..).map_while(|i| factory.EnumAdapters1(i).ok()).flat_map(|card| (0..).map_while(move |i| card.EnumOutputs(i).ok()))
            .filter_map(|o| o.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok())
            .any(|d| d.Monitor == monitor && d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
    }
}

pub fn still_there(source: &Source) -> bool {
    match source {
        Source::Window { handle } => unsafe { IsWindow(Some(hwnd(*handle))) }.as_bool(),
        // Looking through the screens costs more, and one going away shares nothing else.
        Source::Screen { .. } => true,
    }
}

pub fn picture(obs: &Obs, start: &Start, force_sdr: bool) -> Option<*mut c_void> {
    show(obs, &start.source, start.cursor, PRIORITY_TITLE, WGC, force_sdr)
}

/// What a recording sees. A game's window is found again by its program: many make a new one
/// when their settings change. Unless it's to be HDR, in normal colours also on an HDR screen:
/// OBS would make room for brighter ones than nearly any game has, and white would come out grey.
pub fn recorded(obs: &Obs, source: &Source, cursor: bool, hdr: bool) -> Option<*mut c_void> {
    show(obs, source, cursor, PRIORITY_EXE, AUTO, !hdr)
}

fn show(obs: &Obs, source: &Source, cursor: bool, priority: i64, screen_by: i64, force_sdr: bool) -> Option<*mut c_void> {
    let (id, settings) = match source {
        Source::Window { handle } => (
            "window_capture",
            Data::new(obs).str("window", &describe(hwnd(*handle))?).int("priority", priority).int("method", WGC)
                .bool("cursor", cursor).bool("client_area", true).bool("compatibility", false).bool("capture_audio", false)
                .bool("force_sdr", force_sdr),
        ),
        Source::Screen { id } => {
            screens().iter().find(|(s, _)| s.id == *id)?;
            ("monitor_capture", Data::new(obs).str("monitor_id", id).int("method", screen_by).bool("capture_cursor", cursor).bool("force_sdr", force_sdr))
        }
    };
    let p = unsafe { (obs.obs_source_create)(c(id).as_ptr(), c("picture").as_ptr(), settings.ptr(), null_mut()) };
    (!p.is_null()).then_some(p)
}

pub fn tick(_obs: &Obs, _start: &Start) {}

fn processes() -> HashMap<u32, Process> {
    let mut out = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            out.insert(entry.th32ProcessID, Process {
                parent: entry.th32ParentProcessID, name: from_wide(&entry.szExeFile), has_window: false,
            });
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

/// The processes making a sound now, on the speakers Windows uses.
fn sounding() -> windows::core::Result<Vec<u32>> {
    let mut out = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = speakers.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(i)?.cast()?;
            if session.GetState()? == AudioSessionStateActive && let Ok(pid) = session.GetProcessId() {
                out.push(pid);
            }
        }
    }
    Ok(out)
}

/// The programs whose sound to take now.
pub fn programs(start: &Start) -> Vec<u32> {
    match (&start.sound, &start.source) {
        (Sound::None, _) => vec![],
        (Sound::Program, Source::Window { handle }) => vec![pid_of(hwnd(*handle))],
        _ => {
            let mut all = processes();
            for w in all_windows() {
                if unsafe { IsWindowVisible(w) }.as_bool() && let Some(p) = all.get_mut(&pid_of(w)) {
                    p.has_window = true;
                }
            }
            sounds::choose(&sounding().unwrap_or_default(), &all, start.app_pid)
        }
    }
}

// ---------------------------------------------------------------------------
// What a recording asks besides
// ---------------------------------------------------------------------------

/// The size of what a window draws, without its frame.
pub fn inside(source: &Source) -> Option<(u32, u32)> {
    if let Source::Window { handle } = source && !unsafe { IsIconic(hwnd(*handle)) }.as_bool() {
        let mut r = RECT::default();
        if unsafe { GetClientRect(hwnd(*handle), &mut r) }.is_ok() && r.right > 1 && r.bottom > 1 {
            return Some((r.right as u32, r.bottom as u32));
        }
    }
    size(source)
}

/// The largest window of a program now: the game itself, not what it opened beside it.
pub fn window_of(pid: u32) -> Option<Source> {
    all_windows().into_iter().filter(|&w| unsafe { IsWindowVisible(w) }.as_bool() && pid_of(w) == pid)
        .filter_map(|w| inside(&Source::Window { handle: w.0 as isize as i64 }).map(|(a, b)| (a as u64 * b as u64, w)))
        .max_by_key(|(area, _)| *area).map(|(_, w)| Source::Window { handle: w.0 as isize as i64 })
}

pub fn screen_of(source: &Source) -> Option<Source> {
    let Source::Window { handle } = source else { return Some(source.clone()) };
    unsafe {
        let monitor = MonitorFromWindow(hwnd(*handle), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        screens().into_iter().find(|(_, r)| *r == info.rcMonitor).map(|(s, _)| Source::Screen { id: s.id })
    }
}

/// Whether the program's largest window covers all of the screen it's on.
pub fn fills_screen(pid: u32) -> bool {
    let Some(Source::Window { handle }) = window_of(pid) else { return false };
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        let known = GetMonitorInfoW(MonitorFromWindow(hwnd(handle), MONITOR_DEFAULTTONEAREST), &mut info).as_bool() && GetWindowRect(hwnd(handle), &mut r).is_ok();
        let screen = info.rcMonitor;
        known && r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
    }
}

pub fn runs(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0;
        let known = GetExitCodeProcess(process, &mut code).is_ok();
        let _ = CloseHandle(process);
        // STILL_ACTIVE
        known && code == 259
    }
}

/// Has the graphics card do what a recording needs at once instead of in turns with the game.
/// It's little, and measured beside a game that keeps the card busy, waiting for turns made one
/// frame in a hundred twice as long. OBS means to do the same, and doesn't manage without
/// being an administrator.
pub fn hurry() {
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn D3DKMTSetProcessSchedulingPriorityClass(process: windows::Win32::Foundation::HANDLE, class: i32) -> i32;
    }
    const HIGH: i32 = 4;
    unsafe { D3DKMTSetProcessSchedulingPriorityClass(windows::Win32::System::Threading::GetCurrentProcess(), HIGH) };
}

/// This thread only gets what time the others leave, the game's above all.
pub fn after_the_rest() {
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// Whether what someone types now goes to this program.
pub fn in_front(pid: u32) -> bool {
    pid_of(unsafe { GetForegroundWindow() }) == pid
}

/// The program someone uses now, if that is on the same screen as this.
pub fn front_on(source: &Source) -> Option<u32> {
    let front = unsafe { GetForegroundWindow() };
    (!front.is_invalid() && monitor(source) == Some(unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) })).then(|| pid_of(front))
}

/// Whether Windows says a game has a screen to itself.
pub fn has_the_screen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Programs people talk with, for when their voices play on the same device as the game.
const CHATS: [&str; 17] = ["discord", "discordptb", "discordcanary", "vesktop", "ts3client_win64", "ts3client_win32", "teamspeak", "teamspeak3", "mumble",
                           "element", "guilded", "slack", "ms-teams", "teams", "zoom", "skype", "telegram"];

/// One thing to listen to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Listen {
    Program(u32),
    Speakers(String),
    Microphone(String),
}

fn devices_of(all: &IMMDeviceEnumerator, flow: EDataFlow) -> windows::core::Result<Vec<Device>> {
    let list = unsafe { all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)? };
    Ok((0..unsafe { list.GetCount()? }).filter_map(|i| {
        let device = unsafe { list.Item(i) }.ok()?;
        let name = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()? }.to_string();
        Some(Device { id: id_of(&device)?, name })
    }).collect())
}

fn id_of(device: &IMMDevice) -> Option<String> {
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        text
    }
}

fn everything_there_is() -> Option<IMMDeviceEnumerator> {
    prepare();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
}

/// The speakers Windows uses, and those it gives to voices.
fn usual(all: &IMMDeviceEnumerator) -> (Option<String>, Option<String>) {
    let of = |role| unsafe { all.GetDefaultAudioEndpoint(eRender, role) }.ok().and_then(|d| id_of(&d));
    (of(eConsole), of(eCommunications))
}

/// Microphones, speakers, and whether games and voices play on the same ones.
pub fn devices() -> (Vec<Device>, Vec<Device>, bool) {
    let Some(all) = everything_there_is() else { return (vec![], vec![], true) };
    let (games, voices) = usual(&all);
    (devices_of(&all, eCapture).unwrap_or_default(), devices_of(&all, eRender).unwrap_or_default(), games == voices)
}

/// What to listen to for one part of a recording. More than one for voices, or none: nobody
/// is talking.
pub fn listen_to(heard: &Heard, record: &Record, everything: bool) -> Vec<Listen> {
    let Some(all) = everything_there_is() else { return vec![] };
    let named = |flow, wanted: &str| devices_of(&all, flow).unwrap_or_default().into_iter()
        .find(|d| d.id == wanted || d.name == wanted || wanted.contains(d.name.as_str())).map(|d| d.id);
    match heard {
        Heard::Game => match (record.pid, &record.source) {
            (Some(pid), _) => vec![Listen::Program(pid)],
            (None, Source::Window { handle }) => vec![Listen::Program(pid_of(hwnd(*handle)))],
            // Of the whole screen there is no one program.
            (None, Source::Screen { .. }) => vec![Listen::Speakers("default".into())],
        },
        Heard::Everything => vec![Listen::Speakers("default".into())],
        Heard::Microphone { device } => vec![Listen::Microphone(device.as_deref().and_then(|d| named(eCapture, d)).unwrap_or_else(|| "default".into()))],
        Heard::App => vec![Listen::Program(record.app_pid)],
        Heard::Chat { device } => {
            let (games, voices) = usual(&all);
            let device = device.as_deref().and_then(|d| named(eRender, d)).or(voices);
            match device {
                Some(device) if Some(&device) != games.as_ref() => vec![Listen::Speakers(device)],
                // The game plays there too, and would be in it twice.
                _ if everything => vec![],
                _ => {
                    let processes = processes();
                    let is_chat = |pid: &u32| processes.get(pid).is_some_and(|p| CHATS.contains(&p.name.to_lowercase().trim_end_matches(".exe")));
                    let mut windows: Vec<u32> = all_windows().into_iter().filter(|&w| unsafe { IsWindowVisible(w) }.as_bool()).map(pid_of).filter(is_chat).collect();
                    windows.sort_unstable();
                    windows.dedup();
                    windows.into_iter().map(Listen::Program).collect()
                }
            }
        }
    }
}

pub fn hear(obs: &Obs, what: &Listen) -> Option<*mut c_void> {
    let (kind, settings) = match what {
        Listen::Speakers(id) => ("wasapi_output_capture", Data::new(obs).str("device_id", id)),
        Listen::Microphone(id) => ("wasapi_input_capture", Data::new(obs).str("device_id", id)),
        Listen::Program(pid) => {
            let window = all_windows().into_iter().find(|&w| pid_of(w) == *pid && unsafe { IsWindowVisible(w) }.as_bool())?;
            ("wasapi_process_output_capture", Data::new(obs).str("window", &describe(window)?).int("priority", PRIORITY_EXE))
        }
    };
    let p = unsafe { (obs.obs_source_create)(c(kind).as_ptr(), c(&format!("{what:?}")).as_ptr(), settings.ptr(), null_mut()) };
    (!p.is_null()).then_some(p)
}

pub fn sound(obs: &Obs, pid: u32, start: &Start) -> Option<*mut c_void> {
    // OBS finds the program by one of its windows.
    let shared = match &start.source {
        Source::Window { handle } if pid_of(hwnd(*handle)) == pid => Some(hwnd(*handle)),
        _ => None,
    };
    let window = shared.or_else(|| all_windows().into_iter().find(|&w| pid_of(w) == pid && unsafe { IsWindowVisible(w) }.as_bool()))?;
    let settings = Data::new(obs).str("window", &describe(window)?).int("priority", if shared.is_some() { PRIORITY_TITLE } else { PRIORITY_EXE });
    let name = c(&format!("sound {pid}"));
    let p = unsafe { (obs.obs_source_create)(c"wasapi_process_output_capture".as_ptr(), name.as_ptr(), settings.ptr(), null_mut()) };
    (!p.is_null()).then_some(p)
}

// ---------------------------------------------------------------------------
// Pictures for the picker
// ---------------------------------------------------------------------------

/// A small picture of it, as an address an <img> takes. Made only while the picker is open.
pub fn preview(source: &Source) -> Option<String> {
    unsafe {
        let desktop = GetDC(None);
        let result = (|| match source {
            Source::Window { handle } => {
                let w = hwnd(*handle);
                if IsIconic(w).as_bool() {
                    return None;
                }
                let r = bounds(w)?;
                let size = (r.right - r.left, r.bottom - r.top);
                let full = Bitmap::new(desktop, size)?;
                // 2: PW_RENDERFULLCONTENT, without which most windows come out black.
                PrintWindow(w, full.dc, PRINT_WINDOW_FLAGS(2)).ok().ok()?;
                shrink(desktop, full.dc, (0, 0), size)
            }
            Source::Screen { id } => {
                let (_, r) = screens().into_iter().find(|(s, _)| s.id == *id)?;
                shrink(desktop, desktop, (r.left, r.top), (r.right - r.left, r.bottom - r.top))
            }
        })();
        ReleaseDC(None, desktop);
        result
    }
}

/// The icon of a window's app, as an address an <img> takes.
pub fn icon(handle: i64) -> Option<String> {
    let w = hwnd(handle);
    let item = listed(w).or_else(|| {
        let path = known_by(pid_of(w), &processes())?;
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }.ok()
    })?;
    unsafe {
        let bitmap = item.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: ICON, cy: ICON }, SIIGBF_ICONONLY).ok()?;
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: ICON, biHeight: ICON, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut pixels = vec![0u8; (ICON * ICON * 4) as usize];
        let mut about = BITMAP::default();
        let known = GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut about).cast())) != 0;
        let desktop = GetDC(None);
        let rows = GetDIBits(desktop, bitmap, 0, ICON as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, desktop);
        let _ = DeleteObject(bitmap.into());
        if !known || (about.bmWidth, about.bmHeight) != (ICON, ICON) || rows != ICON {
            return None;
        }
        straighten(&mut pixels);
        // An .ico file with the one picture: its header, what is in it, and the bitmap, which
        // counts the mask below it in its height. The mask is left clear, as it has transparency.
        let mask = (ICON as usize).div_ceil(32) * 4 * ICON as usize;
        let long = (40 + pixels.len() + mask) as u32;
        let mut file = vec![0, 0, 1, 0, 1, 0, ICON as u8, ICON as u8, 0, 0, 1, 0, 32, 0];
        file.extend_from_slice(&long.to_le_bytes());
        file.extend_from_slice(&22u32.to_le_bytes());
        let header = BITMAPINFOHEADER { biHeight: ICON * 2, ..header };
        file.extend_from_slice(std::slice::from_raw_parts((&raw const header).cast::<u8>(), 40));
        file.extend_from_slice(&pixels);
        file.resize(file.len() + mask, 0);
        Some(format!("data:image/x-icon;base64,{}", base64::engine::general_purpose::STANDARD.encode(file)))
    }
}

/// Windows gives colours already darkened by how clear they are, and an .ico has them as they
/// are. One where a colour is brighter than that allows wasn't darkened.
fn straighten(pixels: &mut [u8]) {
    if pixels.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|&c| c > p[3])) {
        return;
    }
    for p in pixels.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] > 0) {
        for i in 0..3 {
            p[i] = (p[i] as u32 * 255 / p[3] as u32) as u8;
        }
    }
}

struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
}

impl Bitmap {
    unsafe fn new(like: HDC, size: (i32, i32)) -> Option<Bitmap> {
        unsafe {
            let dc = CreateCompatibleDC(Some(like));
            let bitmap = CreateCompatibleBitmap(like, size.0, size.1);
            if dc.is_invalid() || bitmap.is_invalid() {
                return None;
            }
            Some(Bitmap { dc, bitmap, before: SelectObject(dc, bitmap.into()) })
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

unsafe fn shrink(like: HDC, from: HDC, at: (i32, i32), size: (i32, i32)) -> Option<String> {
    let scale = f64::min(PREVIEW.0 as f64 / size.0 as f64, PREVIEW.1 as f64 / size.1 as f64).min(1.0);
    let (w, h) = (((size.0 as f64 * scale) as i32).max(1), ((size.1 as f64 * scale) as i32).max(1));
    unsafe {
        let small = Bitmap::new(like, (w, h))?;
        SetStretchBltMode(small.dc, HALFTONE);
        StretchBlt(small.dc, 0, 0, w, h, Some(from), at.0, at.1, size.0, size.1, SRCCOPY).ok().ok()?;
        // Rows of a 24-bit bitmap are padded to four bytes.
        let row = (w as usize * 3).div_ceil(4) * 4;
        let mut pixels = vec![0u8; row * h as usize];
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 24,
            biCompression: BI_RGB.0, biSizeImage: pixels.len() as u32, ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        if GetDIBits(small.dc, small.bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) != h {
            return None;
        }
        // The file's own header, then the bitmap's, then the pixels.
        let mut file = Vec::with_capacity(54 + pixels.len());
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&54u32.to_le_bytes());
        file.extend_from_slice(std::slice::from_raw_parts((&raw const header).cast::<u8>(), 40));
        file.extend_from_slice(&pixels);
        Some(format!("data:image/bmp;base64,{}", base64::engine::general_purpose::STANDARD.encode(file)))
    }
}
