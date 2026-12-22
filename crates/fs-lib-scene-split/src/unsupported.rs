//! Pattern: Null Object – a system without the socket of the split mode: starting is refused, nothing weaker is tried.

use std::convert::Infallible;
use std::path::Path;
use std::time::Duration;

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSource, FrameSpec, SwapSet, Tick, TransportOffer,
};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, Stage, refuse};

/// Longest waits of the host for the engine process (without meaning here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Patience {
    /// One picture.
    pub frame: Duration,
    /// Everything that may compile or load.
    pub slow: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            frame: Duration::from_secs(2),
            slow: Duration::from_secs(60),
        }
    }
}

/// Never exists on this system.
pub struct Remote(Infallible);

impl Remote {
    /// Always refused here.
    ///
    /// # Errors
    /// `unsupported` 501.
    #[allow(clippy::result_large_err)]
    pub fn start(_runner: &Path, _graphics: &str) -> Result<Self, Refusal> {
        Err(refuse::unsupported("the split mode needs Linux"))
    }
}

impl FrameSource for Remote {
    fn exports(&self) -> Vec<TransportOffer> {
        match self.0 {}
    }
    fn open(&mut self, _: &FrameSpec, _: &[TransportOffer]) -> Result<SwapSet, FrameError> {
        match self.0 {}
    }
    fn frame(&mut self, _: &Tick) -> Result<FrameReady, FrameError> {
        match self.0 {}
    }
    fn release(&mut self, _: BufferIndex) {
        match self.0 {}
    }
    fn close(&mut self) {
        match self.0 {}
    }
}

#[allow(clippy::result_large_err)]
impl Stage for Remote {
    fn show(&mut self, _: &Node) -> Result<(), Refusal> {
        match self.0 {}
    }
    fn change(&mut self, _: &[SceneChange]) -> Result<(), Refusal> {
        match self.0 {}
    }
    fn signals(&mut self) -> Vec<Signal> {
        match self.0 {}
    }
    fn anchors(&mut self) -> Vec<Anchor> {
        match self.0 {}
    }
}
