//! Noticing that a game runs: the programs with a window are compared with what the game stores
//! say they installed, and with Windows' own list. Read on this PC, and told to nobody.
use super::settings::AddedGame;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub pid: u32,
    pub path: String,
    pub handle: i64,
    pub width: u32,
    pub height: u32,
}

/// What is known to be a game: a store's folder with everything in it, or one program.
#[derive(Debug, Default)]
pub struct Known {
    folders: Vec<(String, String)>,
    programs: HashMap<String, String>,
}

/// In a game's folder, or on Windows' list, and still no game.
const NOT_GAMES: [&str; 24] = [
    "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "galaxyclient.exe", "unitycrashhandler64.exe", "unitycrashhandler32.exe",
    "crashreportclient.exe", "crashpad_handler.exe", "easyanticheat.exe", "easyanticheat_eos.exe", "start_protected_game.exe", "beservice.exe", "vc_redist.x64.exe", "dxsetup.exe",
    "chrome.exe", "firefox.exe", "msedge.exe", "obs64.exe", "discord.exe", "explorer.exe", "hearth.exe", "wallpaper32.exe", "wallpaper64.exe",
];

fn plain(path: &str) -> String {
    let mut p = path.trim().trim_matches('"').replace('/', "\\").to_lowercase();
    while p.contains("\\\\") && !p.starts_with("\\\\") {
        p = p.replace("\\\\", "\\");
    }
    p.trim_end_matches('\\').into()
}

impl Known {
    pub fn folder(&mut self, folder: &str, name: &str) {
        let folder = plain(folder);
        // A drive by itself, or nothing, would make everything on it a game.
        if folder.matches('\\').count() >= 1 && folder.len() > 3 && !name.trim().is_empty() {
            self.folders.push((folder + "\\", name.trim().into()));
        }
    }

    pub fn program(&mut self, path: &str, name: &str) {
        if !name.trim().is_empty() {
            self.programs.entry(plain(path)).or_insert_with(|| name.trim().into());
        }
    }

    /// The name of the game a program belongs to. What someone added themselves comes first.
    pub fn name(&self, path: &str, added: &[AddedGame]) -> Option<String> {
        let path = plain(path);
        if let Some(g) = added.iter().find(|g| plain(&g.program) == path) {
            return Some(g.name.clone());
        }
        if NOT_GAMES.contains(&path.rsplit('\\').next().unwrap_or("")) {
            return None;
        }
        // The longest folder: a store's library can lie inside another's.
        let folder = self.folders.iter().filter(|(f, _)| path.starts_with(f.as_str())).max_by_key(|(f, _)| f.len());
        folder.map(|(_, name)| name.clone()).or_else(|| self.programs.get(&path).cloned())
    }

    pub fn names(&self) -> Vec<String> {
        let mut all: Vec<String> = self.folders.iter().map(|(_, n)| n.clone()).chain(self.programs.values().cloned()).collect();
        all.sort_by_key(|n| n.to_lowercase());
        all.dedup();
        all
    }
}

/// The `"key" "value"` pairs of Steam's files, in the order they come in, without their nesting.
fn pairs(text: &str) -> Vec<(String, String)> {
    let mut words = Vec::new();
    let (mut out, mut chars) = (Vec::new(), text.chars());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut word = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => word.extend(chars.next()),
                        '"' => break,
                        c => word.push(c),
                    }
                }
                words.push(word);
                if words.len() == 2 {
                    let value = words.pop().unwrap_or_default();
                    out.push((words.pop().unwrap_or_default().to_lowercase(), value));
                }
            }
            // What stood before it was a heading.
            '{' | '}' => words.clear(),
            _ => {}
        }
    }
    out
}

fn value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

pub fn steam(folder: &Path, known: &mut Known) {
    let text = std::fs::read_to_string(folder.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
    let mut libraries: Vec<String> = pairs(&text).into_iter().filter(|(k, _)| k == "path").map(|(_, v)| v).collect();
    if libraries.is_empty() {
        libraries.push(folder.to_string_lossy().into_owned());
    }
    for library in libraries {
        let apps = Path::new(&library).join("steamapps");
        for file in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let about = pairs(&std::fs::read_to_string(file.path()).unwrap_or_default());
            let (Some(title), Some(dir)) = (value(&about, "name"), value(&about, "installdir")) else { continue };
            // Not games: what others need to run.
            let tool = ["Steamworks Common", "Steam Linux Runtime", "Proton "].iter().any(|t| title.starts_with(t)) || title == "Wallpaper Engine" || title == "SteamVR";
            if !tool && !dir.contains("..") {
                known.folder(&apps.join("common").join(dir).to_string_lossy(), title);
            }
        }
    }
}

