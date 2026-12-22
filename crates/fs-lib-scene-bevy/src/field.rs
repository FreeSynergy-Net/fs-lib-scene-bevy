//! Pattern: Strategy (in a Registry) – one object per scene field that is no kind's own business, keyed by the field name. A
//! new field is a new object and one line here.

mod place;
mod root;

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Registry};

/// Pattern: Strategy (in a Registry) – one field any node may carry.
#[allow(clippy::result_large_err)]
pub(crate) trait Field: Keyed {
    /// Put the value on the node.
    fn apply(&self, value: &str, entity: Entity, world: &mut World) -> Result<(), Refusal>;

    /// The node lacks the field: back to its default.
    fn clear(&self, entity: Entity, world: &mut World);
}

pub(crate) fn fields() -> Registry<dyn Field> {
    let mut all: Registry<dyn Field> = Registry::new();
    for one in [
        Box::new(place::Place) as Box<dyn Field>,
        Box::new(root::Background),
        Box::new(root::Surround),
    ] {
        all.register(one).expect("field keys are distinct");
    }
    all
}
