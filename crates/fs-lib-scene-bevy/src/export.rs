//! Pattern: Strategy (in a Registry) – the exporting halves of the transports; a new way is a new object and one line here.

pub(crate) mod cpu_shared;

use std::time::{Duration, Instant};

use fs_kernel_interfaces::object::Registry;
use fs_kernel_scene_frame::{BufferIndex, BufferTicket, FrameError, FrameSpec, FrameTransport};

use crate::headless::Headless;

/// Pattern: Strategy (in a Registry) – the exporting half of one transport: allocates the buffers of a stream.
pub(crate) trait Export: FrameTransport {
    /// Allocate `buffers` buffers, attach the engine's render target and warm up. The tickets are in buffer order.
    fn open(
        &self,
        engine: &mut Headless,
        spec: &FrameSpec,
        buffers: usize,
    ) -> Result<(Vec<BufferTicket>, Box<dyn Outlet>), FrameError>;
}

/// Pattern: Strategy – the open buffers of one transport.
pub(crate) trait Outlet {
    /// Draw one picture and put it, finished, into `buffer`.
    fn deliver(
        &mut self,
        engine: &mut Headless,
        buffer: BufferIndex,
        delta: Duration,
        deadline: Instant,
    ) -> Result<(), FrameError>;
}

/// Every transport this engine knows.
pub(crate) fn exports() -> Registry<dyn Export> {
    let mut all: Registry<dyn Export> = Registry::new();
    all.register(Box::new(cpu_shared::CpuShared))
        .expect("transport keys are distinct");
    all
}
