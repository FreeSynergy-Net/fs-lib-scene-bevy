//! Pattern: Guard – what every reader of foreign data does first: limits, UTF-8, control characters.

use fs_kernel_interfaces::scene_capnp;

/// What was received breaks a rule or a limit of the wire.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Bad(pub(crate) &'static str);

impl From<capnp::Error> for Bad {
    fn from(_: capnp::Error) -> Self {
        Self("unreadable message")
    }
}

impl From<capnp::NotInSchema> for Bad {
    fn from(_: capnp::NotInSchema) -> Self {
        Self("a member this end does not know")
    }
}

/// A text within the limit and valid UTF-8.
pub(crate) fn text(read: capnp::Result<capnp::text::Reader<'_>>) -> Result<String, Bad> {
    let read = read?;
    if read.len() > scene_capnp::MAX_TEXT_BYTES as usize {
        return Err(Bad("a text is over the limit"));
    }
    read.to_str()
        .map(str::to_owned)
        .map_err(|_| Bad("a text is not UTF-8"))
}

/// A text of the other side that goes into a log or a message: control characters masked.
pub(crate) fn masked(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The length of a list within `max`.
pub(crate) fn within(len: u32, max: u32) -> Result<u32, Bad> {
    if len <= max {
        Ok(len)
    } else {
        Err(Bad("a list is over the limit"))
    }
}

/// A list length for a builder. Callers have checked the limit.
pub(crate) fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}
