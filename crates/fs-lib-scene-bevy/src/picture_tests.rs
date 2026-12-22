//! Pattern: Decorator (test) – the contract's `FakeSink`, given the importing half of `cpu-shared`, receives real pictures.
//!
//! `FakeSink` keeps the order of the buffers; it can only name its own transport, so the set is handed to it under that name
//! after the shared blocks were taken from the tickets. Set `FS_SCENE_PICTURE` to a path to keep the picture as PNG.
//!
//! The graphics device and the slowest `frame()` are written past the test capture, so every run shows them.

use std::io::Write;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use fs_kernel_scene_frame::fake::FakeSink;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSink, FrameSize, FrameSource, FrameSpec, PixelFormat,
    Reach, SwapSet, Tick, TransportId, TransportOffer,
};

use crate::furnish::Furnish;
use fs_scene_transport_shm::{Handle, View};

use crate::{BevyEngine, CPU_SHARED, FIELD_SIZE, FIELD_STRIDE, Waiting};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
/// Pictures measured for the printed time.
const TIMED: u32 = 30;

/// How long the test waits for a picture. The Windows runner has no graphics card: its software rasteriser needs more than
/// the default for one picture of this size. Everywhere else the default is part of what is tested.
fn patience() -> Waiting {
    if cfg!(windows) {
        Waiting::default()
            .with_frame(Duration::from_secs(10))
            .with_first_frame(Duration::from_secs(30))
    } else {
        Waiting::default()
    }
}

/// Past the capture of the test harness, which hides the output of a passing test.
fn report(line: &str) {
    let _ = writeln!(std::io::stderr(), "scene picture: {line}");
}

/// One picture from the engine to the sink; returns how long `frame` took.
fn step(engine: &mut BevyEngine, sink: &mut SharedSink, tick: &Tick) -> Duration {
    let started = Instant::now();
    let ready = engine.frame(tick);
    let took = started.elapsed();
    let ready = ready.unwrap_or_else(|e| panic!("frame after {took:?}: {e:?}"));
    if let Some(old) = sink.show(ready).expect("show") {
        engine.release(old);
    }
    took
}

struct Cube;

impl Furnish for Cube {
    fn furnish(&self, world: &mut World) {
        if let Some(device) = world.get_resource::<RenderAdapterInfo>() {
            report(&format!(
                "device {} ({:?}, {:?})",
                device.name, device.device_type, device.backend
            ));
        }
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .into_inner()
            .add(Cuboid::new(2.0, 2.0, 2.0));
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .into_inner()
            .add(Color::srgb_u8(230, 120, 60));
        let turned = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.15);
        world.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_rotation(turned),
        ));
        world.spawn((
            PointLight {
                intensity: 6_000_000.0,
                ..default()
            },
            Transform::from_xyz(4.0, 6.0, 5.0),
        ));
    }
}

#[derive(Default)]
struct SharedSink {
    fake: FakeSink,
    blocks: Vec<View>,
}

impl FrameSink for SharedSink {
    fn imports(&self) -> Vec<TransportOffer> {
        vec![TransportOffer::new(CPU_SHARED, Reach::SameMachine)]
    }

    fn attach(&mut self, mut set: SwapSet) -> Result<(), FrameError> {
        self.blocks = set
            .buffers
            .iter()
            .map(|ticket| {
                assert_eq!(
                    ticket.field(FIELD_STRIDE),
                    Some(u64::from(set.spec.size.width) * 4)
                );
                let size = usize::try_from(ticket.field(FIELD_SIZE).expect("size")).expect("fits");
                // SAFETY: the ticket moved ownership of this handle here, and it is taken once.
                let handle = unsafe { Handle::adopt(ticket.handles[0].0) }.expect("a handle");
                View::open(handle, size).expect("the block maps")
            })
            .collect();
        set.transport = TransportId::new("fake-memory");
        self.fake.attach(set)
    }

    fn show(&mut self, ready: FrameReady) -> Result<Option<BufferIndex>, FrameError> {
        self.fake.show(ready)
    }

    fn detach(&mut self) {
        self.fake.detach();
        self.blocks.clear();
    }
}

