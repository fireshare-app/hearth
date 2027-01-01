//! Started by a task in Windows' Task Scheduler, which gives it an administrator's rights without asking each time.
//! The app starts itself with `--install` and `--remove`, for which Windows does ask.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use fireshare_keys::{pipe, place, serve};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--install", person] => place::install(person),
        ["--remove"] => place::remove(),
        [] => {
            if let Some(me) = place::me() {
                let _ = serve::serve(&pipe::name(), &me, std::time::Duration::from_secs(15), |key| unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 });
            }
            0
        }
        _ => 2,
    });
}

#[cfg(not(windows))]
fn main() {}
