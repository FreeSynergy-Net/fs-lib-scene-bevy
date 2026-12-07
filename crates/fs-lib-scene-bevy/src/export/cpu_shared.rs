//! Pattern: Strategy – transport `cpu-shared`, exporting half: the picture is read back from the GPU and copied into shared memory.
//!
//! The ticket of this transport (cited by both halves): ONE handle, an operating system shared-memory block (Linux: a `memfd`
//! file descriptor; Windows: a file mapping handle), and the fields [`FIELD_STRIDE`] (bytes from one row to the next) and
//! [`FIELD_SIZE`] (bytes of the block). Width, height and format stand in the spec of the swap set. Rows run top to bottom. The
//! receiver of a ticket closes its handle and maps the block once per swap set.

use std::time::{Duration, Instant};

use bevy::asset::{Assets, RenderAssetUsages};
use bevy::image::Image;
use bevy::render::render_resource::TextureFormat;
use fs_interfaces::object::Keyed;
use fs_kernel_scene_frame::{
    BufferIndex, BufferTicket, FrameError, FrameSpec, FrameTransport, RawOsHandle, Reach,
    TransportId, TransportOffer,
};

use super::{Export, Outlet};
use crate::headless::Headless;
use crate::shm::{self, Block};

/// Name of the transport.
pub const CPU_SHARED: &str = "cpu-shared";
/// Ticket field: bytes from one row to the next.
pub const FIELD_STRIDE: &str = "stride";
/// Ticket field: bytes of the block.
pub const FIELD_SIZE: &str = "size";

/// Longest wait for the warm-up picture of a new stream (pipelines compile).
const WARM_UP_LIMIT: Duration = Duration::from_mins(1);

pub(crate) struct CpuShared;

impl Keyed for CpuShared {
    fn key(&self) -> &str {
        CPU_SHARED
    }
}

impl FrameTransport for CpuShared {
    fn offer(&self) -> Option<TransportOffer> {
        shm::SUPPORTED.then(|| TransportOffer::new(CPU_SHARED, Reach::SameMachine))
    }
}

fn refuse(why: String) -> FrameError {
    FrameError::Unsupported {
        transport: TransportId::new(CPU_SHARED),
        why,
    }
}

impl Export for CpuShared {
    fn open(
        &self,
        engine: &mut Headless,
        spec: &FrameSpec,
        buffers: usize,
    ) -> Result<(Vec<BufferTicket>, Box<dyn Outlet>), FrameError> {
        let (width, height) = (spec.size.width, spec.size.height);
        let stride = u64::from(width) * 4;
        let size = stride * u64::from(height);
        let len = usize::try_from(size).map_err(|e| refuse(e.to_string()))?;
        let blocks = (0..buffers)
            .map(|_| Block::new(len))
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| refuse(format!("no shared memory: {e}")))?;
        // Duplicate all handles before any leaves this function: until then an error closes them all.
        let handles = blocks
            .iter()
            .map(Block::share)
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| refuse(format!("cannot share the memory: {e}")))?;

        let mut target =
            Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
        target.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let images = engine.world_mut().resource_mut::<Assets<Image>>();
        let target = images.into_inner().add(target);
        engine.attach(target, spec.alpha);
        engine.picture(Duration::ZERO, Instant::now() + WARM_UP_LIMIT)?;

        let tickets = handles
            .into_iter()
            .map(|handle| {
                let mut ticket = BufferTicket::default()
                    .with(FIELD_STRIDE, stride)
                    .with(FIELD_SIZE, size);
                ticket.handles.push(RawOsHandle(handle.release()));
                ticket
            })
            .collect();
        Ok((tickets, Box::new(Blocks(blocks))))
    }
}

struct Blocks(Vec<Block>);

impl Outlet for Blocks {
    fn deliver(
        &mut self,
        engine: &mut Headless,
        buffer: BufferIndex,
        delta: Duration,
        deadline: Instant,
    ) -> Result<(), FrameError> {
        let picture = engine.picture(delta, deadline)?;
        let block = self
            .0
            .get_mut(usize::from(buffer.0))
            .ok_or(FrameError::UnknownBuffer(buffer))?;
        if block.write(&picture) {
            Ok(())
        } else {
            Err(FrameError::Lost(format!(
                "the read-back has {} bytes, not the size of the buffer",
                picture.len()
            )))
        }
    }
}
