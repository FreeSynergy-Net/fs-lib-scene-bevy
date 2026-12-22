//! Pattern: Data Mapper – the values of `scene-stage`.

use fs_kernel_interfaces::module::{HiddenField, HiddenReason, Refusal, Value};
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_interfaces::{common_capnp, formsource_capnp, scene_capnp as wire};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal};

use super::{Bad, count, masked, text, within};

const PROBLEM_PREFIX: &str = "form-source-";

fn long(text: &str) -> bool {
    text.len() > wire::MAX_TEXT_BYTES as usize
}

/// The limits of one tree; `nodes` counts over all trees of one call.
fn measure(node: &Node, depth: u32, nodes: &mut u32) -> Result<(), &'static str> {
    *nodes += 1;
    if depth > wire::MAX_TREE_DEPTH {
        return Err("tree depth");
    }
    if *nodes > wire::MAX_NODES {
        return Err("nodes");
    }
    let max = wire::MAX_VALUES as usize;
    if node.values.len() > max || node.hidden.len() > max {
        return Err("values per node");
    }
    let texts = [&node.id, &node.kind, &node.role, &node.more];
    if texts.into_iter().any(|t| long(t))
        || node.values.iter().any(|v| long(&v.path) || long(&v.text))
        || node.hidden.iter().any(|h| long(&h.path))
    {
        return Err("text bytes");
    }
    node.children
        .iter()
        .try_for_each(|child| measure(child, depth + 1, nodes))
}

/// The proxy's check of a `show` before it sends; the error names the limit.
pub(crate) fn tree_fits(scene: &Node) -> Result<(), &'static str> {
    measure(scene, 0, &mut 0)
}

/// The proxy's check of a `change` before it sends.
pub(crate) fn changes_fit(changes: &[SceneChange]) -> Result<(), &'static str> {
    if changes.len() > wire::MAX_CHANGES as usize {
        return Err("changes");
    }
    let mut nodes = 0;
    changes.iter().try_for_each(|change| match change {
        SceneChange::Put { parent, node } => {
            if long(parent) {
                return Err("text bytes");
            }
            measure(node, 0, &mut nodes)
        }
        SceneChange::Remove { id } if long(id) => Err("text bytes"),
        SceneChange::Remove { .. } => Ok(()),
    })
}

fn write_values(
    mut to: capnp::struct_list::Builder<'_, formsource_capnp::value::Owned>,
    from: &[Value],
) {
    for (i, value) in (0..).zip(from) {
        let mut one = to.reborrow().get(i);
        one.set_path(value.path.as_str());
        one.set_text(value.text.as_str());
    }
}

fn read_values(
    from: capnp::struct_list::Reader<'_, formsource_capnp::value::Owned>,
) -> Result<Vec<Value>, Bad> {
    within(from.len(), wire::MAX_VALUES)?;
    from.iter()
        .map(|v| Ok(Value::new(&text(v.get_path())?, &text(v.get_text())?)))
        .collect()
}

pub(crate) fn write_node(mut to: formsource_capnp::node::Builder<'_>, from: &Node) {
    to.set_id(from.id.as_str());
    to.set_kind(from.kind.as_str());
    to.set_role(from.role.as_str());
    to.set_more(from.more.as_str());
    write_values(
        to.reborrow().init_values(count(from.values.len())),
        &from.values,
    );
    let mut hidden = to.reborrow().init_hidden(count(from.hidden.len()));
    for (i, field) in (0..).zip(&from.hidden) {
        let mut one = hidden.reborrow().get(i);
        one.set_path(field.path.as_str());
        one.set_reason(match field.reason {
            HiddenReason::NoRight => formsource_capnp::HiddenReason::NoRight,
            // A reason added later travels as the stricter one; no stage reads it.
            _ => formsource_capnp::HiddenReason::Sensitive,
        });
    }
    let mut children = to.init_children(count(from.children.len()));
    for (i, child) in (0..).zip(&from.children) {
        write_node(children.reborrow().get(i), child);
    }
}

/// Reads one tree within the limits; `nodes` counts over all trees of one call.
pub(crate) fn read_node(
    from: formsource_capnp::node::Reader<'_>,
    depth: u32,
    nodes: &mut u32,
) -> Result<Node, Bad> {
    *nodes += 1;
    if depth > wire::MAX_TREE_DEPTH || *nodes > wire::MAX_NODES {
        return Err(Bad("the tree is over a limit"));
    }
    let mut node = Node::new(&text(from.get_kind())?, &text(from.get_id())?);
    node.role = text(from.get_role())?;
    node.more = text(from.get_more())?;
    node.values = read_values(from.get_values()?)?;
    let hidden = from.get_hidden()?;
    within(hidden.len(), wire::MAX_VALUES)?;
    for field in hidden {
        let reason = match field.get_reason()? {
            formsource_capnp::HiddenReason::NoRight => HiddenReason::NoRight,
            formsource_capnp::HiddenReason::Sensitive => HiddenReason::Sensitive,
        };
        node.hidden
            .push(HiddenField::new(&text(field.get_path())?, reason));
    }
    let children = from.get_children()?;
    within(children.len(), wire::MAX_NODES)?;
    for child in children {
        node.children.push(read_node(child, depth + 1, nodes)?);
    }
    Ok(node)
}

