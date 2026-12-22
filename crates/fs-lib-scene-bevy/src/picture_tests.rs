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

pub(crate) const WIDTH: u32 = 1280;
pub(crate) const HEIGHT: u32 = 720;
/// Pictures measured for the printed time.
const TIMED: u32 = 30;

/// How long the tests wait for a picture. They run on a software rasteriser (llvmpipe, WARP) and side by side, so the default
/// of a graphics card (250 ms) is far too short; the longer budget is what the tests are held against. (The budgets as data per
/// platform come with the CI profile, card of c7.)
pub(crate) fn patience() -> Waiting {
    Waiting::default()
        .with_frame(Duration::from_secs(10))
        .with_first_frame(Duration::from_secs(30))
}

/// Past the capture of the test harness, which hides the output of a passing test.
pub(crate) fn report(line: &str) {
    let _ = writeln!(std::io::stderr(), "scene picture: {line}");
}

/// One picture from the engine to the sink; returns how long `frame` took.
pub(crate) fn step(engine: &mut BevyEngine, sink: &mut SharedSink, tick: &Tick) -> Duration {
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
pub(crate) struct SharedSink {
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
    pub(crate) fn shown_bytes(&self) -> Vec<u8> {
        let shown = self.fake.shown().expect("a picture is shown");
        let block = &self.blocks[usize::from(shown.buffer.0)];
        let mut bytes = vec![0u8; block.len()];
        assert!(block.copy_to(0, &mut bytes), "the block reads");
        bytes
    }
}

pub(crate) fn pixel(picture: &[u8], x: u32, y: u32) -> [u8; 4] {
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
