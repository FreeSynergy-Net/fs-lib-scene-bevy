//! Pattern: Remote Proxy – the object the host holds: `FrameSource` and `Stage` of an engine in another process.
//!
//! The connection lives on a thread of its own, so this object can be moved between threads like the linked engine.

use std::io;
#[cfg(test)]
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc;
use std::thread::JoinHandle;

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSource, FrameSpec, SwapSet, Tick, TransportOffer,
};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, Stage, refuse};

use super::client::{Client, Gone, Patience};
use super::start::start;

type Job = Box<dyn FnOnce(&mut Line) + Send>;

/// The connection, or why there is none any more.
struct Line(Result<Client, Gone>);

impl Line {
    /// Run a call; a failure ends the connection and the process.
    fn call<T>(&mut self, call: impl FnOnce(&mut Client) -> Result<T, Gone>) -> Result<T, Gone> {
        let client = self.0.as_mut().map_err(|gone| gone.clone())?;
        let done = call(client);
        if let Err(gone) = &done {
            if let Some(process) = self.0.as_mut().ok().and_then(|c| c.process.as_mut()) {
                process.end_now();
            }
            self.0 = Err(gone.clone());
        }
        done
    }
}

/// Pattern: Remote Proxy – an engine in its own process behind the same two traits as a linked one.
///
/// Once the engine or the line is gone this object stays lost (`frame` answers `Lost`, `show` and `change` answer
/// `unavailable`); to try again the host starts a new one.
pub struct Remote {
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    offers: Vec<TransportOffer>,
    pid: Option<u32>,
}

impl Remote {
    /// Start `runner` (absolute path of `fs-service-scene-runner`) and connect to it. `graphics` as for `BevyEngine::new`.
    ///
    /// # Errors
    /// `unavailable` 503: no private runtime directory, the runner does not start, or it does not answer.
    #[allow(clippy::result_large_err)]
    pub fn start(runner: &Path, graphics: &str) -> Result<Self, Refusal> {
        Self::start_with(runner, graphics, Patience::default())
    }

