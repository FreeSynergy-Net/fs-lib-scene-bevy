//! Pattern: Remote Proxy – the engine object (`FrameSource` and `Stage`) in another process; the host cannot tell it from a
//! linked one. Both ends of the wire `schema/scene.capnp` live here, so they cannot drift apart.
//!
//! One responsibility: the scene contracts across a process border. Not here: any engine (the host end links no Bevy), drawing,
//! scene rules, commands or storage. The engine process is handed none of the host's capabilities: it only draws what it is sent.
//! It is NOT sandboxed by the operating system: it runs as the same user.
//!
//! The socket (`SCM_RIGHTS` for the handles) needs Linux. Everywhere else [`Remote::start`] refuses as `unsupported`; there is
//! no weaker fallback.
//!
//! Over the border travels transport `cpu-shared` only: a handle is passed on to the host after the host checked its type, and
//! that check exists for `cpu-shared`.

#![deny(missing_docs)]

use fs_kernel_scene_frame::FrameSource;
use fs_kernel_scene_stage::Stage;

#[cfg(target_os = "linux")]
mod codec;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod host;
#[cfg(target_os = "linux")]
mod line;
#[cfg(not(target_os = "linux"))]
mod unsupported;
mod way;

#[cfg(all(test, target_os = "linux"))]
mod hostile_tests;
#[cfg(all(test, target_os = "linux"))]
mod liar;
#[cfg(all(test, target_os = "linux"))]
mod listen_tests;

#[cfg(target_os = "linux")]
pub use engine::{accept_host, serve};
#[cfg(target_os = "linux")]
pub use host::{Patience, Remote};
#[cfg(not(target_os = "linux"))]
pub use unsupported::{Patience, Remote};
pub use way::{PART, ProcessWay};

/// Pattern: Bridge (implementation side) – the one object a host holds per `scene` block: pictures and stage together.
pub trait SceneEngine: FrameSource + Stage {}

impl<T: FrameSource + Stage + ?Sized> SceneEngine for T {}
