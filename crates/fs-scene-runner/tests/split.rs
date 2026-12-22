//! Pattern: Specification – the real runner process held against the linked engine: same rules, same picture, and what happens
//! when it is gone (needs a GPU or a software one such as llvmpipe).
//!
//! Set `FS_SCENE_PICTURE_DIR` to keep the pictures as PNG.

#![cfg(target_os = "linux")]

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fs_interfaces::module::Value;
use fs_interfaces::object::{LinkPlan, Node, Registry, Way};
use fs_kernel_scene_frame::conformance::source_rules;
use fs_kernel_scene_frame::{
    FrameError, FrameSize, FrameSource, FrameSpec, PixelFormat, Reach, SceneInput, Tick,
    TransportOffer,
};
use fs_kernel_scene_stage::{SceneChange, Stage};
use fs_lib_scene_bevy::BevyEngine;
use fs_lib_scene_split::{Patience, ProcessWay, Remote, SceneEngine};
use fs_scene_transport_shm::{CPU_SHARED, FIELD_SIZE, Handle, View};

const RUNNER: &str = env!("CARGO_BIN_EXE_fs-scene-runner");
const WIDTH: u32 = 800;
const HEIGHT: u32 = 450;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let base =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let dir = base.join(format!("fs-r-{}-{name}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("a fresh directory");
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn remote(dir: &Dir) -> Remote {
    Remote::start_in(&dir.0, Path::new(RUNNER), "", Patience::default()).expect("the runner starts")
}

/// A process that is no longer there (a zombie counts as there).
fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

fn node(kind: &str, id: &str, values: &[(&str, &str)]) -> Node {
    let mut node = Node::new(kind, id);
    node.values = values.iter().map(|(p, t)| Value::new(p, t)).collect();
    node
}

fn sample() -> Node {
    let mut team = node(
        "scene.group",
        "team",
        &[("scene.of", "Team"), ("scene.background", "0.02 0.05 0.12")],
    );
    team.children = ["Ada", "Ben", "Cleo", "Dan", "Eve"]
        .iter()
        .map(|id| {
            node(
                "scene.marker",
                id,
                &[("scene.of", "Person"), ("scene.label", id)],
            )
        })
        .collect();
    // A warm lamp above and to the right.
    team.children.push(node(
        "scene.light",
        "",
        &[
            ("scene.place", "3 4 3 0 0 0 1 1 1 1"),
            ("scene.light.type", "point"),
            ("scene.light.intensity", "400000"),
            ("scene.light.color", "1 0.6 0.25"),
        ],
    ));
    team
}

fn tick(input: Vec<SceneInput>) -> Tick {
    Tick {
        delta: Duration::from_millis(16),
        input,
    }
}

/// The picture after three steps, with the anchors of that step and the signals of a press on the first anchor.
fn picture(engine: &mut dyn SceneEngine) -> (Vec<u8>, String, String) {
    engine.show(&sample()).expect("shown");
    let spec = FrameSpec {
        size: FrameSize {
            width: WIDTH,
            height: HEIGHT,
        },
        format: PixelFormat::Rgba8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    };
    let accepted = [TransportOffer::new(CPU_SHARED, Reach::SameMachine)];
    let set = engine.open(&spec, &accepted).expect("open");
    let views: Vec<_> = set
        .buffers
        .iter()
        .map(|ticket| {
            let size = usize::try_from(ticket.field(FIELD_SIZE).expect("size")).expect("fits");
            // SAFETY: the ticket moved ownership of this handle here, and it is taken once.
            let handle = unsafe { Handle::adopt(ticket.handles[0].0) }.expect("a handle");
            View::open(handle, size).expect("maps")
        })
        .collect();
    let mut shown = vec![0; views[0].len()];
    for _ in 0..3 {
        let ready = engine.frame(&tick(Vec::new())).expect("a picture");
        assert!(views[usize::from(ready.buffer.0)].copy_to(0, &mut shown));
        engine.release(ready.buffer);
    }
    let anchors = engine.anchors();
    let first = anchors.first().expect("an anchor");
    let press = |down| SceneInput::PointerButton { button: 0, down };
    let input = vec![
        SceneInput::PointerMoved {
            x: first.x,
            // The anchor sits above the marker; its body is below.
            y: first.y + 30.0,
        },
        press(true),
        press(false),
    ];
    let ready = engine.frame(&tick(input)).expect("a picture");
    engine.release(ready.buffer);
    let signals = engine.signals();
    engine.close();
    (shown, format!("{anchors:?}"), format!("{signals:?}"))
}

fn keep(dir: &Path, name: &str, width: u32, pixels: Vec<u8>) {
    image::RgbaImage::from_raw(width, HEIGHT, pixels)
        .expect("the size fits")
        .save(dir.join(name))
        .expect("saved");
}

#[test]
fn the_same_picture_from_two_processes() {
    let (linked, linked_anchors, linked_signals) =
        picture(&mut BevyEngine::new("").expect("the engine starts"));
    let dir = Dir::new("picture");
    let mut ways: Registry<dyn Way<dyn SceneEngine>> = Registry::new();
    ways.register(Box::new(ProcessWay::new(RUNNER.into(), "")))
        .expect("one way");
    let plan = LinkPlan::read("scene=linked,process").expect("a plan");
    assert!(plan.way_in("scene", &ways).is_ok());
    let mut process = remote(&dir);
    let pid = process.engine_pid().expect("a process");
    assert_ne!(pid, std::process::id());
    let (split, split_anchors, split_signals) = picture(&mut process);
    drop(process);
    assert!(gone(pid), "the engine process ended with its socket");

    let differing = linked
        .chunks(4)
        .zip(split.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    let largest = linked
        .iter()
        .zip(&split)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    let colours: std::collections::BTreeSet<_> = split.chunks(4).collect();
    let _ = writeln!(
        std::io::stderr(),
        "split picture: {differing} of {} pixels differ, largest channel difference {largest}, {} colours\n\
         split picture: anchors {split_anchors}\nsplit picture: signals {split_signals}",
        WIDTH * HEIGHT,
        colours.len()
    );
    if let Some(out) = std::env::var_os("FS_SCENE_PICTURE_DIR").map(PathBuf::from) {
        keep(&out, "linked.png", WIDTH, linked.clone());
        keep(&out, "process.png", WIDTH, split.clone());
        let row = (WIDTH * 4) as usize;
        let mut both = Vec::new();
        for (a, b) in linked.chunks(row).zip(split.chunks(row)) {
            both.extend_from_slice(a);
            both.extend([255, 0, 255, 255].repeat(8));
            both.extend_from_slice(b);
        }
        keep(&out, "linked-process.png", 2 * WIDTH + 8, both);
    }
    assert!(colours.len() > 4, "something is drawn");
    assert_eq!(linked.len(), split.len());
    assert_eq!(differing, 0);
    assert_eq!(linked_anchors, split_anchors);
    assert_eq!(linked_signals, split_signals);
    assert!(split_signals.contains("node"), "the press hit something");
}

#[test]
fn the_proxy_keeps_every_rule_and_refuses_like_the_engine() {
    let dir = Dir::new("rules");
    let mut engine = remote(&dir);
    let accepted = [TransportOffer::new(CPU_SHARED, Reach::SameMachine)];
    assert_eq!(engine.exports(), accepted);
    let mut broken = Vec::new();
    for rule in source_rules().iter() {
        if let Err(what) = rule.check(&mut engine, &accepted) {
            broken.push(format!("{}: {what}", rule.key()));
        }
    }
    assert_eq!(broken, Vec::<String>::new());
    let thing = Node::new("scene.thing", "x");
    assert_eq!(engine.show(&thing).map_err(|r| r.status().code()), Err(501));
    engine.show(&sample()).expect("shown");
    let remove = [SceneChange::Remove {
        id: "nobody".into(),
    }];
    assert_eq!(
        engine.change(&remove).map_err(|r| r.status().code()),
        Err(404)
    );
}

#[test]
fn a_killed_engine_is_lost() {
    let dir = Dir::new("kill");
    let mut engine = remote(&dir);
    engine.show(&sample()).expect("shown");
    let pid = engine.engine_pid().expect("a process");
    let killed = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .expect("kill runs");
    assert!(killed.success());
    let frame = engine.frame(&tick(Vec::new()));
    assert!(matches!(frame, Err(FrameError::Lost(_))), "{frame:?}");
    assert_eq!(
        engine.show(&sample()).map_err(|r| r.status().code()),
        Err(503)
    );
    assert!(gone(pid), "no zombie is left");
}

#[test]
fn the_runner_listens_0600_and_takes_one_connection_only() {
    let dir = Dir::new("one");
    let socket = dir.0.join("s");
    let mut runner = Command::new(RUNNER)
        .arg("--socket")
        .arg(&socket)
        .args(["--graphics", ""])
        .stdin(Stdio::null())
        .spawn()
        .expect("the runner starts");
    let end = Instant::now() + Duration::from_secs(20);
    while !socket.exists() {
        assert!(Instant::now() < end, "no socket");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The mode is set right after the bind.
    std::thread::sleep(Duration::from_millis(50));
    let mode = std::fs::metadata(&socket)
        .expect("the socket")
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let host = loop {
        if let Ok(host) = UnixStream::connect(&socket) {
            break host;
        }
        assert!(Instant::now() < end, "no connection");
    };
    while socket.exists() {
        assert!(Instant::now() < end, "the socket stays");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(UnixStream::connect(&socket).is_err(), "a second connection");
    drop(host);
    let status = loop {
        if let Some(status) = runner.try_wait().expect("askable") {
            break status;
        }
        if Instant::now() >= end {
            let _ = runner.kill();
            panic!("the runner does not end when the socket closes");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(status.success(), "{status}");
}
