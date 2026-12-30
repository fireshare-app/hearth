//! Running the sharing program (crates/share): asking what there is to share, and sharing it.
//! It runs apart from the app, so a fault in a graphics driver ends a share and not the app,
//! and it is started anew for each share.
use crate::{Error, Result, runtime};
use fireshare_share::protocol::{Event, Request, Source, Start};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex as AsyncMutex, oneshot};

/// Where the sharing program is, and OBS.
#[derive(Clone)]
pub struct Places {
    /// As it was installed, beside the app.
    pub helper: PathBuf,
    /// The app's own folder for data, which OBS goes in.
    pub data: PathBuf,
    /// For development: an OBS that is already there.
    pub obs: Option<PathBuf>,
}

impl Places {
    /// There is no sharing program, so the interface does it.
    pub fn by_page(&self) -> bool {
        self.helper.as_os_str().is_empty()
    }

    pub fn ready(&self) -> bool {
        self.obs.is_some() || runtime::ready(&self.data)
    }

    /// Fetches OBS to where it is looked for. That isn't the folder the settings are in.
    /// `again` is for all of it, whatever is there already.
    pub async fn set_up(&self, again: bool, progress: impl Fn(u64) + Send + Sync) -> Result<()> {
        runtime::download(&self.data, again, progress).await
    }

    /// Whether what recording needs is here as well.
    pub fn complete(&self) -> bool {
        self.obs.is_some() || runtime::complete(&self.data)
    }

    /// OBS finds its libraries, and the programs it tries encoders with, in the folder of
    /// the program that runs it. So the sharing program is put in there with it.
    pub(crate) fn program(&self) -> Result<(PathBuf, PathBuf)> {
        if let Some(obs) = &self.obs {
            return Ok((self.helper.clone(), obs.clone()));
        }
        let root = runtime::folder(&self.data);
        let inside = root.join("bin").join("64bit").join(self.helper.file_name().unwrap_or_default());
        let failed = |_| Error::new("share", "The sharing part of the app is missing. Install Hearth again.");
        let ours = std::fs::read(&self.helper).map_err(failed)?;
        if std::fs::read(&inside).ok().as_ref() != Some(&ours) {
            std::fs::write(&inside, ours).map_err(failed)?;
        }
        Ok((inside, root))
    }
}

struct Running {
    child: Child,
    /// None once a stop was asked for by closing it.
    input: Option<ChildStdin>,
    /// Tells it apart from the one after, for the task that listens to it.
    number: u64,
}

pub type Tell = Arc<dyn Fn(Event) + Send + Sync>;

/// A share that the interface sends, in place of the sharing program: a browser can, and on
/// Linux it is what asks the desktop for a screen.
struct ByPage {
    tell: Tell,
    /// The leave to start it on the server, when it goes there.
    pass: String,
}

pub struct Share {
    places: Places,
    /// For looking at what there is: open while the picker is.
    picker: AsyncMutex<Option<Running>>,
    live: AsyncMutex<Option<Running>>,
    page: Mutex<Option<ByPage>>,
    waiting: Arc<Mutex<Option<oneshot::Sender<Event>>>>,
    count: std::sync::atomic::AtomicU64,
}