    /// [`Remote::start`] with other waits.
    ///
    /// # Errors
    /// As [`Remote::start`].
    #[allow(clippy::result_large_err)]
    pub fn start_with(runner: &Path, graphics: &str, patience: Patience) -> Result<Self, Refusal> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
        Self::start_in(Path::new(&runtime), runner, graphics, patience)
    }

    /// [`Remote::start_with`] with the runtime directory named by the caller instead of `XDG_RUNTIME_DIR`. It has to be
    /// private to this user (mode 0700); there is no fallback to a shared place.
    ///
    /// # Errors
    /// As [`Remote::start`].
    #[allow(clippy::result_large_err)]
    pub fn start_in(
        runtime: &Path,
        runner: &Path,
        graphics: &str,
        patience: Patience,
    ) -> Result<Self, Refusal> {
        let (runtime, runner) = (runtime.to_owned(), runner.to_owned());
        let graphics = graphics.to_owned();
        Self::spawn(move || {
            let (process, stream) = start(
                &runtime,
                &runner,
                &graphics,
                patience.slow,
                &super::seal::Seal::default(),
            )?;
            let mut client = Client::connect(stream, patience)?;
            client.process = Some(process);
            Ok(client)
        })
    }

    /// Over a socket that is already connected (tests).
    #[cfg(test)]
    #[allow(clippy::result_large_err)]
    pub(crate) fn over(stream: UnixStream, patience: Patience) -> Result<Self, Refusal> {
        Self::spawn(move || Client::connect(stream, patience))
    }

    #[allow(clippy::result_large_err)]
    fn spawn(
        connect: impl FnOnce() -> io::Result<Client> + Send + 'static,
    ) -> Result<Self, Refusal> {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (ready, started) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("fs-scene-line".to_owned())
            .spawn(move || {
                let made = connect().map_err(|e| e.to_string()).and_then(|mut client| {
                    let offers = client.offers()?;
                    Ok((client, offers))
                });
                let (client, offers) = match made {
                    Ok(made) => made,
                    Err(gone) => {
                        let _ = ready.send(Err(gone));
                        return;
                    }
                };
                let pid = client.process.as_ref().map(super::start::Process::id);
                let _ = ready.send(Ok((offers, pid)));
                let mut line = Line(Ok(client));
                for job in inbox {
                    job(&mut line);
                }
            })
            .map_err(|e| refuse::unavailable(&e.to_string()))?;
        let (offers, pid) = started
            .recv()
            .map_err(|_| refuse::unavailable("the line thread ended"))?
            .map_err(|gone| refuse::unavailable(&gone))?;
        Ok(Self {
            jobs: Some(jobs),
            thread: Some(thread),
            offers,
            pid,
        })
    }

    /// The process id of the engine started by [`Remote::start`] (for logs).
    #[must_use]
    pub fn engine_pid(&self) -> Option<u32> {
        self.pid
    }

    fn ask<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Line) -> T + Send + 'static,
    ) -> Option<T> {
        let (answer, asked) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |line| {
            let _ = answer.send(job(line));
        });
        self.jobs.as_ref()?.send(job).ok()?;
        asked.recv().ok()
    }

    fn frames<T: Send + 'static>(
        &self,
        call: impl FnOnce(&mut Client) -> Result<Result<T, FrameError>, Gone> + Send + 'static,
    ) -> Result<T, FrameError> {
        self.ask(|line| line.call(call))
            .unwrap_or_else(|| Err("the line thread ended".to_owned()))
            .map_err(FrameError::Lost)?
    }

    #[allow(clippy::result_large_err)]
    fn stages(
        &self,
        call: impl FnOnce(&mut Client) -> Result<Result<(), Refusal>, Gone> + Send + 'static,
    ) -> Result<(), Refusal> {
        self.ask(|line| line.call(call))
            .unwrap_or_else(|| Err("the line thread ended".to_owned()))
            .map_err(|gone| refuse::unavailable(&gone))?
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl FrameSource for Remote {
    fn exports(&self) -> Vec<TransportOffer> {
        self.offers.clone()
    }

    fn open(
        &mut self,
        spec: &FrameSpec,
        accepted: &[TransportOffer],
    ) -> Result<SwapSet, FrameError> {
        let (spec, accepted) = (*spec, accepted.to_vec());
        self.frames(move |client| client.open(&spec, &accepted))
    }

    fn frame(&mut self, tick: &Tick) -> Result<FrameReady, FrameError> {
        let tick = tick.clone();
        self.frames(move |client| client.frame(&tick))
    }

    fn release(&mut self, buffer: BufferIndex) {
        self.ask(move |line| {
            if let Ok(client) = line.0.as_mut() {
                client.release(buffer);
            }
        });
    }

    fn close(&mut self) {
        self.ask(|line| {
            if let Ok(client) = line.0.as_mut() {
                client.close();
            }
        });
    }
}

#[allow(clippy::result_large_err)] // the refusal is the contract's type
impl Stage for Remote {
    fn show(&mut self, scene: &Node) -> Result<(), Refusal> {
        let scene = scene.clone();
        self.stages(move |client| client.show(&scene))
    }

    fn change(&mut self, changes: &[SceneChange]) -> Result<(), Refusal> {
        let changes = changes.to_vec();
        self.stages(move |client| client.change(&changes))
    }

    fn signals(&mut self) -> Vec<Signal> {
        self.ask(|line| line.0.as_mut().map(Client::signals).unwrap_or_default())
            .unwrap_or_default()
    }

    fn anchors(&mut self) -> Vec<Anchor> {
        self.ask(|line| line.0.as_ref().map(Client::anchors).unwrap_or_default())
            .unwrap_or_default()
    }
}
