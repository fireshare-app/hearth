//! Hearth's sharing and recording helper. Started by the app with OBS's
//! folder as its only argument; see `protocol` for what goes over stdin and stdout.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod engine;
mod obs;
mod picture;
mod record;
#[cfg_attr(windows, path = "sources_windows.rs")]
#[cfg_attr(not(windows), path = "sources_test.rs")]
mod sources;

use engine::Command;
use fireshare_share::protocol::{Event, Request};
use std::io::{BufRead, Write};
use std::sync::mpsc::{Sender, channel};

pub fn say(event: &Event) {
    if let Ok(mut line) = serde_json::to_string(event) {
        line.push('\n');
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(line.as_bytes()).and_then(|_| out.flush());
    }
}

fn main() {
    let Some(root) = std::env::args_os().nth(1).map(std::path::PathBuf::from) else {
        eprintln!("This is part of Hearth, which starts it when someone shares their screen.");
        std::process::exit(2);
    };
    sources::prepare();
    let mut running: Option<(Sender<Command>, std::thread::JoinHandle<()>)> = None;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str::<Request>(&line) {
            Ok(Request::List) => {
                let (windows, screens) = sources::list();
                say(&Event::Sources { windows, screens });
            }
            Ok(Request::Preview { source }) => {
                // Said when there is none too, or the app waits for it.
                let image = sources::preview(&source).unwrap_or_default();
                say(&Event::Preview { source, image });
            }
            Ok(Request::Icon { handle }) => {
                let image = sources::icon(handle).unwrap_or_default();
                say(&Event::Icon { handle, image });
            }
            Ok(Request::Devices) => {
                let (microphones, speakers, one_for_both) = sources::devices();
                say(&Event::Devices { microphones, speakers, one_for_both });
            }
            Ok(act @ (Request::Start(_) | Request::Record(_) | Request::Formats)) if running.is_none() => {
                let (tx, rx) = channel();
                let root = root.clone();
                let thread = std::thread::spawn(move || {
                    match act {
                        Request::Start(start) => engine::run(&root, *start, rx, say),
                        Request::Record(what) => record::run(&root, *what, rx, say),
                        _ => record::formats(&root, say),
                    }
                    // This is the program's last act: OBS isn't made to start twice, and
                    // ending here frees the graphics card whatever state a driver is in.
                    std::process::exit(0);
                });
                running = Some((tx, thread));
            }
            Ok(Request::Start(_) | Request::Record(_) | Request::Formats) | Err(_) => {}
            Ok(other) => {
                if let (Some((tx, _)), Some(command)) = (&running, Command::from(other)) {
                    let _ = tx.send(command);
                }
            }
        }
    }
    // The app is gone: nothing is shared or recorded without it. A recording's file is finished.
    if let Some((tx, thread)) = running {
        let _ = tx.send(Command::Stop);
        let _ = thread.join();
    }
}