/// `alone`: it isn't ended with the app, because a recording's file has to be finished. It ends
/// itself once its input closes, which it also does when the app is gone.
pub(crate) fn spawn(program: &Path, root: &Path, alone: bool) -> Result<Child> {
    let mut command = Command::new(program);
    command.arg(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(!alone).current_dir(std::env::temp_dir());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // no console window
    command.spawn().map_err(|_| Error::new("share", "The sharing part of the app would not start. Security software may be holding it back."))
}

pub(crate) async fn write(input: &mut ChildStdin, request: &Request) -> bool {
    let Ok(mut line) = serde_json::to_string(request) else { return false };
    line.push('\n');
    input.write_all(line.as_bytes()).await.is_ok() && input.flush().await.is_ok()
}

impl Share {
    pub fn new(places: Places) -> Share {
        Share { places, picker: AsyncMutex::new(None), live: AsyncMutex::new(None), page: Mutex::new(None), waiting: Default::default(), count: Default::default() }
    }

    pub fn places(&self) -> &Places {
        &self.places
    }

    fn start_program(&self, tell: impl Fn(Event) + Send + 'static, over: impl FnOnce(u64) + Send + 'static) -> Result<Running> {
        let (program, root) = self.places.program()?;
        let mut child = spawn(&program, &root, false)?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err(Error::new("share", "The sharing part of the app would not start.")) };
        let number = self.count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        tokio::spawn(async move {
            let mut lines = BufReader::new(output).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(event) = serde_json::from_str(&line) {
                    tell(event);
                }
            }
            over(number);
        });
        Ok(Running { child, input: Some(input), number })
    }

    /// Ask the picker's program something and wait for its one answer.
    async fn ask(&self, request: Request) -> Result<Option<Event>> {
        let mut picker = self.picker.lock().await;
        if !picker.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None))) {
            let waiting = self.waiting.clone();
            *picker = Some(self.start_program(move |event| {
                if let Some(tx) = waiting.lock().unwrap().take() {
                    let _ = tx.send(event);
                }
            }, |_| ())?);
        }
        let (tx, rx) = oneshot::channel();
        *self.waiting.lock().unwrap() = Some(tx);
        let input = picker.as_mut().and_then(|r| r.input.as_mut());
        let sent = match input { Some(i) => write(i, &request).await, None => false };
        if !sent {
            *picker = None;
            return Err(Error::new("share", "The sharing part of the app stopped. Try again."));
        }
        // One that hangs is left be after a while.
        Ok(tokio::time::timeout(Duration::from_secs(4), rx).await.ok().and_then(|r| r.ok()))
    }

    pub async fn sources(&self) -> Result<Event> {
        match self.ask(Request::List).await? {
            Some(event @ Event::Sources { .. }) => Ok(event),
            _ => Err(Error::new("share", "Windows didn't say what there is to share. Try again.")),
        }
    }

    pub async fn preview(&self, source: Source) -> Result<Option<String>> {
        Ok(match self.ask(Request::Preview { source: source.clone() }).await? {
            Some(Event::Preview { source: s, image }) if s == source && !image.is_empty() => Some(image),
            _ => None,
        })
    }

    pub async fn icon(&self, handle: i64) -> Result<Option<String>> {
        Ok(match self.ask(Request::Icon { handle }).await? {
            Some(Event::Icon { handle: h, image }) if h == handle && !image.is_empty() => Some(image),
            _ => None,
        })
    }

    pub async fn close_picker(&self) {
        *self.picker.lock().await = None;
    }

    pub async fn is_live(&self) -> bool {
        self.page.lock().unwrap().is_some() || self.live.lock().await.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None)))
    }

    /// As `start`, for one the interface sends.
    pub fn start_by_page(&self, pass: String, tell: Tell) {
        *self.page.lock().unwrap() = Some(ByPage { tell, pass });
    }

    pub fn page_pass(&self) -> Result<String> {
        self.page.lock().unwrap().as_ref().map(|p| p.pass.clone()).ok_or_else(|| Error::new("share", "Sharing is over."))
    }

    /// What the interface says became of the share it sends.
    pub fn page_said(&self, event: Event) {
        let mut page = self.page.lock().unwrap();
        let tell = match &event {
            Event::Stopped { .. } => page.take().map(|p| p.tell),
            Event::Live { .. } | Event::Stats { .. } => page.as_ref().map(|p| p.tell.clone()),
            _ => None,
        };
        drop(page);
        if let Some(tell) = tell {
            tell(event);
        }
    }

    /// Everything that happens to the share goes to `tell`, the last of it a `Stopped`, also
    /// when the program ends without a word.
    pub async fn start(&self, start: Start, tell: Tell) -> Result<()> {
        let mut live = self.live.lock().await;
        if live.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None))) {
            return Err(Error::new("share", "You're already sharing."));
        }
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (seen, told) = (ended.clone(), tell.clone());
        let mut running = self.start_program(move |event| {
            if matches!(event, Event::Stopped { .. }) && seen.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            told(event);
        }, move |_| {
            if !ended.swap(true, std::sync::atomic::Ordering::SeqCst) {
                tell(Event::Stopped { reason: fireshare_share::protocol::Stopped::Failed, text: "Sharing stopped unexpectedly. Try again.".into() });
            }
        })?;
        if let Some(input) = running.input.as_mut() && !write(input, &Request::Start(Box::new(start))).await {
            return Err(Error::new("share", "The sharing part of the app stopped. Try again."));
        }
        *live = Some(running);
        Ok(())
    }

    pub async fn set_bitrate(&self, kbps: u32) {
        if let Some(input) = self.live.lock().await.as_mut().and_then(|r| r.input.as_mut()) {
            let _ = write(input, &Request::SetBitrate { kbps }).await;
        }
    }

    pub async fn stop(self: &Arc<Self>) {
        self.page_said(Event::Stopped { reason: fireshare_share::protocol::Stopped::Asked, text: String::new() });
        let mut live = self.live.lock().await;
        let Some(running) = live.as_mut() else { return };
        if let Some(mut input) = running.input.take() {
            // Closing its input afterwards says the same, should the words not arrive.
            let _ = write(&mut input, &Request::Stop).await;
        }
        let (number, share) = (running.number, self.clone());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let mut live = share.live.lock().await;
            // Dropping it kills it, whatever it is stuck in.
            if live.as_ref().is_some_and(|r| r.number == number) {
                *live = None;
            }
        });
    }
}
