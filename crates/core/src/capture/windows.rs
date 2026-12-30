//! What is asked of Windows itself. Elsewhere there is nothing to capture.
use super::games::{Known, Program};
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod real {
    use super::*;
    use crate::capture::games;
    use ::windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, SYSTEMTIME};
    use ::windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use ::windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyW, RegGetValueW, RegOpenKeyW};
    use ::windows::Win32::System::SystemInformation::GetLocalTime;
    use ::windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use ::windows::Win32::UI::Shell::{FILEOPERATION_FLAGS, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOLDERID_Downloads, FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEOPSTRUCTW, SHFileOperationW, SHGetKnownFolderPath};
    use ::windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible};
    use std::os::windows::ffi::OsStrExt;
    use ::windows::core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR};

    /// How much is free for this account, and how large the drive is. The folder may not be there yet.
    pub fn drive(folder: &Path) -> Option<(u64, u64)> {
        let there = folder.ancestors().find(|f| f.is_dir())?;
        let (mut free, mut total) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(there.as_os_str()), Some(&mut free), Some(&mut total), None) }.ok()?;
        Some((free, total))
    }

    fn folder_of(folder: &GUID, name: &str) -> PathBuf {
        let known = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }.ok().and_then(|p| unsafe {
            let text = p.to_string().ok();
            ::windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
            text
        });
        known.map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join(name))).unwrap_or_else(|| Path::new("C:\\").join(name))
    }

    pub fn videos() -> PathBuf {
        folder_of(&FOLDERID_Videos, "Videos")
    }

    pub fn downloads() -> PathBuf {
        folder_of(&FOLDERID_Downloads, "Downloads")
    }

    /// "2026-12-28 20-02-14"
    pub fn time() -> String {
        let t: SYSTEMTIME = unsafe { GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }

    /// The program whose window is in front.
    pub fn in_front() -> Option<u32> {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        (pid != 0).then_some(pid)
    }

    /// Into the recycle bin.
    pub fn recycle(file: &Path) -> bool {
        let from: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
        let mut what = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()),
            fFlags: FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0).0 as u16, ..Default::default()
        };
        unsafe { SHFileOperationW(&mut what) == 0 && !what.fAnyOperationsAborted.as_bool() && !file.exists() }
    }

    /// The programs with a window, each with its largest.
    pub fn programs() -> Vec<Program> {
        unsafe extern "system" fn each(w: HWND, all: LPARAM) -> BOOL {
            unsafe {
                if IsWindowVisible(w).as_bool() {
                    (*(all.0 as *mut Vec<HWND>)).push(w);
                }
            }
            true.into()
        }
        let mut windows: Vec<HWND> = Vec::new();
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut windows as isize)) };
        let mut out: Vec<Program> = Vec::new();
        for w in windows {
            let (mut pid, mut r) = (0, RECT::default());
            unsafe {
                GetWindowThreadProcessId(w, Some(&mut pid));
                // One that is minimized is still running, and has no size.
                if pid == 0 || GetClientRect(w, &mut r).is_err() {
                    continue;
                }
            }
            let (width, height) = if unsafe { IsIconic(w) }.as_bool() { (640, 480) } else { (r.right.max(0) as u32, r.bottom.max(0) as u32) };
            if width < 640 || height < 480 {
                continue;
            }
            let area = |p: &Program| p.width as u64 * p.height as u64;
            let this = Program { pid, path: String::new(), handle: w.0 as isize as i64, width, height };
            match out.iter_mut().find(|p| p.pid == pid) {
                Some(p) if area(p) < area(&this) => *p = Program { path: std::mem::take(&mut p.path), ..this },
                Some(_) => {}
                None => out.extend(path_of(pid).map(|path| Program { path, ..this })),
            }
        }
        out
    }

    fn path_of(pid: u32) -> Option<String> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
            let _ = CloseHandle(process);
            got.ok()?;
            Some(String::from_utf16_lossy(&buffer[..size as usize]))
        }
    }

    fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
        let mut buffer = vec![0u16; 2048];
        let mut size = buffer.len() as u32 * 2;
        let got = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) };
        got.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)])).filter(|t| !t.is_empty())
    }

    fn below(root: HKEY, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let mut open = HKEY::default();
            if RegOpenKeyW(root, &HSTRING::from(key), &mut open).is_err() {
                return out;
            }
            let mut name = [0u16; 256];
            while out.len() < 5000 && RegEnumKeyW(open, out.len() as u32, Some(&mut name)).is_ok() {
                out.push(PCWSTR(name.as_ptr()).to_string().unwrap_or_default());
            }
            let _ = RegCloseKey(open);
        }
        out
    }

    /// The name a program gives itself, in its own file.
    pub fn product(path: &str) -> Option<String> {
        unsafe {
            let file = HSTRING::from(path);
            let size = GetFileVersionInfoSizeW(&file, None);
            if size == 0 || size > 1024 * 1024 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
            let ask = |what: &str| {
                let (mut at, mut long) = (std::ptr::null_mut(), 0);
                (VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(what), &mut at, &mut long).as_bool() && !at.is_null() && long > 0).then_some((at, long))
            };
            let (languages, long) = ask("\\VarFileInfo\\Translation")?;
            if long < 4 {
                return None;
            }
            let language = std::slice::from_raw_parts(languages.cast::<u16>(), 2);
            let (at, long) = ask(&format!("\\StringFileInfo\\{:04x}{:04x}\\ProductName", language[0], language[1]))?;
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), long as usize));
            let name: String = name.trim_matches(['\0', ' ']).chars().take(100).collect();
            // What a game's engine puts there when nobody changed it.
            (!name.is_empty() && !["UnrealEngine", "Unreal Engine", "BootstrapPackagedGame"].contains(&name.as_str())).then_some(name)
        }
    }

    pub fn known() -> Known {
        let mut known = Known::default();
        if let Some(folder) = text(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath") {
            games::steam(Path::new(&folder), &mut known);
        }
        if let Some(data) = std::env::var_os("ProgramData") {
            games::epic(&Path::new(&data).join("Epic\\EpicGamesLauncher\\Data\\Manifests"), &mut known);
        }
        let gog = "SOFTWARE\\WOW6432Node\\GOG.com\\Games";
        for game in below(HKEY_LOCAL_MACHINE, gog) {
            let key = format!("{gog}\\{game}");
            if let (Some(folder), Some(name)) = (text(HKEY_LOCAL_MACHINE, &key, "path"), text(HKEY_LOCAL_MACHINE, &key, "gameName")) {
                known.folder(&folder, &name);
            }
        }
        // Windows' own, which Game Bar keeps. It has paths and no names, and games long gone.
        let own = "System\\GameConfigStore\\Children";
        for game in below(HKEY_CURRENT_USER, own) {
            if let Some(path) = text(HKEY_CURRENT_USER, &format!("{own}\\{game}"), "MatchedExeFullPath").filter(|p| known.name(p, &[]).is_none() && Path::new(p).is_file()) {
                known.program(&path, &product(&path).unwrap_or_else(|| games::from_file(&path)));
            }
        }
        known
    }
}

#[cfg(not(windows))]
mod real {
    use super::*;

    pub fn drive(_folder: &Path) -> Option<(u64, u64)> {
        None
    }
    pub fn videos() -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Movies")
    }
    pub fn downloads() -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Downloads")
    }
    pub fn time() -> String {
        super::super::library::now().to_string()
    }
    pub fn in_front() -> Option<u32> {
        None
    }
    pub fn recycle(_file: &Path) -> bool {
        false
    }
    pub fn programs() -> Vec<Program> {
        vec![]
    }
    pub fn product(_path: &str) -> Option<String> {
        None
    }
    pub fn known() -> Known {
        Known::default()
    }
}

pub use real::*;
