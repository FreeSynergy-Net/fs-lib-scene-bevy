//! Pattern: Specification – what the contract `scene-stage` says about `show`, `change`, anchors and picks, held against the
//! engine (needs a GPU or a software one such as llvmpipe).

use std::time::Duration;

use fs_kernel_interfaces::module::{Refusal, Value};
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_scene_frame::{FrameSize, FrameSource, FrameSpec, PixelFormat, SceneInput, Tick};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, Stage};
use fs_lib_scene_bevy::{BevyEngine, Waiting};

fn node(kind: &str, id: &str, values: &[(&str, &str)]) -> Node {
    let mut node = Node::new(kind, id);
    node.values = values.iter().map(|(p, t)| Value::new(p, t)).collect();
    node
}

fn person(id: &str) -> Node {
    node(
        "scene.marker",
        id,
        &[("scene.of", "Person"), ("scene.label", id)],
    )
}

fn team(members: &[&str]) -> Node {
    let mut team = node("scene.group", "team", &[("scene.of", "Team")]);
    team.children = members.iter().map(|id| person(id)).collect();
    team
}

fn put(parent: &str, node: Node) -> SceneChange {
    SceneChange::Put {
        parent: parent.into(),
        node,
    }
}

/// One picture, with `input`; the buffer goes straight back.
fn step(engine: &mut BevyEngine, input: Vec<SceneInput>) {
    let tick = Tick {
        delta: Duration::from_millis(16),
        input,
    };
    let ready = engine.frame(&tick).expect("a picture");
    engine.release(ready.buffer);
}

/// The anchors of the next picture, from left to right and then from far to near.
fn anchors(engine: &mut BevyEngine) -> Vec<Anchor> {
    step(engine, Vec::new());
    let mut all = engine.anchors();
    all.sort_by(|a, b| a.node.cmp(&b.node));
    all
}

fn names(anchors: &[Anchor]) -> Vec<&str> {
    anchors.iter().map(|a| a.node.as_str()).collect()
}

fn press(engine: &mut BevyEngine, x: f32, y: f32) -> Vec<Signal> {
    step(
        engine,
        vec![
            SceneInput::PointerMoved { x, y },
            SceneInput::PointerButton {
                button: 0,
                down: true,
            },
            SceneInput::PointerButton {
                button: 0,
                down: false,
            },
        ],
    );
    engine.signals()
}

/// One engine for all of it: starting one takes seconds.
#[test]
fn the_stage_keeps_the_contract() {
    // A software rasteriser needs longer than the default.
    let patient = Waiting::default()
        .with_frame(Duration::from_secs(10))
        .with_first_frame(Duration::from_secs(30));
    let mut engine = BevyEngine::new("")
        .expect("the engine starts")
        .with_waiting(patient);
    engine.show(&team(&["a", "b"])).expect("shown before open");
    let spec = FrameSpec {
        size: FrameSize {
            width: 640,
            height: 360,
        },
        format: PixelFormat::Rgba8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    };
    let accepted = engine.exports();
    engine.open(&spec, &accepted).expect("open");

    let two = anchors(&mut engine);
    assert_eq!(names(&two), ["a", "b"], "the group has no label");
    assert!(two[0].x < two[1].x, "grid in tree order: {two:?}");

    // A press below the label hits that marker; a press beside everything hits nothing.
    let picked = press(&mut engine, two[1].x, two[1].y + 30.0);
    assert_eq!(picked.len(), 1, "{picked:?}");
    assert_eq!(
        (picked[0].key.as_str(), picked[0].node.as_str()),
        ("scene.picked", "b")
    );
    assert_eq!(picked[0].of, "Person");
    assert_eq!(press(&mut engine, 2.0, 2.0), Vec::new());

    // Refused trees change nothing.
    let model = node("scene.model", "m", &[("scene.model", "x")]);
    let mut with_model = team(&["a"]);
    with_model.children.push(model.clone());
    let refused = engine.show(&with_model).expect_err("no models yet");
    assert_eq!(
        (refused.kind().key(), refused.status().code()),
        ("unsupported", 501)
    );
    let body = node("scene.marker", "c", &[("scene.body", "moving")]);
    let refused = engine.change(&[put("", body)]).expect_err("no physics");
    assert_eq!(refused.kind().key(), "unsupported");
    let broken = node("scene.marker", "a", &[("scene.place", "1 2 3")]);
    let refused = engine
        .change(&[put("", broken)])
        .expect_err("three numbers");
    assert_eq!(
        (refused.kind().key(), refused.status().code()),
        ("invalid", 422)
    );
    let refused = engine
        .change(&[put("nobody", person("c"))])
        .expect_err("no such parent");
    assert_eq!(
        (refused.kind().key(), refused.status().code()),
        ("not-found", 404)
    );
    // A node with the identity of the root replaces the root, whatever parent is named.
    engine.change(&[put("a", team(&[]))]).expect("the root");
    assert_eq!(names(&anchors(&mut engine)), Vec::<&str>::new());

    // The changes before a refused one stay.
    engine.show(&team(&["a", "b"])).expect("shown again");
    let remove = |id: &str| SceneChange::Remove { id: id.into() };
    engine
        .change(&[put("", person("c")), remove("nobody"), remove("a")])
        .expect_err("nobody is not there");
    assert_eq!(names(&anchors(&mut engine)), ["a", "b", "c"]);

    // A replaced node keeps its position; a field it no longer has is back at its default.
    // With a camera of its own the picture does not move when the scene does.
    let mut seen = team(&["a", "b"]);
    seen.children.push(node(
        "scene.camera",
        "eye",
        &[("scene.place", "0 2 8 0 0 0 1 1 1 1")],
    ));
    engine.show(&seen).expect("shown again");
    let before = anchors(&mut engine);
    let mut placed = person("a");
    placed
        .values
        .push(Value::new("scene.place", "0 3 0 0 0 0 1 1 1 1"));
    engine.change(&[put("", placed)]).expect("placed");
    let moved = anchors(&mut engine);
    assert!(moved[0].y < before[0].y, "up: {before:?} {moved:?}");
    engine.change(&[put("", person("a"))]).expect("replaced");
    let back = anchors(&mut engine);
    assert!(
        (back[0].x - before[0].x).abs() < 1.0 && back[0].x < back[1].x,
        "{before:?} {back:?}"
    );

    engine.change(&[remove("team")]).expect("all gone");
    assert_eq!(names(&anchors(&mut engine)), Vec::<&str>::new());
}

