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
//!
//! The engine process can write such a block at any time, also while the host reads it. Whoever imports a set from [`Remote`]
//! copies the pixels out (`fs_scene_transport_shm::View::copy_to`) and never makes a Rust slice over the block.
//!
//! Repeated from `fs-rpc` on purpose, two things:
//! * the `Control` dispatcher (`engine/served.rs`): `fs-rpc` keeps `with_control` private, and its `stop` ends the process
//!   through a tokio `LocalSet` and its own signal handling; the runner has neither: it serves one socket it accepted itself and
//!   returns when told to stop.
//! * the level `Control.version.protocol` states (`RPC_LEVEL`, equal to `fs_rpc::PROTOCOL` of 0.4.0): depending on `fs-rpc` for
//!   it brings in `fs-objects` and with it the database (150 more packages), into a process that is to have no store access.
//!
//! To remove both copies `fs-rpc` has to offer, without the object store behind it, `PROTOCOL` and `with_control` with the stop
//! action handed in by the caller.

#![deny(missing_docs)]

use fs_kernel_scene_frame::FrameSource;
use fs_kernel_scene_stage::Stage;

#[cfg(target_os = "linux")]
mod codec;
mod confine;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod host;
#[cfg(target_os = "linux")]
mod line;
mod log_line;
#[cfg(target_os = "linux")]
mod private;
#[cfg(not(target_os = "linux"))]
mod unsupported;
mod way;

#[cfg(all(test, target_os = "linux"))]
mod flood_tests;
#[cfg(all(test, target_os = "linux"))]
mod hostile_tests;
#[cfg(all(test, target_os = "linux"))]
mod liar;
#[cfg(all(test, target_os = "linux"))]
mod listen_tests;

pub use confine::{Plan, Refused, Report, confine_engine};
#[cfg(target_os = "linux")]
pub use engine::{accept_host, close_inherited, inherited_handles, serve};
#[cfg(target_os = "linux")]
pub use host::{Patience, Remote, Seal};
pub use log_line::{LOG_LINE_BYTES, log_line};
#[cfg(not(target_os = "linux"))]
pub use unsupported::{Patience, Remote};
pub use way::{PART, ProcessWay};

/// The level of RPC and `Control` (`fs_rpc::PROTOCOL`, see the crate header). NOT a level of the scene wire, which only appends.
#[cfg(target_os = "linux")]
pub(crate) const RPC_LEVEL: u32 = 1;

/// Pattern: Bridge (implementation side) – the one object a host holds per `scene` block: pictures and stage together.
pub trait SceneEngine: FrameSource + Stage {}

impl<T: FrameSource + Stage + ?Sized> SceneEngine for T {}