pub fn epic(manifests: &Path, known: &mut Known) {
    for file in std::fs::read_dir(manifests).into_iter().flatten().flatten() {
        let Some(about) = std::fs::read(file.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let is_game = about["AppCategories"].as_array().is_none_or(|c| c.iter().any(|c| c == "games"));
        if let (true, Some(folder), Some(name)) = (is_game, about["InstallLocation"].as_str(), about["DisplayName"].as_str()) {
            known.folder(folder, name);
        }
    }
}

/// A name for a program from its own file name: "TheGame-Win64-Shipping.exe" is "TheGame".
pub fn from_file(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let name = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
    ["-Win64-Shipping", "-WinGDK-Shipping", "-Win32-Shipping"].iter().fold(name, |n, end| n.strip_suffix(end).unwrap_or(n)).to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    pub pid: u32,
    pub handle: i64,
}

/// Which game is running now.
#[derive(Default)]
pub struct Watch {
    seen: BTreeMap<u32, Instant>,
    /// Those that couldn't be recorded: not tried again until they are started anew.
    left: HashSet<u32>,
    /// Those whose recording someone ended by hand, and whether they have been out of the game since.
    /// Coming back to it starts a new one.
    ended: BTreeMap<u32, bool>,
}

/// A window smaller than this is a launcher or a splash screen.
const SMALLEST: (u32, u32) = (640, 480);
const STEADY: Duration = Duration::from_secs(5);

impl Watch {
    /// The game that runs, and whether it has for long enough to be more than a launcher. `front` is the program
    /// whose window is in front, and between two windows there is none.
    pub fn look(&mut self, at: Instant, running: &[Program], front: Option<u32>, name: impl Fn(&str) -> Option<String>) -> Option<(Game, bool)> {
        let games: Vec<(Game, u64)> = running.iter().filter(|p| p.width >= SMALLEST.0 && p.height >= SMALLEST.1)
            .filter_map(|p| Some((Game { name: name(&p.path)?, pid: p.pid, handle: p.handle }, p.width as u64 * p.height as u64))).collect();
        let there: HashSet<u32> = games.iter().map(|(g, _)| g.pid).collect();
        self.seen.retain(|pid, _| there.contains(pid));
        self.left.retain(|pid| running.iter().any(|p| p.pid == *pid));
        self.ended.retain(|pid, out| {
            let back = *out && front == Some(*pid);
            *out |= front.is_some_and(|f| f != *pid);
            !back && running.iter().any(|p| p.pid == *pid)
        });
        for pid in there {
            self.seen.entry(pid).or_insert(at);
        }
        // The largest: a game rather than the launcher it left open.
        let (game, _) = games.into_iter().max_by_key(|(g, area)| (*area, std::cmp::Reverse(g.pid)))?;
        let steady = self.seen.get(&game.pid).is_some_and(|since| at - *since >= STEADY);
        Some((game, steady))
    }

    pub fn leave(&mut self, pid: u32) {
        self.left.insert(pid);
    }

    /// Its recording was ended by hand, in the game or out of it.
    pub fn end(&mut self, pid: u32, front: Option<u32>) {
        self.ended.insert(pid, front.is_some_and(|f| f != pid));
    }

    /// Whether it isn't to be recorded by itself now.
    pub fn is_left(&self, pid: u32) -> bool {
        self.left.contains(&pid) || self.ended.contains_key(&pid)
    }
}

#[cfg(test)]
mod tests {
    use super::super::library::testing::folder;
    use super::*;

    #[test]
    fn from_the_stores_own_files() {
        let data = folder("games");
        let (steam_folder, library) = (data.join("Steam"), data.join("Games"));
        for f in [steam_folder.join("steamapps"), library.join("steamapps"), data.join("epic")] {
            std::fs::create_dir_all(f).unwrap();
        }
        let escaped = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(steam_folder.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"label\"\t\t\"\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"730\"\t\t\"1\"\n\t\t}}\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}", escaped(&steam_folder), escaped(&library))).unwrap();
        let app = |name: &str, dir: &str| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n\t\"UserConfig\"\n\t{{\n\t\t\"name\"\t\t\"other\"\n\t}}\n}}");
        std::fs::write(steam_folder.join("steamapps/appmanifest_1.acf"), app("Path of Exile 2", "Path of Exile 2")).unwrap();
        std::fs::write(library.join("steamapps/appmanifest_2.acf"), app("The \\\"Best\\\" Game", "best")).unwrap();
        std::fs::write(library.join("steamapps/appmanifest_3.acf"), app("Steamworks Common Redistributables", "Shared")).unwrap();
        std::fs::write(library.join("steamapps/appmanifest_4.acf"), app("Sneaky", "..\\\\..")).unwrap();
        std::fs::write(library.join("steamapps/appmanifest_5.acf"), "\"AppState\" { \"name\" ").unwrap();
        std::fs::write(data.join("epic/a.item"), serde_json::json!({"DisplayName": "Rocket League", "InstallLocation": "D:\\Epic\\rocketleague", "AppCategories": ["public", "games"]}).to_string()).unwrap();
        std::fs::write(data.join("epic/b.item"), serde_json::json!({"DisplayName": "Everything", "InstallLocation": "D:\\"}).to_string()).unwrap();
        std::fs::write(data.join("epic/c.item"), serde_json::json!({"DisplayName": "Engine", "InstallLocation": "D:\\UE", "AppCategories": ["engines"]}).to_string()).unwrap();
        std::fs::write(data.join("epic/d.item"), "{").unwrap();
        let mut known = Known::default();
        steam(&steam_folder, &mut known);
        epic(&data.join("epic"), &mut known);
        known.program("C:\\Games\\Old\\old.exe", "Old Game");
        assert_eq!(known.names(), ["Old Game", "Path of Exile 2", "Rocket League", "The \"Best\" Game"]);
        let of = |path: &str| known.name(path, &[]);
        assert_eq!(of(&library.join("steamapps\\common\\best\\bin\\game.exe").to_string_lossy()).as_deref(), Some("The \"Best\" Game"));
        assert_eq!(of("d:/epic/RocketLeague/Binaries/Win64/RocketLeague.exe").as_deref(), Some("Rocket League"));
        assert_eq!(of("c:\\games\\old\\OLD.exe").as_deref(), Some("Old Game"));
        for path in ["D:\\Epic\\rocketleague2\\x.exe", "D:\\other.exe", "D:\\Epic\\rocketleague\\EasyAntiCheat.exe", ""] {
            assert_eq!(of(path), None, "{path}");
        }
        // Someone's own choice is above all of that.
        let added = [AddedGame { name: "Mine".into(), program: "D:\\Epic\\rocketleague\\EasyAntiCheat.exe".into() }];
        assert_eq!(known.name("d:\\epic\\rocketleague\\easyanticheat.exe", &added).as_deref(), Some("Mine"));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn when_one_runs() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let p = |pid, path: &str, width, height| Program { pid, path: path.into(), handle: pid as i64, width, height };
        let name = |path: &str| match path { "game" => Some("Game".to_string()), "launcher" => Some("Launcher".into()), _ => None };
        let mut w = Watch::default();
        assert!(w.look(t, &[p(1, "editor", 2000, 1000), p(2, "game", 600, 400)], None, name).is_none());
        let (launcher, game) = (p(3, "launcher", 1200, 700), p(4, "game", 2560, 1440));
        assert_eq!(w.look(s(1), std::slice::from_ref(&launcher), None, name).unwrap().0.name, "Launcher");
        // The game takes the launcher's place, and its time starts anew.
        let (g, steady) = w.look(s(7), &[launcher.clone(), game.clone()], None, name).unwrap();
        assert_eq!((g.name.as_str(), steady), ("Game", false));
        assert!(w.look(s(12), &[launcher.clone(), game.clone()], None, name).unwrap().1);
        w.leave(4);
        assert!(w.is_left(4));
        // Started again, it's another program, which nobody has said anything about.
        w.look(s(20), &[], None, name);
        assert!(!w.is_left(4));
        assert!(!w.look(s(21), &[p(9, "game", 2560, 1440)], None, name).unwrap().1);
    }

    #[test]
    fn ended_by_hand() {
        let t = Instant::now();
        let game = [Program { pid: 4, path: "game".into(), handle: 4, width: 2560, height: 1440 }];
        let mut w = Watch::default();
        let left = |w: &mut Watch, front| {
            w.look(t, &game, front, |_| Some("Game".into()));
            w.is_left(4)
        };
        // Ended out of the game: coming back is enough.
        w.end(4, Some(8));
        assert!(left(&mut w, Some(8)) && left(&mut w, None) && !left(&mut w, Some(4)));
        // Ended in the game, it stays ended for as long as they play on.
        w.end(4, Some(4));
        assert!(left(&mut w, Some(4)) && left(&mut w, None) && left(&mut w, Some(4)));
        assert!(left(&mut w, Some(8)) && !left(&mut w, Some(4)) && !left(&mut w, Some(4)));
        // One that couldn't be recorded isn't tried again each time they come back.
        w.leave(4);
        assert!(left(&mut w, Some(8)) && left(&mut w, Some(4)));
    }

    #[test]
    fn names_from_files() {
        assert_eq!(from_file("C:\\x\\MyGame-Win64-Shipping.exe"), "MyGame");
        assert_eq!((from_file("eldenring.exe"), from_file("odd")), ("eldenring".into(), "odd".into()));
    }
}
