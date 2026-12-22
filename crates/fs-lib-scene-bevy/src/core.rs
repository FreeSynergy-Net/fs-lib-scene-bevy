//! Pattern: Facade – on the engine thread: the headless engine, the transports, the open stream and the stage behind the calls of both contracts.

use std::time::{Duration, Instant};

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Node, Registry};
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSpec, FrameTransport, PixelFormat, SwapSet, Tick,
    TransportOffer, pick_transport,
};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal};

use crate::export::{Export, Outlet, exports};
use crate::furnish::Furnish;
use crate::headless::Headless;
use crate::ledger::Ledger;
use crate::sight;
use crate::snapshot::{Pointer, Snapshot};
use crate::stage::Scene;

/// Buffers of one stream: one is shown while the other is drawn.
const BUFFERS: usize = 2;

struct Stream {
    outlet: Box<dyn Outlet>,
    ledger: Ledger,
}

pub(crate) struct Core {
    engine: Headless,
    exports: Registry<dyn Export>,
    stream: Option<Stream>,
    scene: Scene,
    /// What the picture drawn last shows.
    seen: Snapshot,
    pointer: Pointer,
    signals: Vec<Signal>,
}

impl Core {
    pub(crate) fn new(graphics: &str, content: &dyn Furnish) -> Self {
        let mut engine = Headless::new(graphics);
        content.furnish(engine.world_mut());
        Self {
            engine,
            exports: exports(),
            stream: None,
            scene: Scene::new(),
            seen: Snapshot::default(),
            pointer: Pointer::default(),
            signals: Vec::new(),
        }
    }

    #[allow(clippy::result_large_err)]
    pub(crate) fn show(&mut self, tree: &Node) -> Result<(), Refusal> {
        self.scene.show(tree, self.engine.world_mut())?;
        self.look();
        Ok(())
    }

    /// Each change is all or nothing; those before a refused one stay.
    #[allow(clippy::result_large_err)]
    pub(crate) fn change(&mut self, changes: &[SceneChange]) -> Result<(), Refusal> {
        let done = changes
            .iter()
            .try_for_each(|one| self.scene.change(one, self.engine.world_mut()));
        self.look();
        done
    }

    fn look(&mut self) {
        let top = self.scene.top(self.engine.world_mut());
        let backdrop = sight::look(top, self.engine.world_mut());
        self.engine.backdrop(backdrop);
    }

    pub(crate) fn signals(&mut self) -> Vec<Signal> {
        std::mem::take(&mut self.signals)
    }

    pub(crate) fn anchors(&self) -> Vec<Anchor> {
        self.seen.anchors.clone()
    }

    pub(crate) fn offers(&self) -> Vec<TransportOffer> {
        self.exports
            .iter()
            .filter_map(FrameTransport::offer)
            .collect()
    }

    pub(crate) fn open(
        &mut self,
        asked: &FrameSpec,
        accepted: &[TransportOffer],
    ) -> Result<SwapSet, FrameError> {
        let chosen =
            pick_transport(&self.offers(), accepted).ok_or(FrameError::NoCommonTransport)?;
        let refuse = |why: String| FrameError::Unsupported {
            transport: chosen.id.clone(),
            why,
        };
        let (width, height) = (asked.size.width, asked.size.height);
        let max = self.engine.max_side();
        if width == 0 || height == 0 || width > max || height > max {
            return Err(refuse(format!(
                "{width}x{height}: each side must be 1..={max}"
            )));
        }
        let way = self
            .exports
            .get(&chosen.id.0)
            .ok_or(FrameError::NoCommonTransport)?;
        // The engine draws rgba8unorm-srgb whatever was asked; the host reads the spec of the set.
        let spec = FrameSpec {
            format: PixelFormat::Rgba8UnormSrgb,
            ..*asked
        };
        self.stream = None;
        self.seen = Snapshot::default();
        self.engine.detach();
        let (buffers, outlet) = way.open(&mut self.engine, &spec, BUFFERS)?;
        self.stream = Some(Stream {
            outlet,
            ledger: Ledger::new(buffers.len()),
        });
        Ok(SwapSet {
            transport: chosen.id,
            spec,
            buffers,
        })
    }

    pub(crate) fn frame(&mut self, tick: &Tick, limit: Duration) -> Result<FrameReady, FrameError> {
        let deadline = Instant::now() + limit;
        let delta = tick.delta;
        // Before the buffer is chosen: input is taken even when no picture can be drawn.
        self.signals
            .extend(self.pointer.picks(&tick.input, &self.seen));
        self.engine.input(&tick.input);
        let stream = self.stream.as_mut().ok_or(FrameError::NotOpen)?;
        let buffer = stream.ledger.free().ok_or(FrameError::NoFreeBuffer)?;
        stream
            .outlet
            .deliver(&mut self.engine, buffer, delta, deadline)?;
        self.seen = Snapshot::take(self.engine.world_mut());
        let announced = stream.ledger.announce(buffer, delta);
        // A model decoded in the background has a room now: frame it from the next picture on.
        if crate::models::measure(self.engine.world_mut()) {
            self.look();
        }
        Ok(announced)
    }

    pub(crate) fn release(&mut self, buffer: BufferIndex) {
        if let Some(stream) = self.stream.as_mut() {
            stream.ledger.release(buffer);
        }
    }

    pub(crate) fn close(&mut self) {
        self.stream = None;
        self.seen = Snapshot::default();
        self.engine.detach();
    }
}
