//! The part of the settings that isn't about this PC goes with the account on the home server,
//! so another PC starts with the same. What comes from there is read as any settings are,
//! within bounds, and can't name a folder, a program or a device here.
use super::settings::Settings;
use crate::app::App;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;

const PATH: &str = "/api/app/capture";
/// The format of sessions isn't among them: that is up to each PC's graphics card.
const PORTABLE: [&str; 30] = [
    "start", "height", "fps", "mbps", "replay_on", "replay", "rules", "clip_same", "clip_height", "clip_fps", "clip_mbps", "clip_codec", "clip_replays",
    "up_clips", "up_sessions", "game_folders", "private", "playing", "delete_sent", "exclusive", "folders",
    "custom", "rate", "most", "level", "clip_custom", "clip_constant", "clip_level", "clip_speed", "clip_sound",
];

fn portable(settings: &Settings) -> Value {
    let all = json!(settings);
    let mut out: Map<String, Value> = PORTABLE.iter().map(|k| (k.to_string(), all[*k].clone())).collect();
    // Which server is this PC's own number for one, and means nothing on another.
    for folder in out.get_mut("folders").and_then(Value::as_object_mut).into_iter().flat_map(|f| f.values_mut()) {
        if let Some(folder) = folder.as_object_mut() {
            folder.remove("to");
        }
    }
    Value::Object(out)
}

/// These settings with what was kept, and all that is this PC's as it is.
fn with_kept(settings: &Settings, kept: &Value) -> Settings {
    let change: Map<String, Value> = PORTABLE.iter().filter_map(|k| Some((k.to_string(), kept.get(*k)?.clone()))).collect();
    let mut next = settings.with(&Value::Object(change));
    for (name, folder) in &mut next.folders {
        folder.to = settings.folders.get(name).and_then(|f| f.to.clone());
    }
    next
}

impl App {
    /// What the home server keeps. None when that is nothing yet.
    async fn kept(&self, home: &str) -> Result<Option<Value>> {
        let (api, token) = self.known(home)?;
        let result = api.ask(&token, "GET", PATH, &[], None).await;
        let kept = self.watched(home, &token, result)?;
        Ok(kept.get("settings").filter(|s| s.is_object()).cloned())
    }

    async fn keep(&self, home: &str, settings: &Settings) -> Result<()> {
        let (api, token) = self.known(home)?;
        let result = api.ask(&token, "PUT", PATH, &[], Some(&json!({"settings": portable(settings)}))).await;
        self.watched(home, &token, result).map(|_| ())
    }

    pub(crate) async fn about_kept(&self) -> Value {
        let Some(home) = self.home() else { return json!({"can": false, "other": false}) };
        match self.kept(&home).await {
            Ok(kept) => {
                let mine = self.capture.settings();
                json!({"can": true, "other": kept.is_some_and(|k| portable(&with_kept(&mine, &k)) != portable(&mine))})
            }
            Err(_) => json!({"can": false, "other": false}),
        }
    }

    pub(crate) async fn take_kept(&self) -> Result<()> {
        let home = self.home().ok_or_else(|| Error::new("home", "Choose your home server first."))?;
        let kept = self.kept(&home).await?.ok_or_else(|| Error::new("missing", "There is nothing there."))?;
        self.capture.replace(with_kept(&self.capture.settings(), &kept))
    }
}

/// What this PC and its home server last had in common, over the times the app is started. Without
/// it, someone who goes back to how it all was at first would get the server's copy again.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Common {
    home: String,
    settings: Value,
}

#[derive(Debug, PartialEq)]
enum Next {
    Take,
    Send,
    Nothing,
}

/// `common` is None on a PC that never had to do with this home server.
fn next(common: Option<&Value>, mine: &Value, kept: Option<&Value>) -> Next {
    match (common, kept) {
        (_, None) => Next::Send,
        (Some(common), _) if common != mine => Next::Send,
        // A PC where nothing was set yet starts with what another one had.
        (None, Some(_)) if *mine == portable(&Settings::default()) => Next::Take,
        _ => Next::Nothing,
    }
}