impl SharedSink {
    fn shown_bytes(&self) -> Vec<u8> {
        let shown = self.fake.shown().expect("a picture is shown");
        let block = &self.blocks[usize::from(shown.buffer.0)];
        let mut bytes = vec![0u8; block.len()];
        assert!(block.copy_to(0, &mut bytes), "the block reads");
        bytes
    }
}

fn pixel(picture: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * WIDTH + x) * 4) as usize;
    picture[at..at + 4].try_into().expect("four bytes")
}

#[test]
fn a_cube_arrives_through_the_fake_sink() {
    let mut engine = BevyEngine::start("", Box::new(Cube))
        .expect("the engine starts")
        .with_waiting(patience());
    let mut sink = SharedSink::default();
    let spec = FrameSpec {
        size: FrameSize {
            width: WIDTH,
            height: HEIGHT,
        },
        format: PixelFormat::Bgra8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    };
    let set = engine.open(&spec, &sink.imports()).expect("open");
    assert_eq!(set.spec.format, PixelFormat::Rgba8UnormSrgb);
    sink.attach(set).expect("attach");
    let tick = Tick {
        delta: Duration::from_millis(16),
        input: Vec::new(),
    };
    // Shaders load in the background, so the first pictures may still be empty.
    let mut slowest = Duration::ZERO;
    for _ in 0..200 {
        slowest = slowest.max(step(&mut engine, &mut sink, &tick));
        let seen = sink.shown_bytes();
        if pixel(&seen, WIDTH / 2, HEIGHT / 2) != pixel(&seen, 0, 0) {
            break;
        }
    }
    report(&format!(
        "slowest frame() until the cube shows: {slowest:?}"
    ));
    let started = Instant::now();
    let mut slowest = Duration::ZERO;
    for _ in 0..TIMED {
        slowest = slowest.max(step(&mut engine, &mut sink, &tick));
    }
    report(&format!(
        "{WIDTH}x{HEIGHT}: {:?} per frame(), slowest {slowest:?}",
        started.elapsed() / TIMED
    ));
    let picture = sink.shown_bytes();
    let middle = pixel(&picture, WIDTH / 2, HEIGHT / 2);
    assert_ne!(middle, pixel(&picture, 0, 0), "no cube in the middle");
    assert!(
        middle[0] > middle[2],
        "the cube is orange, rgba order: {middle:?}"
    );
    if let Some(path) = std::env::var_os("FS_SCENE_PICTURE") {
        image::save_buffer(path, &picture, WIDTH, HEIGHT, image::ColorType::Rgba8).expect("png");
    }
}

/// One quad (2 x 2, facing +Z, orange) as a glTF binary, built by hand: the test needs no file.
fn quad_glb() -> Vec<u8> {
    let positions: [[f32; 3]; 4] = [
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
    ];
    let mut bin: Vec<u8> = Vec::new();
    for p in positions {
        for v in p {
            bin.extend(v.to_le_bytes());
        }
    }
    for _ in 0..4 {
        for v in [0.0f32, 0.0, 1.0] {
            bin.extend(v.to_le_bytes());
        }
    }
    for v in [0u16, 1, 2, 0, 2, 3] {
        bin.extend(v.to_le_bytes());
    }
    let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1},"indices":2,"material":0}]}],
"materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.9,0.4,0.1,1.0],"metallicFactor":0.0,"roughnessFactor":1.0}}],
"accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]},
{"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"},{"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}],
"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":48,"target":34962},{"buffer":0,"byteOffset":48,"byteLength":48,"target":34962},
{"buffer":0,"byteOffset":96,"byteLength":12,"target":34963}],"buffers":[{"byteLength":108}]}"#;
    let mut json = json.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = u32::try_from(12 + 8 + json.len() + 8 + bin.len()).expect("small");
    let mut glb = Vec::new();
    glb.extend(b"glTF");
    glb.extend(2u32.to_le_bytes());
    glb.extend(total.to_le_bytes());
    glb.extend(u32::try_from(json.len()).expect("small").to_le_bytes());
    glb.extend(0x4E4F_534Au32.to_le_bytes());
    glb.extend(json);
    glb.extend(u32::try_from(bin.len()).expect("small").to_le_bytes());
    glb.extend(0x004E_4942u32.to_le_bytes());
    glb.extend(bin);
    glb
}

