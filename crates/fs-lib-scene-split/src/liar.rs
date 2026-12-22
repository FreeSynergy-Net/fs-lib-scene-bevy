//! Pattern: Test Double – an engine that breaks one rule of the wire per variant.

use std::os::fd::OwnedFd;
use std::time::Duration;

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_scene_frame::{
    BufferIndex, BufferTicket, FrameError, FrameReady, FrameSeq, FrameSource, FrameSpec,
    RawOsHandle, Reach, SwapSet, Tick, TransportId, TransportOffer,
};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, Stage};
use fs_scene_transport_shm::{Block, CPU_SHARED, FIELD_SIZE, FIELD_STRIDE};
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};

pub(crate) const WIDTH: u32 = 8;
pub(crate) const HEIGHT: u32 = 4;
const STRIDE: u64 = 32;
const SIZE: u64 = 128;

/// What the engine does wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fault {
    Nothing,
    Unsealed,
    PlainFile,
    TooSmall,
    HugeSizeField,
    BiggerPicture,
    NoHandle,
    TwoHandles,
    TooManyBuffers,
    OneBuffer,
    ForeignTransport,
    BufferOutside,
    HeldBufferAgain,
    NumberStands,
    Hangs,
    Dies,
}

pub(crate) struct Liar {
    pub(crate) fault: Fault,
    pub(crate) frames: u64,
}

fn memory(fault: Fault) -> OwnedFd {
    match fault {
        Fault::PlainFile => std::fs::File::open("/proc/self/exe")
            .expect("a file")
            .into(),
        Fault::Unsealed | Fault::TooSmall => {
            let fd = memfd_create("liar", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)
                .expect("memfd");
            let short = fault == Fault::TooSmall;
            rustix::fs::ftruncate(&fd, if short { SIZE / 2 } else { SIZE }).expect("size");
            if short {
                fcntl_add_seals(&fd, SealFlags::SHRINK | SealFlags::GROW).expect("seals");
            }
            fd
        }
        _ => {
            let block = Block::new(usize::try_from(SIZE).expect("fits")).expect("a block");
            let number = block.share().expect("share").release();
            let number = i32::try_from(number).expect("a descriptor");
            // SAFETY: `release` gave up ownership of this descriptor.
            unsafe { std::os::fd::FromRawFd::from_raw_fd(number) }
        }
    }
}

impl FrameSource for Liar {
    fn exports(&self) -> Vec<TransportOffer> {
        vec![
            TransportOffer::new("only-linked", Reach::SameProcess),
            TransportOffer::new("unchecked-way", Reach::SameMachine),
            TransportOffer::new(CPU_SHARED, Reach::SameMachine),
        ]
    }

    fn open(&mut self, spec: &FrameSpec, _: &[TransportOffer]) -> Result<SwapSet, FrameError> {
        let fault = self.fault;
        let buffers = match fault {
            Fault::TooManyBuffers => 4,
            Fault::OneBuffer => 1,
            _ => 2,
        };
        let handles = match fault {
            Fault::NoHandle => 0,
            Fault::TwoHandles => 2,
            _ => 1,
        };
        let size = if fault == Fault::HugeSizeField {
            u64::MAX
        } else {
            SIZE
        };
        let mut spec = *spec;
        if fault == Fault::BiggerPicture {
            spec.size.width += 1;
        }
        let buffers = (0..buffers)
            .map(|_| {
                let mut ticket = BufferTicket::default()
                    .with(FIELD_STRIDE, STRIDE)
                    .with(FIELD_SIZE, size);
                for _ in 0..handles {
                    let fd = std::os::fd::IntoRawFd::into_raw_fd(memory(fault));
                    ticket.handles.push(RawOsHandle(fd.into()));
                }
                ticket
            })
            .collect();
        let transport = if fault == Fault::ForeignTransport {
            "unchecked-way"
        } else {
            CPU_SHARED
        };
        Ok(SwapSet {
            transport: TransportId::new(transport),
            spec,
            buffers,
        })
    }

    fn frame(&mut self, _: &Tick) -> Result<FrameReady, FrameError> {
        self.frames += 1;
        match self.fault {
            Fault::Hangs => std::thread::sleep(Duration::from_secs(3)),
            Fault::Dies => panic!("the engine dies"),
            _ => {}
        }
        let (buffer, seq) = match self.fault {
            Fault::BufferOutside => (7, self.frames),
            Fault::HeldBufferAgain => (0, self.frames),
            Fault::NumberStands => (u8::from(self.frames > 1), 1),
            _ => (u8::from(self.frames.is_multiple_of(2)), self.frames),
        };
        Ok(FrameReady {
            buffer: BufferIndex(buffer),
            seq: FrameSeq(seq),
            scene_time: Duration::from_millis(self.frames),
        })
    }

    fn release(&mut self, _: BufferIndex) {}
    fn close(&mut self) {}
}

#[allow(clippy::result_large_err)]
impl Stage for Liar {
    fn show(&mut self, scene: &Node) -> Result<(), Refusal> {
        Err(fs_kernel_scene_stage::refuse::unsupported(&scene.kind))
    }
    fn change(&mut self, _: &[SceneChange]) -> Result<(), Refusal> {
        Ok(())
    }
    fn signals(&mut self) -> Vec<Signal> {
        Vec::new()
    }
    fn anchors(&mut self) -> Vec<Anchor> {
        let at = |node: &str, x| Anchor {
            node: node.to_owned(),
            x,
            y: 1.0,
            distance: 1.0,
            in_sight: true,
        };
        vec![at("seen", 1.0), at("nowhere", f32::NAN)]
    }
}
