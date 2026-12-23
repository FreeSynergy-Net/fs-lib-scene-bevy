//! Pattern: Active Object – one value lives on its own thread; callers send it jobs and may stop waiting.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use fs_kernel_scene_frame::FrameError;

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// The door to a value on its own thread. The value never leaves that thread, so it need not be `Send`.
pub(crate) struct Mailbox<T> {
    jobs: Option<Sender<Job<T>>>,
    thread: Option<JoinHandle<()>>,
    /// A job did not answer in time: the thread is not joined, it might never end.
    stuck: bool,
    /// Jobs posted and not yet finished (a job that panics counts as finished).
    pending: Arc<AtomicUsize>,
}

/// Counts a job as finished when it ends, also when it panics.
struct Finished(Arc<AtomicUsize>);

impl Drop for Finished {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn gone() -> FrameError {
    FrameError::Lost("the engine thread ended".into())
}

impl<T: 'static> Mailbox<T> {
    /// Build the value on a new thread and wait until it exists.
    pub(crate) fn start(build: impl FnOnce() -> T + Send + 'static) -> Result<Self, FrameError> {
        let (jobs, inbox) = mpsc::channel::<Job<T>>();
        let (ready, started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("fs-scene-bevy".into())
            .spawn(move || {
                let mut value = build();
                let _ = ready.send(());
                for job in inbox {
                    job(&mut value);
                }
            })
            .map_err(|e| FrameError::Lost(format!("no engine thread: {e}")))?;
        // A panic while building drops `ready`, so this returns an error instead of waiting.
        started
            .recv()
            .map_err(|_| FrameError::Lost("the engine could not start".into()))?;
        Ok(Self {
            jobs: Some(jobs),
            thread: Some(thread),
            stuck: false,
            pending: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// Send a job and do not wait. A job for an ended thread is dropped; the next `ask` reports the loss.
    pub(crate) fn post(&self, job: impl FnOnce(&mut T) + Send + 'static) {
        if let Some(jobs) = &self.jobs {
            self.pending.fetch_add(1, Ordering::SeqCst);
            let done = Finished(Arc::clone(&self.pending));
            let _ = jobs.send(Box::new(move |value| {
                let _done = done;
                job(value);
            }));
        }
    }

    /// Send a job and wait for its answer, at most `limit` if given.
    pub(crate) fn ask<R: Send + 'static>(
        &mut self,
        limit: Option<Duration>,
        job: impl FnOnce(&mut T) -> R + Send + 'static,
    ) -> Result<R, FrameError> {
        if self.stuck && self.pending.load(Ordering::SeqCst) > 0 {
            // The job that timed out still runs: a new one would wait behind it, with no limit at all if `limit` is `None`.
            return Err(FrameError::Lost("the engine is still busy".into()));
        }
        let (answer, answered) = mpsc::channel();
        self.post(move |value| {
            let _ = answer.send(job(value));
        });
        let Some(limit) = limit else {
            let value = answered.recv().map_err(|_| gone())?;
            self.stuck = false;
            return Ok(value);
        };
        match answered.recv_timeout(limit) {
            Ok(value) => {
                self.stuck = false;
                Ok(value)
            }
            Err(RecvTimeoutError::Timeout) => {
                self.stuck = true;
                Err(FrameError::Lost("gpu timeout".into()))
            }
            Err(RecvTimeoutError::Disconnected) => Err(gone()),
        }
    }
}

impl<T> Drop for Mailbox<T> {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take()
            && !self.stuck
        {
            let _ = thread.join();
        }
    }
}
