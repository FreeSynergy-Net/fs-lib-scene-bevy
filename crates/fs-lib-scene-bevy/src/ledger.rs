//! Pattern: Value Object (with state) – who holds which buffer of one stream, and the count and time of its pictures.

use std::time::Duration;

use fs_kernel_scene_frame::{BufferIndex, FrameReady, FrameSeq};

pub(crate) struct Ledger {
    held: Vec<bool>,
    seq: u64,
    time: Duration,
}

impl Ledger {
    pub(crate) fn new(buffers: usize) -> Self {
        Self {
            held: vec![false; buffers],
            seq: 0,
            time: Duration::ZERO,
        }
    }

    /// A buffer the engine may draw into.
    pub(crate) fn free(&self) -> Option<BufferIndex> {
        let free = self.held.iter().position(|held| !held)?;
        u8::try_from(free).ok().map(BufferIndex)
    }

    /// The picture in `buffer` is finished; from now the host holds the buffer.
    pub(crate) fn announce(&mut self, buffer: BufferIndex, delta: Duration) -> FrameReady {
        if let Some(held) = self.held.get_mut(usize::from(buffer.0)) {
            *held = true;
        }
        self.seq += 1;
        self.time += delta;
        FrameReady {
            buffer,
            seq: FrameSeq(self.seq),
            scene_time: self.time,
        }
    }

    pub(crate) fn release(&mut self, buffer: BufferIndex) {
        if let Some(held) = self.held.get_mut(usize::from(buffer.0)) {
            *held = false;
        }
    }
}
