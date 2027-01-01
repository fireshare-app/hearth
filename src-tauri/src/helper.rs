//! Turning the key helper (`crates/keys`) on and off, which Windows asks the person about.
use fireshare_core::Error;

/// For whom there is none: Windows alone has it, and there only an administrator whose programs run without those rights.
const NONE: &str = "none";

#[cfg(windows)]
mod real {
    use super::*;
    use fireshare_keys::{link, place};
    use std::sync::Mutex;
    use std::time::Duration;

    pub use link::Link;

    #[derive(Default)]
    pub struct Helper {
        shared: link::Shared,
        /// One thing at a time.
        busy: Mutex<()>,
    }

    impl std::ops::Deref for Helper {
        type Target = link::Shared;
        fn deref(&self) -> &link::Shared {
            &self.shared
        }
    }

    impl Helper {
        /// For who turned it on before.
        pub fn begin(self: &std::sync::Arc<Self>) {
            let me = self.clone();
            std::thread::spawn(move || {
                let _one = me.busy.lock().unwrap();
                if place::could_be() && place::is_there() {
                    me.shared.want(true);
                }
            });
        }

        pub fn state(&self) -> String {
            if !place::could_be() {
                return NONE.into();
            }
            serde_json::to_value(self.shared.state()).ok().and_then(|s| s.as_str().map(String::from)).unwrap_or_default()
        }

        /// Waits for the person's answer, so not for the thread that draws.
        pub fn act(&self, what: &str) -> Result<(), Error> {
            let Ok(_one) = self.busy.try_lock() else { return Err(Error::new("busy", "Windows is already asking. Answer that first.")) };
            if what == "again" {
                self.shared.want(place::is_there());
                return Ok(());
            }
            let wrong = |text: &str| Err(Error::new("helper", text));
            let Some(program) = std::env::current_exe().ok().map(|e| e.with_file_name(place::PROGRAM)).filter(|p| p.is_file()) else {
                return wrong("A part of Hearth is missing. Install Hearth again to get it back.");
            };
            let args = match (what, place::me()) {
                ("on", Some(me)) => format!("--install {me}"),
                ("off", _) => "--remove".into(),
                _ => return Err(Error::new("args", "The app can't do that.")),
            };
            // The one that runs ends first, or it couldn't be replaced.
            self.shared.want(false);
            std::thread::sleep(Duration::from_millis(1200));
            let ended = place::as_administrator(&program, &args);
            self.shared.want(place::is_there());
            match ended {
                Some(place::DONE) => Ok(()),
                None => wrong("Windows didn't get your permission, so nothing was changed."),
                Some(place::OTHER_PERSON) => wrong("That permission came from another Windows account. It has to be the one you use Hearth with."),
                Some(place::NOT_COPIED) => wrong("Hearth couldn't copy a file it needs for this. Try again in a moment."),
                Some(_) if what == "off" && !place::is_there() => Ok(()),
                Some(_) => wrong("Windows didn't let Hearth change this. Try again in a moment."),
            }
        }
    }
}

#[cfg(not(windows))]
mod real {
    use super::*;
    use fireshare_keys::{Heard, Watch};

    #[derive(Default)]
    pub struct Helper;
    impl Helper {
        pub fn begin(&self) {}
        pub fn state(&self) -> String {
            NONE.into()
        }
        pub fn act(&self, _: &str) -> Result<(), Error> {
            Err(Error::new("args", "The app can't do that."))
        }
    }

    #[derive(Default)]
    pub struct Link;
    impl Link {
        pub fn follow(&mut self, _: &Helper, _: &Watch) -> Option<Vec<Heard>> {
            None
        }
        pub fn is_starting(&self, _: &Helper) -> bool {
            false
        }
    }
}

pub use real::*;
