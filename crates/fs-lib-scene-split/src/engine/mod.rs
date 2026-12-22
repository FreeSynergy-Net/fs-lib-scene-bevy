//! Pattern: Adapter – the engine end: any `FrameSource` + `Stage` object served to exactly one host over one socket.

mod inherited;
mod listen;
mod served;

pub use inherited::{close_inherited, inherited_handles};
pub use listen::accept_host;
pub use served::serve;
