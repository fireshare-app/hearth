//! Where the helper is, how it gets there, and how it is started.
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenElevationType, TokenElevationTypeLimited, TokenUser};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFilesX64, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub const PROGRAM: &str = "hearth-keys.exe";
/// How `install` and `remove` end, which is all that gets from there to the app.
pub const DONE: i32 = 0;
pub const OTHER_PERSON: i32 = 3;
pub const NOT_COPIED: i32 = 4;
pub const NO_TASK: i32 = 5;

const NO_WINDOW: u32 = 0x0800_0000;

/// Program Files, as Windows says: what the environment says could be changed by any program.
fn folder() -> Option<PathBuf> {
    let text = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, KF_FLAG_DEFAULT, None).ok()?;
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        text?
    };
    Some(Path::new(&text).join("Hearth"))
}

pub fn program() -> Option<PathBuf> {
    Some(folder()?.join(PROGRAM))
}

fn system() -> PathBuf {
    let mut buffer = [0; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    OsString::from_wide(&buffer[..n.min(260)]).into()
}

fn tasks(args: &[&str]) -> Command {
    let mut c = Command::new(system().join("schtasks.exe"));
    c.args(args).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

/// One for each person on this PC. They share the program.
fn task(person: &str) -> String {
    format!(r"\Hearth\Keys {person}")
}

pub fn program_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buffer, mut size) = ([0; 1024], 1024);
        let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        got.ok()?;
        Some(OsString::from_wide(&buffer[..size as usize]).into())
    }
}

/// What Windows says of this program's own rights.
fn token<T>(read: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let it = read(token);
    let _ = unsafe { CloseHandle(token) };
    it
}

/// Who runs this, by the name Windows has for the account.
pub fn me() -> Option<String> {
    token(|t| unsafe {
        // Aligned for the pointer it begins with.
        let (mut buffer, mut size) = ([0u64; 32], 0);
        GetTokenInformation(t, TokenUser, Some(buffer.as_mut_ptr().cast()), size_of_val(&buffer) as u32, &mut size).ok()?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    })
}

pub fn is_administrator() -> bool {
    token(|t| {
        let (mut is, mut size) = (TOKEN_ELEVATION::default(), 0);
        unsafe { GetTokenInformation(t, TokenElevation, Some((&raw mut is).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut size) }.ok()?;
        Some(is.TokenIsElevated != 0)
    }).unwrap_or(false)
}

/// Whether this person is an administrator whose programs run without those rights. For anyone else there is
/// nothing a helper could run as.
pub fn could_be() -> bool {
    token(|t| {
        let (mut kind, mut size) = (TOKEN_ELEVATION_TYPE::default(), 0);
        unsafe { GetTokenInformation(t, TokenElevationType, Some((&raw mut kind).cast()), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut size) }.ok()?;
        Some(kind == TokenElevationTypeLimited)
    }).unwrap_or(false)
}

/// Turned on for this person, as far as can be seen.
pub fn is_there() -> bool {
    program().is_some_and(|p| p.is_file()) && me().is_some_and(|me| tasks(&["/query", "/tn", &task(&me)]).status().is_ok_and(|s| s.success()))
}

/// Has Windows start it, which then ends by itself when nobody talks to it.
pub fn start() {
    if let Some(me) = me() {
        let _ = tasks(&["/run", "/tn", &task(&me)]).spawn();
    }
}

/// Runs `program` as administrator, which Windows asks the person about, and gives how it ended. None when they
/// said no, or it couldn't be started.
pub fn as_administrator(program: &Path, args: &str) -> Option<i32> {
    let (program, args) = (HSTRING::from(program), HSTRING::from(args));
    let mut about = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: SW_HIDE.0, ..Default::default()
    };
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let begun = ShellExecuteExW(&mut about).is_ok() && !about.hProcess.is_invalid();
        let mut code = None;
        if begun {
            let mut n = 0;
            if WaitForSingleObject(about.hProcess, INFINITE) == WAIT_OBJECT_0 && GetExitCodeProcess(about.hProcess, &mut n).is_ok() {
                code = Some(n as i32);
            }
            let _ = CloseHandle(about.hProcess);
        }
        if com {
            CoUninitialize();
        }
        code
    }
}

/// The task, as Windows' Task Scheduler takes it: only started when asked, and this person may start it but not change it.
pub fn about(person: &str, program: &Path) -> String {
    let program = program.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Lets Hearth hear your hotkeys in games that run as administrator. Hearth starts it, and it ends with Hearth.</Description>
    <SecurityDescriptor>D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;{person})</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers />
  <Principals>
    <Principal id="Person">
      <UserId>{person}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Person">
    <Exec><Command>"{program}"</Command></Exec>
  </Actions>
</Task>
"#)
}

/// Run as administrator. `person` is who asked: with someone else's password it would be that one's helper.
pub fn install(person: &str) -> i32 {
    let Some(me) = me().filter(|me| me == person && is_administrator()) else { return OTHER_PERSON };
    let (Some(folder), Some(program), Ok(this)) = (folder(), program(), std::env::current_exe()) else { return NOT_COPIED };
    if std::fs::create_dir_all(&folder).is_err() || !again(|| std::fs::copy(&this, &program).is_ok()) {
        return NOT_COPIED;
    }
    // In that folder, where nothing else can change it before it's read.
    let file = folder.join("task.xml");
    let text: Vec<u8> = std::iter::once(0xFEFF).chain(about(&me, &program).encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let made = std::fs::write(&file, text).is_ok() && tasks(&["/create", "/f", "/tn", &task(&me), "/xml", &file.to_string_lossy()]).status().is_ok_and(|s| s.success());
    let _ = std::fs::remove_file(file);
    if made {
        return DONE;
    }
    clear();
    NO_TASK
}

/// Run as administrator.
pub fn remove() -> i32 {
    let Some(me) = me() else { return OTHER_PERSON };
    let gone = tasks(&["/delete", "/f", "/tn", &task(&me)]).status().is_ok_and(|s| s.success());
    clear();
    if gone { DONE } else { NO_TASK }
}

/// The program goes with the last person's task.
fn clear() {
    let left = std::fs::read_dir(system().join(r"Tasks\Hearth")).is_ok_and(|mut all| all.next().is_some());
    if let (false, Some(program), Some(folder)) = (left, program(), folder()) {
        again(|| std::fs::remove_file(&program).is_ok() || !program.exists());
        // Only when nothing else is in it.
        let _ = std::fs::remove_dir(folder);
    }
}

/// It may still be ending, and can't be changed until then.
fn again(mut act: impl FnMut() -> bool) -> bool {
    (0..20).any(|n| {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
        act()
    })
}
