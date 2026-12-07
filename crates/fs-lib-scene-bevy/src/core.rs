//! Pattern: Facade – on the engine thread: the headless engine, the transports and the open stream behind the five calls of the contract.

use std::time::{Duration, Instant};

use fs_interfaces::object::Registry;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSpec, FrameTransport, PixelFormat, SwapSet, Tick,
    TransportOffer, pick_transport,
};

use crate::export::{Export, Outlet, exports};
use crate::furnish::Furnish;
use crate::headless::Headless;
use crate::ledger::Ledger;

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
}

impl Core {
    pub(crate) fn new(graphics: &str, content: &dyn Furnish) -> Self {
        let mut engine = Headless::new(graphics);
        content.furnish(engine.world_mut());
        Self {
            engine,
            exports: exports(),
            stream: None,
        }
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
        self.engine.input(&tick.input);
        let stream = self.stream.as_mut().ok_or(FrameError::NotOpen)?;
        let buffer = stream.ledger.free().ok_or(FrameError::NoFreeBuffer)?;
        stream
            .outlet
            .deliver(&mut self.engine, buffer, delta, deadline)?;
        Ok(stream.ledger.announce(buffer, delta))
    }

    pub(crate) fn release(&mut self, buffer: BufferIndex) {
        if let Some(stream) = self.stream.as_mut() {
            stream.ledger.release(buffer);
        }
    }

    pub(crate) fn close(&mut self) {
        self.stream = None;
        self.engine.detach();
    }
}
