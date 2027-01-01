//! The app's side: has the helper started, tells it what to look at, and hears from it. All of it from the thread
//! that looks at the keys, which doesn't wait here for anything.
use crate::{Heard, VERSION, Watch, pipe, place};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How it stands, for the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Nobody has turned it on.
    #[default]
    Off,
    Starting,
    On,
    /// It's from another version of the app, and has to be installed again.
    Old,
    Failed,
}

/// What the rest of the app sees of it, and decides.
#[derive(Default)]
pub struct Shared {
    wanted: AtomicBool,
    /// Asked for just now, so what came of it before is no matter.
    afresh: AtomicBool,
    state: Mutex<State>,
}

impl Shared {
    /// Without it, the helper ends. Asked again, it's tried again.
    pub fn want(&self, on: bool) {
        self.afresh.store(true, Ordering::Relaxed);
        self.wanted.store(on, Ordering::Relaxed);
        *self.state.lock().unwrap() = if on { State::Starting } else { State::Off };
    }

    pub fn state(&self) -> State {
        *self.state.lock().unwrap()
    }
}

/// Windows takes a moment to start it.
const SOON: Duration = Duration::from_secs(10);
/// The one before it may still have been ending, and Windows doesn't start a second beside it.
const ONCE_MORE: Duration = Duration::from_secs(3);
const LATER: Duration = Duration::from_secs(60);

pub struct Link {
    name: String,
    program: Option<PathBuf>,
    start: fn(),
    pipe: Option<pipe::Lines>,
    /// What it was told last. None until it has said which version it is.
    told: Option<Watch>,
    begun: Option<Instant>,
    twice: bool,
}

impl Default for Link {
    fn default() -> Link {
        Link::to(pipe::name(), place::program(), place::start)
    }
}

impl Link {
    pub fn to(name: String, program: Option<PathBuf>, start: fn()) -> Link {
        Link { name, program, start, pipe: None, told: None, begun: None, twice: false }
    }

    /// What was heard since the last time. None while the app has to look by itself.
    pub fn follow(&mut self, shared: &Shared, watch: &Watch) -> Option<Vec<Heard>> {
        if shared.afresh.swap(false, Ordering::Relaxed) {
            (self.pipe, self.told, self.begun) = (None, None, None);
        }
        if !shared.wanted.load(Ordering::Relaxed) {
            return None;
        }
        let state = shared.state();
        let heard = self.look(state, watch);
        let next = match &heard {
            Ok(_) if self.told.is_some() => State::On,
            Ok(_) => state,
            Err(next) => {
                (self.pipe, self.told) = (None, None);
                *next
            }
        };
        // Unless it was turned off meanwhile.
        let mut now = shared.state.lock().unwrap();
        if *now == state {
            *now = next;
        }
        drop(now);
        heard.ok().filter(|_| self.told.is_some())
    }

    fn look(&mut self, state: State, watch: &Watch) -> Result<Vec<Heard>, State> {
        if self.pipe.is_none() {
            if state == State::Old {
                return Err(State::Old);
            }
            if self.begun.is_none_or(|b| b.elapsed() > LATER) {
                (self.begun, self.twice) = (Some(Instant::now()), false);
                (self.start)();
            }
            let since = self.begun.map_or(SOON, |b| b.elapsed());
            if since > ONCE_MORE && !std::mem::replace(&mut self.twice, true) {
                (self.start)();
            }
            let waiting = if since > SOON { State::Failed } else { State::Starting };
            self.pipe = Some(pipe::open(&self.name, self.program.as_deref()).map_err(|_| waiting)?);
        }
        let pipe = self.pipe.as_mut().ok_or(State::Starting)?;
        let mut heard: Vec<Heard> = pipe.heard().map_err(|_| State::Starting)?;
        if self.told.is_none() {
            match heard.first() {
                None => return Ok(vec![]),
                Some(Heard::Hello(VERSION)) => {}
                Some(_) => return Err(State::Old),
            }
            heard.remove(0);
        }
        if self.told.as_ref() != Some(watch) {
            pipe.say(watch).map_err(|_| State::Starting)?;
            self.told = Some(watch.clone());
        }
        Ok(heard)
    }

    pub fn is_starting(&self, shared: &Shared) -> bool {
        self.told.is_none() && shared.state() == State::Starting
    }
}
