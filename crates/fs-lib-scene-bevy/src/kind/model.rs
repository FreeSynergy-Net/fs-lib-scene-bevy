//! Pattern: Proxy – `scene.model`: an instance of a 3D model; the file arrives through the port [`Models`](crate::Models) and
//! is decoded by Bevy's glTF loader from memory.

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;
use fs_interfaces::module::Refusal;
use fs_interfaces::object::{Keyed, Node};
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::{field, kind};

use super::{Spawn, child};
use crate::models::{LARGEST, ModelDir, ModelSource, SOURCE, Unmeasured};
use crate::read;

/// Pattern: Proxy – stands for the model until Bevy has decoded it.
pub(super) struct Model;

impl Keyed for Model {
    fn key(&self) -> &'static str {
        kind::MODEL
    }
}

impl Spawn for Model {
    fn fields(&self) -> &[&str] {
        &[field::MODEL]
    }

    fn spawn(&self, _: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        Ok(child(parent, world))
    }

    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let Some(identity) = read::given(node, field::MODEL) else {
            return Err(refuse::invalid(&format!(
                "{} needs the field {}",
                kind::MODEL,
                field::MODEL
            )));
        };
        let Some(source) = world.get_resource::<ModelSource>().cloned() else {
            return Err(refuse::unsupported(
                "models: this engine was given no model source",
            ));
        };
        let bytes = source
            .0
            .glb(identity)
            .ok_or_else(|| refuse::invalid(&format!("model {identity}: not found")))?;
        if bytes.len() > LARGEST {
            return Err(refuse::invalid(&format!(
                "model {identity}: {} bytes is more than {LARGEST}",
                bytes.len()
            )));
        }
        let name = format!("{}.glb", entity.to_bits());
        world
            .resource::<ModelDir>()
            .0
            .insert_asset(std::path::Path::new(&name), bytes);
        let at = format!("{SOURCE}://{name}");
        let scene = world
            .resource::<AssetServer>()
            .load(GltfAssetLabel::Scene(0).from_asset(at));
        world
            .entity_mut(entity)
            .insert((WorldAssetRoot(scene), Unmeasured));
        Ok(())
    }
}
