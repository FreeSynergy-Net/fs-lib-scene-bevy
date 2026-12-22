//! Pattern: Specification – what a node must satisfy, with everything below it, before anything of it is made.

use std::collections::BTreeSet;

use bevy::math::Vec3;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::field;

use super::Scene;
use super::span::Span;
use crate::read;

/// Fields the walker reads itself.
const STRUCTURAL: [&str; 3] = [field::KIND, field::OF, field::LABEL];

#[allow(clippy::result_large_err)]
impl Scene {
    /// The whole node, before anything is made: every kind and every scene field has someone who reads it, and the scales
    /// stay drawable down to the last child (`above`: those of what it hangs under).
    pub(super) fn check<'n>(
        &self,
        node: &'n Node,
        seen: &mut BTreeSet<&'n str>,
        above: Span,
    ) -> Result<(), Refusal> {
        let kind = self
            .kinds
            .get(&node.kind)
            .ok_or_else(|| refuse::unsupported(&format!("node kind {}", node.kind)))?;
        for value in &node.values {
            let path = value.path.as_str();
            let read = !path.starts_with(field::PREFIX)
                || STRUCTURAL.contains(&path)
                || kind.fields().contains(&path)
                || self.fields.get(path).is_some();
            if !read {
                let why = format!("field {path} on {}", node.kind);
                return Err(refuse::unsupported(&why));
            }
        }
        if !node.id.is_empty() && !seen.insert(&node.id) {
            let why = format!("identity twice: {}", node.id);
            return Err(refuse::invalid(&why));
        }
        let mut here = above;
        if let Some(text) = read::given(node, field::PLACE) {
            let n: [f32; 10] = read::numbers(field::PLACE, text)?;
            here = above.then(Vec3::new(n[7], n[8], n[9]));
            if !here.is_drawable() {
                let why = format!("{}: scales add up too far at '{text}'", field::PLACE);
                return Err(refuse::invalid(&why));
            }
        }
        node.children
            .iter()
            .try_for_each(|c| self.check(c, seen, here))
    }
}