pub(crate) fn write_changes(
    mut to: capnp::struct_list::Builder<'_, wire::scene_change::Owned>,
    from: &[SceneChange],
) {
    for (i, change) in (0..).zip(from) {
        let one = to.reborrow().get(i);
        match change {
            SceneChange::Remove { id } => one.init_remove().set_id(id.as_str()),
            SceneChange::Put { parent, node } => {
                let mut put = one.init_put();
                put.set_parent(parent.as_str());
                write_node(put.init_node(), node);
            }
        }
    }
}

pub(crate) fn read_changes(
    from: capnp::struct_list::Reader<'_, wire::scene_change::Owned>,
) -> Result<Vec<SceneChange>, Bad> {
    use wire::scene_change::Which;
    within(from.len(), wire::MAX_CHANGES)?;
    let mut nodes = 0;
    from.iter()
        .map(|one| {
            Ok(match one.which()? {
                Which::Remove(r) => SceneChange::Remove {
                    id: text(r.get_id())?,
                },
                Which::Put(p) => SceneChange::Put {
                    parent: text(p.get_parent())?,
                    node: read_node(p.get_node()?, 0, &mut nodes)?,
                },
            })
        })
        .collect()
}

pub(crate) fn write_signals(
    mut to: capnp::struct_list::Builder<'_, wire::signal::Owned>,
    from: &[Signal],
) {
    for (i, signal) in (0..).zip(from) {
        let mut one = to.reborrow().get(i);
        one.set_key(signal.key.as_str());
        one.set_node(signal.node.as_str());
        one.set_of(signal.of.as_str());
        one.set_other(signal.other.as_str());
        write_values(one.init_values(count(signal.values.len())), &signal.values);
    }
}

pub(crate) fn read_signals(
    from: capnp::struct_list::Reader<'_, wire::signal::Owned>,
) -> Result<Vec<Signal>, Bad> {
    within(from.len(), wire::MAX_SIGNALS)?;
    from.iter()
        .map(|s| {
            Ok(Signal {
                key: text(s.get_key())?,
                node: text(s.get_node())?,
                of: text(s.get_of())?,
                other: text(s.get_other())?,
                values: read_values(s.get_values()?)?,
            })
        })
        .collect()
}

pub(crate) fn write_anchors(
    mut to: capnp::struct_list::Builder<'_, wire::anchor::Owned>,
    from: &[Anchor],
) {
    for (i, anchor) in (0..).zip(from) {
        let mut one = to.reborrow().get(i);
        one.set_node(anchor.node.as_str());
        one.set_x(anchor.x);
        one.set_y(anchor.y);
        one.set_distance(anchor.distance);
        one.set_in_sight(anchor.in_sight);
    }
}

/// Anchors with a number that is not finite are left out.
pub(crate) fn read_anchors(
    from: capnp::struct_list::Reader<'_, wire::anchor::Owned>,
) -> Result<Vec<Anchor>, Bad> {
    within(from.len(), wire::MAX_NODES)?;
    let mut all = Vec::new();
    for one in from {
        let anchor = Anchor {
            node: text(one.get_node())?,
            x: one.get_x(),
            y: one.get_y(),
            distance: one.get_distance(),
            in_sight: one.get_in_sight(),
        };
        if anchor.x.is_finite() && anchor.y.is_finite() && anchor.distance.is_finite() {
            all.push(anchor);
        }
    }
    Ok(all)
}

/// A refusal as RFC 9457 problem. A stage has no refusal with a conflict, so that member stays unset.
pub(crate) fn write_problem(mut to: common_capnp::problem::Builder<'_>, from: &Refusal) {
    to.set_type(format!("{PROBLEM_PREFIX}{}", from.kind().key()).as_str());
    to.set_status(from.status().code());
    to.set_detail(from.detail());
}

pub(crate) fn read_problem(from: common_capnp::problem::Reader<'_>) -> Result<Refusal, Bad> {
    let kind = text(from.get_type())?;
    let kind = kind.strip_prefix(PROBLEM_PREFIX).unwrap_or(&kind);
    Ok(Refusal::from_wire(
        &masked(kind),
        from.get_status(),
        &masked(&text(from.get_detail())?),
        None,
    ))
}