/// Follows the settings and the home server, until the app ends.
pub async fn run(app: Arc<App>) {
    let file = app.capture.beside("capture-kept.json");
    let mut common: Option<Common> = std::fs::read(&file).ok().and_then(|f| serde_json::from_slice(&f).ok());
    let mut asked = None;
    loop {
        tokio::time::sleep(Duration::from_secs(4)).await;
        let Some(home) = app.home() else { continue };
        let settings = app.capture.settings();
        let mine = portable(&settings);
        let same = common.as_ref().filter(|c| c.home == home).map(|c| &c.settings);
        // The server is asked once, and from then on told of changes.
        let done = if asked.as_ref() != Some(&home) {
            match app.kept(&home).await.map(|kept| (next(same, &mine, kept.as_ref()), kept)) {
                Ok((Next::Take, Some(kept))) => {
                    let taken = with_kept(&settings, &kept);
                    let common = portable(&taken);
                    app.capture.replace(taken).map(|()| common)
                }
                Ok((Next::Send, _)) => app.keep(&home, &settings).await.map(|()| mine),
                Ok(_) => Ok(mine),
                Err(e) => Err(e),
            }
        } else if same != Some(&mine) {
            app.keep(&home, &settings).await.map(|()| mine)
        } else {
            continue;
        };
        match done {
            Ok(settings) => {
                let next = Common { home: home.clone(), settings };
                let _ = std::fs::write(&file, serde_json::to_vec_pretty(&next).unwrap_or_default());
                (asked, common) = (Some(home), Some(next));
            }
            // Signed out, away, or too old for it, which it says by refusing a device what it
            // doesn't know. It may be updated one day.
            Err(e) => tokio::time::sleep(Duration::from_secs(if matches!(e.code, "refused" | "gone") { 3600 } else { 60 })).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_settings_count() {
        let first = portable(&Settings::default());
        let other = portable(&Settings::default().with(&json!({"start": "replay"})));
        // Never here before: a PC as it came takes what is there, one with its own doesn't.
        assert_eq!(next(None, &first, Some(&other)), Next::Take);
        assert_eq!(next(None, &other, Some(&first)), Next::Nothing);
        assert_eq!(next(None, &first, None), Next::Send);
        // Back to how it was at first, and the app closed before that was sent.
        assert_eq!(next(Some(&other), &first, Some(&other)), Next::Send);
        assert_eq!(next(Some(&first), &first, None), Next::Send);
        // Another PC changed them since. That is offered on the page, not taken.
        assert_eq!(next(Some(&first), &first, Some(&other)), Next::Nothing);
    }

    #[test]
    fn only_what_isnt_this_pcs_goes() {
        let mine = Settings::default().with(&json!({"screen": "\\\\.\\DISPLAY2", "limit": 300, "added": [{"name": "G", "program": "C:\\g.exe"}], "folders": {"G": {"to": "3", "game": "Gee"}, "H": {"clips": false}}}));
        let sent = portable(&mine);
        assert!(sent.get("added").is_none() && sent.get("screen").is_none() && sent.get("keys").is_none() && sent.get("codec").is_none());
        assert_eq!(sent["folders"]["G"], json!({"game": "Gee", "clips": null, "sessions": null, "remote": null, "tags": []}));
        // On another PC.
        let theirs = Settings::default().with(&json!({"height": 720, "limit": 50, "folders": {"G": {"to": "9"}}}));
        let next = with_kept(&theirs, &json!({"height": 2160, "limit": 9, "folder": "C:\\Windows", "added": [{"name": "x", "program": "C:\\x.exe"}], "mbps": "lots", "folders": {"G": {"to": "3", "game": "Gee"}}}));
        assert_eq!((next.height, next.limit, next.folder.clone(), next.added.len(), next.mbps), (2160, 50, None, 0, 40));
        assert_eq!((next.folders["G"].to.as_deref(), next.folders["G"].game.as_deref()), (Some("9"), Some("Gee")));
        assert_eq!(portable(&with_kept(&theirs, &sent)), sent);
        for odd in [json!(null), json!([]), json!({"rules": 7})] {
            assert_eq!(with_kept(&theirs, &odd), theirs);
        }
    }
}
