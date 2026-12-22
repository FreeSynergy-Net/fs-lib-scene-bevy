//! Pattern: Proxy – `scene.model`: an instance of a 3D model; the file arrives through the port [`Models`](crate::Models) and
//! is decoded by Bevy's glTF loader from memory.

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::{field, kind};

use super::{Spawn, child};
use crate::model_check::inspect;
use crate::models::{Held, Limits, ModelDir, ModelSource, SOURCE, Unmeasured};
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
        crate::decoder_confined::may_decode_models()?;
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
        let limits = world.resource::<Limits>().0.clone();
        inspect(&bytes, &limits).map_err(|fault| refuse::invalid(fault.word()))?;
        // An earlier model of this node goes with its entry; the new one gets a name nobody can guess.
        world.entity_mut(entity).remove::<Held>();
        let held = Held::fresh().map_err(|_| refuse::unsupported("models: no random source"))?;
        let name = held.0.to_string_lossy().into_owned();
        world.resource::<ModelDir>().0.insert_asset(&held.0, bytes);
        let at = format!("{SOURCE}://{name}");
        let scene = world
            .resource::<AssetServer>()
            .load(GltfAssetLabel::Scene(0).from_asset(at));
        world
            .entity_mut(entity)
            .insert((WorldAssetRoot(scene), Unmeasured, held));
        Ok(())
    }
}
