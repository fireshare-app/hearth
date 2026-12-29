//! What there is to share on Windows, and how OBS is told to capture it.
use crate::obs::{Data, Obs, c};
use base64::Engine;
use fireshare_share::protocol::{Screen, Sound, Source, Start, Window};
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
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, PWSTR};

/// Pictures in the picker are at most this wide.
const PREVIEW: (i32, i32) = (320, 180);
/// Windows Graphics Capture, for both: it needs nothing put into the program captured.
const WGC: i64 = 2;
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

fn exe(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        ok.ok()?;
        from_wide(&buffer).rsplit('\\').next().map(str::to_string)
    }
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
    let app = app();
    let mut seen = HashSet::new();
    let windows = all_windows().into_iter().filter(|&w| is_shareable(w)).filter_map(|w| {
        let pid = pid_of(w);
        // OBS finds a window by its description, and the frontmost of several alike: so only
        // that one is offered.
        if app == Some(pid) || !seen.insert(describe(w)?) {
            return None;
        }
        let program = exe(pid)?;
        Some(Window {
            handle: w.0 as isize as i64,
            title: title(w),
            program: program.strip_suffix(".exe").unwrap_or(&program).to_string(),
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
        let monitor = match source {
            Source::Window { handle } => MonitorFromWindow(hwnd(*handle), MONITOR_DEFAULTTONEAREST),
            Source::Screen { id } => MonitorFromRect(&screens().into_iter().find(|(s, _)| s.id == *id)?.1, MONITOR_DEFAULTTONEAREST),
        };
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

pub fn still_there(source: &Source) -> bool {
    match source {
        Source::Window { handle } => unsafe { IsWindow(Some(hwnd(*handle))) }.as_bool(),
        // Looking through the screens costs more, and one going away shares nothing else.
        Source::Screen { .. } => true,
    }
}

pub fn picture(obs: &Obs, start: &Start) -> Option<*mut c_void> {
    let (id, settings) = match &start.source {
        Source::Window { handle } => (
            "window_capture",
            Data::new(obs).str("window", &describe(hwnd(*handle))?).int("priority", PRIORITY_TITLE).int("method", WGC)
                .bool("cursor", start.cursor).bool("client_area", true).bool("compatibility", false).bool("capture_audio", false),
        ),
        Source::Screen { id } => {
            screens().iter().find(|(s, _)| s.id == *id)?;
            ("monitor_capture", Data::new(obs).str("monitor_id", id).int("method", WGC).bool("capture_cursor", start.cursor))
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
