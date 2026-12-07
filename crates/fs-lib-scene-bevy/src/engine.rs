//! Pattern: Proxy – the object the host holds passes every call to the engine on its own thread and bounds the waiting.

use std::time::Duration;

use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSource, FrameSpec, SwapSet, Tick, TransportOffer,
};

use crate::core::Core;
use crate::furnish::{Bare, Furnish};
use crate::mailbox::Mailbox;

/// Longest wait for a picture.
const FRAME_LIMIT: Duration = Duration::from_millis(250);
/// Longest wait for the first picture after `open` (pipelines may still compile).
const FIRST_FRAME_LIMIT: Duration = Duration::from_secs(5);

/// Pattern: Proxy – Bevy behind [`FrameSource`], headless, on its own thread.
///
/// `new` and `open` may take seconds and are not bounded. `frame` is bounded by 250 ms, by 5 s for the first one after `open`;
/// after a timeout the stream is closed and the host may open again.
pub struct BevyEngine {
    mail: Mailbox<Core>,
    offers: Vec<TransportOffer>,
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

    /// `new` with something put into the world before the first picture.
    pub(crate) fn start(graphics: &str, content: Box<dyn Furnish>) -> Result<Self, FrameError> {
        let graphics = graphics.to_owned();
        let mut mail = Mailbox::start(move || Core::new(&graphics, content.as_ref()))?;
        let offers = mail.ask(None, |core| core.offers())?;
        Ok(Self {
            mail,
            offers,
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
            FIRST_FRAME_LIMIT
        } else {
            FRAME_LIMIT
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
