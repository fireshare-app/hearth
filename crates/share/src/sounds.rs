//! Which programs to take sound from when a whole screen is shared.
//!
//! Windows can give one program's sound together with that of every program it started, and
//! OBS takes it that way, found by one of the program's windows. "Everything except this
//! app" isn't on offer, so it is put together from the programs making sound.
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct Process {
    pub parent: u32,
    pub name: String,
    pub has_window: bool,
}

/// The parents of `pid`, nearest first, itself included.
fn line(pid: u32, all: &HashMap<u32, Process>) -> Vec<u32> {
    let mut out = vec![pid];
    while let Some(p) = all.get(out.last().unwrap()) {
        // Windows gives ids out again, so a chain can loop.
        if p.parent == 0 || out.contains(&p.parent) || out.len() > 32 || !all.contains_key(&p.parent) {
            break;
        }
        out.push(p.parent);
    }
    out
}

/// The programs to capture, each with whatever it started, so that every one of `sounding`
/// is heard once and nothing of `app` is.
pub fn choose(sounding: &[u32], all: &HashMap<u32, Process>, app: u32) -> Vec<u32> {
    let app_line: HashSet<u32> = line(app, all).into_iter().collect();
    let mut picked: Vec<u32> = Vec::new();
    for &pid in sounding {
        let up = line(pid, all);
        if pid == 0 || up.contains(&app) {
            continue; // the app's own voices and videos, which its web view plays
        }
        // The sound is often a helper process's: the window belongs to one above it.
        for candidate in up {
            let Some(p) = all.get(&candidate) else { break };
            // The desktop started nearly everything, this app too.
            if p.name.eq_ignore_ascii_case("explorer.exe") || app_line.contains(&candidate) {
                break;
            }
            if p.has_window {
                if !picked.contains(&candidate) {
                    picked.push(candidate);
                }
                break;
            }
        }
    }
    // A game started by its launcher comes with the launcher's sound: once is enough.
    let chosen: HashSet<u32> = picked.iter().copied().collect();
    picked.retain(|&p| !line(p, all)[1..].iter().any(|up| chosen.contains(up)));
    picked.sort_unstable();
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(list: &[(u32, u32, &str, bool)]) -> HashMap<u32, Process> {
        list.iter().map(|&(id, parent, name, has_window)| (id, Process { parent, name: name.into(), has_window })).collect()
    }

    #[test]
    fn everything_but_this_app() {
        let all = pc(&[(10, 0, "explorer.exe", true), (20, 10, "fireshare.exe", true), (21, 20, "msedgewebview2.exe", false),
                       (22, 21, "msedgewebview2.exe", false), (30, 10, "game.exe", true), (40, 10, "chrome.exe", true),
                       (41, 40, "chrome.exe", false), (50, 10, "tray.exe", false)]);
        assert_eq!(choose(&[22, 30, 41, 50, 0, 999], &all, 20), vec![30, 40]);
    }

    #[test]
    fn a_game_and_its_launcher_are_heard_once() {
        let all = pc(&[(1, 0, "explorer.exe", true), (2, 1, "steam.exe", true), (3, 2, "game.exe", true), (9, 1, "fireshare.exe", true)]);
        assert_eq!(choose(&[3, 2], &all, 9), vec![2]);
        assert_eq!(choose(&[3], &all, 9), vec![3]);
    }

    #[test]
    fn a_program_that_started_this_app_is_left_out() {
        // Taking its sound would take this app's with it.
        let all = pc(&[(1, 0, "explorer.exe", true), (2, 1, "browser.exe", true), (3, 2, "fireshare.exe", true), (4, 2, "browser.exe", false)]);
        assert_eq!(choose(&[4, 2], &all, 3), Vec::<u32>::new());
    }

    #[test]
    fn another_apps_web_view_counts_for_that_app() {
        let all = pc(&[(1, 0, "explorer.exe", true), (2, 1, "teams.exe", true), (3, 2, "msedgewebview2.exe", false), (9, 1, "fireshare.exe", true)]);
        assert_eq!(choose(&[3], &all, 9), vec![2]);
    }

    #[test]
    fn loops_end() {
        let all = pc(&[(5, 6, "a.exe", false), (6, 5, "b.exe", false), (9, 9, "fireshare.exe", true)]);
        assert_eq!(choose(&[5], &all, 9), Vec::<u32>::new());
    }
}
