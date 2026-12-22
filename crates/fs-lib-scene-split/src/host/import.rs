//! Pattern: Strategy (in a Registry) – the host's check of the handles of one transport before they reach an importer.
//!
//! A transport without such a check is not offered across processes.

use std::os::fd::OwnedFd;

use fs_kernel_interfaces::object::{Keyed, Registry};
use fs_kernel_scene_frame::{BufferTicket, FrameSpec, PixelFormat};
use fs_scene_transport_shm::{CPU_SHARED, FIELD_SIZE, FIELD_STRIDE, Rows};
use rustix::fs::{FileType, SealFlags, fcntl_get_seals, fstat};

/// Pattern: Strategy – may this ticket with these descriptors be handed to the importing half?
pub(crate) trait Importable: Keyed {
    fn check(&self, spec: &FrameSpec, ticket: &BufferTicket, fds: &[OwnedFd]) -> bool;
}

struct CpuShared;

impl Keyed for CpuShared {
    fn key(&self) -> &str {
        CPU_SHARED
    }
}

impl Importable for CpuShared {
    /// One `memfd` sealed against shrinking and growing, at least `size` bytes, `size` fitting the picture.
    fn check(&self, spec: &FrameSpec, ticket: &BufferTicket, fds: &[OwnedFd]) -> bool {
        let [fd] = fds else {
            return false;
        };
        let four_bytes = matches!(
            spec.format,
            PixelFormat::Rgba8UnormSrgb | PixelFormat::Bgra8UnormSrgb
        );
        let (Some(stride), Some(size)) = (ticket.field(FIELD_STRIDE), ticket.field(FIELD_SIZE))
        else {
            return false;
        };
        if !four_bytes || Rows::checked(spec.size.width, spec.size.height, stride, size).is_none() {
            return false;
        }
        let sealed = fcntl_get_seals(fd)
            .is_ok_and(|seals| seals.contains(SealFlags::SHRINK | SealFlags::GROW));
        sealed
            && fstat(fd).is_ok_and(|stat| {
                FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
                    && u64::try_from(stat.st_size).is_ok_and(|len| len >= size)
            })
    }
}

/// Every transport whose handles the host can check.
pub(crate) fn importable() -> Registry<dyn Importable> {
    let mut all: Registry<dyn Importable> = Registry::new();
    all.register(Box::new(CpuShared))
        .expect("transport keys are distinct");
    all
}