fn started() -> BevyEngine {
    let patient = Waiting::default()
        .with_frame(Duration::from_secs(10))
        .with_first_frame(Duration::from_secs(30));
    let mut engine = BevyEngine::new("")
        .expect("the engine starts")
        .with_waiting(patient);
    let spec = FrameSpec {
        size: FrameSize {
            width: 320,
            height: 180,
        },
        format: PixelFormat::Rgba8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    };
    let accepted = engine.exports();
    engine.open(&spec, &accepted).expect("open");
    engine
}

/// Values no picture can be made of. One that is let through is drawn once, so the report says what became of the engine.
#[test]
fn degenerate_numbers_are_invalid() {
    let places = [
        ("scale zero", "0 0 0 0 0 0 1 0 0 0"),
        ("scale tiny", "0 0 0 0 0 0 1 1e-30 1e-30 1e-30"),
        ("one axis zero", "0 0 0 0 0 0 1 1 1 0"),
        ("quaternion overflows", "0 0 0 1e30 0 0 1e30 1 1 1"),
    ];
    let mut rows: Vec<(String, Node)> = Vec::new();
    for light in ["directional", "spot"] {
        for (what, place) in places {
            let values = [("scene.light.type", light), ("scene.place", place)];
            rows.push((
                format!("{light}, {what}"),
                node("scene.light", "l", &values),
            ));
        }
    }
    for (kind, path, text) in [
        ("scene.group", "scene.ambient", "-1"),
        ("scene.group", "scene.background", "0 -0.1 0"),
        ("scene.light", "scene.light.intensity", "-5"),
        ("scene.light", "scene.light.color", "1 1 -1"),
        ("scene.marker", "scene.color", "-1 0 0"),
    ] {
        rows.push((format!("{path} {text}"), node(kind, "n", &[(path, text)])));
    }

    // One node too large, or many above a light that add up.
    let sized = |s: &str| format!("0 0 0 0 0 0 1 {s} {s} {s}");
    let sun = |place: &str| {
        let values = [("scene.light.type", "directional"), ("scene.place", place)];
        node("scene.light", "l", &values)
    };
    let under_groups = |count: usize, s: &str, mut inner: Node| {
        for n in 0..count {
            let values = [("scene.place", sized(s))];
            let values = [(values[0].0, values[0].1.as_str())];
            let mut group = node("scene.group", &format!("g{n}"), &values);
            group.children.push(inner);
            inner = group;
        }
        inner
    };
    rows.push(("one light at 1e30".into(), sun(&sized("1e30"))));
    for (count, s) in [(6, "1e-4"), (5, "1e4")] {
        let what = format!("{count} groups at {s} above a light");
        rows.push((what, under_groups(count, s, sun(&sized("1")))));
    }

    let mut engine = started();
    let mut wrong = Vec::new();
    for (what, bad) in rows {
        let mut tree = team(&["a"]);
        tree.children.push(bad);
        let answer = engine.show(&tree);
        judge(&mut engine, &mut wrong, &what, answer);
    }

    // A change is measured together with what it is put under: `g0` is the inner one of the two groups.
    for (count, s) in [(1, "1e-4"), (2, "1e3")] {
        let mut tree = team(&["a"]);
        tree.children
            .push(under_groups(count, s, node("scene.group", "inner", &[])));
        engine.show(&tree).expect("still within the limits");
        let answer = engine.change(&[put("inner", sun(&sized(s)))]);
        let what = format!("put under {count} groups at {s}");
        judge(&mut engine, &mut wrong, &what, answer);
    }
    assert_eq!(wrong, Vec::<String>::new(), "{wrong:#?}");
}

/// Anything but `invalid` is wrong; what was let through is drawn once and the engine started anew.
#[allow(clippy::result_large_err)]
fn judge(
    engine: &mut BevyEngine,
    wrong: &mut Vec<String>,
    what: &str,
    answer: Result<(), Refusal>,
) {
    match answer {
        Err(refusal) if refusal.kind().key() == "invalid" => {}
        Err(refusal) => wrong.push(format!("{what}: {refusal:?}")),
        Ok(()) => {
            let tick = Tick {
                delta: Duration::from_millis(16),
                input: Vec::new(),
            };
            let drawn = engine.frame(&tick).map(|_| "drawn");
            wrong.push(format!("{what}: accepted, then {drawn:?}"));
            *engine = started();
        }
    }
}
