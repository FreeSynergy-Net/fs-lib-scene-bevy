//! Pattern: Proxy – the object the host holds passes every call to the engine on its own thread and bounds the waiting.

use std::time::Duration;

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSource, FrameSpec, SwapSet, Tick, TransportOffer,
};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, Stage};

use crate::core::Core;
use crate::furnish::{Bare, Furnish};
use crate::mailbox::Mailbox;

/// Pattern: Value Object – how long `frame` waits for a picture before it reports the loss.
///
/// The default suits a graphics card. A host on a slow device (a software rasteriser) may wait longer.
/// More limits may be added: start from the default and change what differs.
///
/// ```
/// use std::time::Duration;
/// use fs_lib_scene_bevy::Waiting;
///
/// let patient = Waiting::default()
///     .with_frame(Duration::from_secs(10))
///     .with_first_frame(Duration::from_secs(30));
/// assert_eq!(patient.frame, Duration::from_secs(10));
/// assert_eq!(patient.first_frame, Duration::from_secs(30));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Waiting {
    /// Longest wait for a picture.
    pub frame: Duration,
    /// Longest wait for the first picture after `open` (pipelines may still compile).
    pub first_frame: Duration,
}

impl Waiting {
    /// Wait at most `limit` for a picture.
    #[must_use]
    pub const fn with_frame(mut self, limit: Duration) -> Self {
        self.frame = limit;
        self
    }

    /// Wait at most `limit` for the first picture after `open`.
    #[must_use]
    pub const fn with_first_frame(mut self, limit: Duration) -> Self {
        self.first_frame = limit;
        self
    }
}

impl Default for Waiting {
    fn default() -> Self {
        Self {
            frame: Duration::from_millis(250),
            first_frame: Duration::from_secs(5),
        }
    }
}

/// Pattern: Proxy – Bevy behind [`FrameSource`], headless, on its own thread.
///
/// `new` and `open` may take seconds and are not bounded. `frame` is bounded by [`Waiting`] (default: 250 ms, 5 s for the first
/// one after `open`); after a timeout the stream is closed and the host may open again.
pub struct BevyEngine {
    mail: Mailbox<Core>,
    offers: Vec<TransportOffer>,
    waiting: Waiting,
    fresh: bool,
}

impl BevyEngine {
    /// Start the engine. `graphics` names the host's graphics backend (`vulkan`, `dx12`, `metal`) so the engine uses the same one;
    /// an empty or unknown text leaves the choice to the engine.
    ///
    /// # Errors
    /// [`FrameError::Lost`] if the engine cannot start (for example: no usable graphics device).
    pub fn new(graphics: &str) -> Result<Self, FrameError> {
        Self::start(graphics, Box::new(Bare))
    }

    /// Start the engine with a source of model files: nodes of kind `scene.model` are shown from what the port answers.
    ///
    /// # Errors
    /// As [`BevyEngine::new`].
    pub fn with_models(
        graphics: &str,
        models: std::sync::Arc<dyn crate::Models>,
    ) -> Result<Self, FrameError> {
        Self::with_models_limited(graphics, models, crate::ModelLimits::default())
    }

    /// As [`BevyEngine::with_models`], with the limits a model file is held to (every number is held to its floor).
    ///
    /// # Errors
    /// As [`BevyEngine::new`].
    pub fn with_models_limited(
        graphics: &str,
        models: std::sync::Arc<dyn crate::Models>,
        limits: crate::ModelLimits,
    ) -> Result<Self, FrameError> {
        Self::start(graphics, Box::new(crate::furnish::Given(models, limits)))
    }

    /// Wait for pictures as long as `waiting` says, instead of the default.
    #[must_use]
    pub fn with_waiting(mut self, waiting: Waiting) -> Self {
        self.waiting = waiting;
        self
    }

    /// `new` with something put into the world before the first picture.
    pub(crate) fn start(graphics: &str, content: Box<dyn Furnish>) -> Result<Self, FrameError> {
        let graphics = graphics.to_owned();
        let mut mail = Mailbox::start(move || Core::new(&graphics, content.as_ref()))?;
        let offers = mail.ask(None, |core| core.offers())?;
        Ok(Self {
            mail,
            offers,
            waiting: Waiting::default(),
            fresh: false,
        })
    }
}

impl FrameSource for BevyEngine {
    fn exports(&self) -> Vec<TransportOffer> {
        self.offers.clone()
    }

    fn open(
        &mut self,
        spec: &FrameSpec,
        accepted: &[TransportOffer],
    ) -> Result<SwapSet, FrameError> {
        let (spec, accepted) = (*spec, accepted.to_vec());
        let set = self
            .mail
            .ask(None, move |core| core.open(&spec, &accepted))??;
        self.fresh = true;
        Ok(set)
    }

    fn frame(&mut self, tick: &Tick) -> Result<FrameReady, FrameError> {
        let limit = if self.fresh {
            self.waiting.first_frame
        } else {
            self.waiting.frame
        };
        let tick = tick.clone();
        let answer = self
            .mail
            .ask(Some(limit), move |core| core.frame(&tick, limit));
        if answer.is_err() {
            // The engine may still finish that picture; nobody will ever release it, so the stream ends here.
            self.close();
        }
        let ready = answer??;
        self.fresh = false;
        Ok(ready)
    }

    fn release(&mut self, buffer: BufferIndex) {
        self.mail.post(move |core| core.release(buffer));
    }

    fn close(&mut self) {
        self.mail.post(Core::close);
    }
}

impl BevyEngine {
    /// A change of the scene on the engine thread; the next picture may take as long as the first one.
    #[allow(clippy::result_large_err)]
    fn staged(
        &mut self,
        job: impl FnOnce(&mut Core) -> Result<(), Refusal> + Send + 'static,
    ) -> Result<(), Refusal> {
        // A refused list of changes may have applied some of them, so the wait is long either way.
        self.fresh = true;
        self.mail.ask(None, job).unwrap_or_else(|lost| {
            Err(fs_kernel_scene_stage::refuse::unavailable(
                &lost.to_string(),
            ))
        })
    }
}

/// `show` and `change` may take seconds and are not bounded. An engine that is gone refuses them as `unavailable` (503).
#[allow(clippy::result_large_err)] // the refusal is the contract's type
impl Stage for BevyEngine {
    fn show(&mut self, scene: &Node) -> Result<(), Refusal> {
        let scene = scene.clone();
        self.staged(move |core| core.show(&scene))
    }

    fn change(&mut self, changes: &[SceneChange]) -> Result<(), Refusal> {
        let changes = changes.to_vec();
        self.staged(move |core| core.change(&changes))
    }

    fn signals(&mut self) -> Vec<Signal> {
        let limit = Some(self.waiting.frame);
        self.mail.ask(limit, Core::signals).unwrap_or_default()
    }

    fn anchors(&mut self) -> Vec<Anchor> {
        let limit = Some(self.waiting.frame);
        self.mail
            .ask(limit, |core| core.anchors())
            .unwrap_or_default()
    }
}