/// Hands out the same bytes for every identity.
struct OneModel(Vec<u8>);

impl crate::Models for OneModel {
    fn glb(&self, _: &str) -> Option<Vec<u8>> {
        Some(self.0.clone())
    }
}

/// Show one model through the whole way (port, decoder, engine, fake sink) and return the picture.
fn picture_of(glb: Vec<u8>) -> Vec<u8> {
    use fs_interfaces::module::Value;
    use fs_interfaces::object::Node;
    use fs_kernel_scene_stage::Stage;

    let mut engine = BevyEngine::with_models("", std::sync::Arc::new(OneModel(glb)))
        .expect("the engine starts")
        // A real model has big textures and many triangles: a software rasteriser needs seconds for one picture.
        .with_waiting(
            Waiting::default()
                .with_frame(Duration::from_secs(30))
                .with_first_frame(Duration::from_secs(120)),
        );
    let mut root = Node::new("scene.group", "root");
    let mut light = Node::new("scene.light", "sun");
    light.values = vec![Value::new("scene.light.type", "directional")];
    let mut model = Node::new("scene.model", "model");
    model.values = vec![Value::new("scene.model", "model")];
    root.children = vec![light, model];
    engine.show(&root).expect("the model is accepted");
    let mut sink = SharedSink::default();
    let spec = FrameSpec {
        size: FrameSize {
            width: WIDTH,
            height: HEIGHT,
        },
        format: PixelFormat::Bgra8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    };
    let set = engine.open(&spec, &sink.imports()).expect("open");
    sink.attach(set).expect("attach");
    let tick = Tick {
        delta: Duration::from_millis(16),
        input: Vec::new(),
    };
    // The file is decoded in the background, so the first pictures may still be empty; textures arrive later still.
    let (started, mut shown_for) = (Instant::now(), 0);
    while started.elapsed() < Duration::from_secs(120) && shown_for < 30 {
        step(&mut engine, &mut sink, &tick);
        let seen = sink.shown_bytes();
        if pixel(&seen, WIDTH / 2, HEIGHT / 2) != pixel(&seen, 0, 0) {
            shown_for += 1;
        }
    }
    report(&format!("the model showed after {:?}", started.elapsed()));
    sink.shown_bytes()
}

#[test]
fn a_gltf_model_arrives_through_the_fake_sink() {
    let picture = picture_of(quad_glb());
    let middle = pixel(&picture, WIDTH / 2, HEIGHT / 2);
    assert_ne!(middle, pixel(&picture, 0, 0), "no model in the middle");
    assert!(
        middle[0] > middle[2],
        "the model is orange, rgba order: {middle:?}"
    );
    if let Some(path) = std::env::var_os("FS_SCENE_PICTURE_MODEL") {
        image::save_buffer(path, &picture, WIDTH, HEIGHT, image::ColorType::Rgba8).expect("png");
    }
}

/// A model file of the person's own (plain glTF binary, for example made from a Draco one by the format adapter): the test
/// runs only when `FS_SCENE_MODEL_FILE` names it, and keeps the picture where `FS_SCENE_PICTURE_MODEL` says. Nothing of it is
/// kept in the repository.
#[test]
fn a_model_file_named_by_the_environment_is_shown() {
    let Some(file) = std::env::var_os("FS_SCENE_MODEL_FILE") else {
        return;
    };
    let picture = picture_of(std::fs::read(file).expect("the model file reads"));
    let lit = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&picture, x, y) != pixel(&picture, 0, 0))
        .count();
    assert!(lit > 1_000, "the model covers only {lit} pixels");
    if let Some(path) = std::env::var_os("FS_SCENE_PICTURE_MODEL") {
        image::save_buffer(path, &picture, WIDTH, HEIGHT, image::ColorType::Rgba8).expect("png");
    }
}
