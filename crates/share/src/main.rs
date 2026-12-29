//! Fireshare's sharing helper. Started by the app with OBS's folder as its only argument; see
//! `protocol` for what goes over stdin and stdout.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod engine;
mod obs;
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
        eprintln!("This is part of Fireshare, which starts it when someone shares their screen.");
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
                if let Some(image) = sources::preview(&source) {
                    say(&Event::Preview { source, image });
                }
            }
            Ok(Request::Start(start)) if running.is_none() => {
                let (tx, rx) = channel();
                let root = root.clone();
                let thread = std::thread::spawn(move || {
                    engine::run(&root, *start, rx, say);
                    // A share is this program's last act: OBS isn't made to start twice, and
                    // ending here frees the graphics card whatever state a driver is in.
                    std::process::exit(0);
                });
                running = Some((tx, thread));
            }
            Ok(Request::SetBitrate { kbps }) => {
                if let Some((tx, _)) = &running {
                    let _ = tx.send(Command::Bitrate(kbps));
                }
            }
            Ok(Request::Stop) => {
                if let Some((tx, _)) = &running {
                    let _ = tx.send(Command::Stop);
                }
            }
            Ok(Request::Start(_)) | Err(_) => {}
        }
    }
    // The app is gone: nothing is shared without it.
    if let Some((tx, thread)) = running {
        let _ = tx.send(Command::Stop);
        let _ = thread.join();
    }
}
