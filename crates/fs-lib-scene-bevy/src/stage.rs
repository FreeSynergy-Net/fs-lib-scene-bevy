//! Pattern: Composite (walker over two Registries) – the shown tree in the world: every node is built by the object of its
//! kind and dressed by the objects of its fields; the walker knows no kind.
//!
//! All or nothing: a tree is checked and built apart from what is shown, and only then swapped in.

mod layout;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use fs_interfaces::module::Refusal;
use fs_interfaces::object::{Node, Registry};
use fs_kernel_scene_stage::vocabulary::field;
use fs_kernel_scene_stage::{SceneChange, refuse};

use crate::field::{Field, fields};
use crate::kind::{Spawn, kinds};
use crate::parts::{Labelled, ObjectId, ObjectKind, SceneKind};
use crate::read;

/// Fields the walker reads itself.
const STRUCTURAL: [&str; 3] = [field::KIND, field::OF, field::LABEL];

pub(crate) struct Scene {
    kinds: Registry<dyn Spawn>,
    fields: Registry<dyn Field>,
    /// An entity of our own above the root node of the shown tree.
    holder: Option<Entity>,
    ids: BTreeMap<String, Entity>,
}

#[allow(clippy::result_large_err)]
impl Scene {
    pub(crate) fn new() -> Self {
        Self {
            kinds: kinds(),
            fields: fields(),
            holder: None,
            ids: BTreeMap::new(),
        }
    }

    /// The root node of the shown tree.
    pub(crate) fn top(&self, world: &World) -> Option<Entity> {
        world.get::<Children>(self.holder?)?.first().copied()
    }

    pub(crate) fn show(&mut self, tree: &Node, world: &mut World) -> Result<(), Refusal> {
        self.check(tree, &mut BTreeSet::new())?;
        let holder = self.apart(tree, world)?;
        if let Some(old) = self.holder.replace(holder) {
            world.despawn(old);
        }
        self.settle(world);
        Ok(())
    }

    pub(crate) fn change(&mut self, one: &SceneChange, world: &mut World) -> Result<(), Refusal> {
        // A closed pair of the contract, told apart in this one place.
        match one {
            SceneChange::Put { parent, node } => self.put(parent, node, world)?,
            SceneChange::Remove { id } => {
                let gone = self.find(id)?;
                if Some(gone) == self.top(world) {
                    if let Some(holder) = self.holder.take() {
                        world.despawn(holder);
                    }
                } else {
                    world.despawn(gone);
                }
            }
        }
        self.settle(world);
        Ok(())
    }

    fn find(&self, id: &str) -> Result<Entity, Refusal> {
        self.ids
            .get(id)
            .copied()
            .ok_or_else(|| refuse::not_found(id))
    }

    /// The whole node, before anything is made: every kind and every scene field has someone who reads it.
    fn check<'n>(&self, node: &'n Node, seen: &mut BTreeSet<&'n str>) -> Result<(), Refusal> {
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
        node.children.iter().try_for_each(|c| self.check(c, seen))
    }

    /// Build `node` under a new holder, touching nothing that is shown.
    fn apart(&self, node: &Node, world: &mut World) -> Result<Entity, Refusal> {
        let holder = world
            .spawn((Transform::default(), Visibility::default()))
            .id();
        if let Err(refusal) = self.build(node, holder, world) {
            world.despawn(holder);
            return Err(refusal);
        }
        Ok(holder)
    }

    fn build(&self, node: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        let kind = self
            .kinds
            .get(&node.kind)
            .ok_or_else(|| refuse::unsupported(&format!("node kind {}", node.kind)))?;
        let entity = kind.spawn(node, parent, world)?;
        let mut made = world.entity_mut(entity);
        made.insert(SceneKind(node.kind.clone()));
        if !node.id.is_empty() {
            made.insert(ObjectId(node.id.clone()));
        }
        self.dress(node, entity, world)?;
        for child in &node.children {
            self.build(child, entity, world)?;
        }
        Ok(entity)
    }

    /// Everything the node says about itself; what it does not say is back at its default.
    fn dress(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let mut made = world.entity_mut(entity);
        match read::given(node, field::OF) {
            Some(of) => made.insert(ObjectKind(of.to_owned())),
            None => made.remove::<ObjectKind>(),
        };
        match read::given(node, field::LABEL).filter(|words| !words.is_empty()) {
            Some(_) => made.insert(Labelled),
            None => made.remove::<Labelled>(),
        };
        for one in self.fields.iter() {
            match read::given(node, one.key()) {
                Some(value) => one.apply(value, entity, world)?,
                None => one.clear(entity, world),
            }
        }
        match self.kinds.get(&node.kind) {
            Some(kind) => kind.update(node, entity, world),
            None => Ok(()),
        }
    }

    /// Refresh a shown node to its full new state; children are matched by identity and kind.
    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        self.dress(node, entity, world)?;
        let mut old: Vec<Entity> = world
            .get::<Children>(entity)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        let mut new = Vec::with_capacity(node.children.len());
        for child in &node.children {
            let same = old.iter().position(|e| {
                !child.id.is_empty()
                    && world.get::<ObjectId>(*e).is_some_and(|i| i.0 == child.id)
                    && world
                        .get::<SceneKind>(*e)
                        .is_some_and(|k| k.0 == child.kind)
            });
            new.push(match same {
                Some(at) => {
                    let kept = old.swap_remove(at);
                    self.update(child, kept, world)?;
                    kept
                }
                None => self.build(child, entity, world)?,
            });
        }
        for gone in old {
            world.despawn(gone);
        }
        world.entity_mut(entity).replace_children(&new);
        Ok(())
    }

    fn put(&mut self, parent: &str, node: &Node, world: &mut World) -> Result<(), Refusal> {
        let mut seen = BTreeSet::new();
        self.check(node, &mut seen)?;
        let top = self.top(world);
        let existing = self.ids.get(&node.id).copied();
        let root = existing.is_some() && existing == top;
        let under = if root {
            None
        } else if parent.is_empty() {
            Some(top.ok_or_else(|| refuse::not_found("no tree is shown"))?)
        } else {
            Some(self.find(parent)?)
        };
        // What the node brings along from elsewhere moves; it must not be above the place it goes to.
        let moving: Vec<Entity> = seen
            .iter()
            .filter_map(|id| self.ids.get(*id).copied())
            .collect();
        if let Some(under) = under
            && moving.iter().any(|m| within(under, *m, world))
        {
            let why = format!("{} would hang below itself", node.id);
            return Err(refuse::invalid(&why));
        }
        // Building it apart finds every unreadable field before anything shown is touched.
        let apart = self.apart(node, world)?;
        for other in moving {
            if existing.is_none_or(|e| !within(other, e, world)) && world.get_entity(other).is_ok()
            {
                world.despawn(other);
            }
        }
        let stays = existing.filter(|e| {
            world.get::<SceneKind>(*e).is_some_and(|k| k.0 == node.kind)
                && (root || world.get::<ChildOf>(*e).map(ChildOf::parent) == under)
        });
        if let Some(stays) = stays {
            world.despawn(apart);
            return self.update(node, stays, world);
        }
        let Some(under) = under else {
            // The root changed its kind: the tree built apart is the new one.
            if let Some(old) = self.holder.replace(apart) {
                world.despawn(old);
            }
            return Ok(());
        };
        let new = world
            .get::<Children>(apart)
            .and_then(|c| c.first().copied());
        let at =
            existing.and_then(|old| world.get::<Children>(under)?.iter().position(|c| c == old));
        if let Some(old) = existing.filter(|e| world.get_entity(*e).is_ok()) {
            world.despawn(old);
        }
        if let Some(new) = new {
            let mut place = world.entity_mut(under);
            match at {
                Some(at) => place.insert_children(at, &[new]),
                None => place.add_child(new),
            };
        }
        world.despawn(apart);
        Ok(())
    }

    /// After a change: the identities as they are now, and the markers without a place on their grid.
    fn settle(&mut self, world: &mut World) {
        self.ids.clear();
        let mut open: Vec<Entity> = self.top(world).into_iter().collect();
        while let Some(entity) = open.pop() {
            if let Some(id) = world.get::<ObjectId>(entity) {
                self.ids.insert(id.0.clone(), entity);
            }
            if let Some(children) = world.get::<Children>(entity) {
                open.extend(children.iter());
            }
            layout::grid(entity, world);
        }
    }
}

/// `inner` is `outer` or hangs below it.
fn within(inner: Entity, outer: Entity, world: &World) -> bool {
    let mut at = Some(inner);
    while let Some(entity) = at {
        if entity == outer {
            return true;
        }
        at = world.get::<ChildOf>(entity).map(ChildOf::parent);
    }
    false
}
