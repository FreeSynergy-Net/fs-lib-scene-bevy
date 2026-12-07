//! Pattern: Decorator (test) – the contract's `FakeSink`, given the importing half of `cpu-shared`, receives real pictures.
//!
//! `FakeSink` keeps the order of the buffers; it can only name its own transport, so the set is handed to it under that name
//! after the shared blocks were taken from the tickets. Set `FS_SCENE_PICTURE` to a path to keep the picture as PNG.

use std::time::Duration;

use bevy::prelude::*;
use fs_kernel_scene_frame::fake::FakeSink;
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSink, FrameSize, FrameSource, FrameSpec, PixelFormat,
    Reach, SwapSet, Tick, TransportId, TransportOffer,
};

use crate::furnish::Furnish;
use fs_scene_transport_shm::{Handle, View};

use crate::{BevyEngine, CPU_SHARED, FIELD_SIZE, FIELD_STRIDE};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
/// Pictures measured for the printed time.
const TIMED: u32 = 30;

struct Cube;

impl Furnish for Cube {
    fn furnish(&self, world: &mut World) {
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
        self.blocks[usize::from(shown.buffer.0)].bytes().to_vec()
    }
}

fn pixel(picture: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * WIDTH + x) * 4) as usize;
    picture[at..at + 4].try_into().expect("four bytes")
}

#[test]
fn a_cube_arrives_through_the_fake_sink() {
    let mut engine = BevyEngine::start("", Box::new(Cube)).expect("the engine starts");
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
    for _ in 0..200 {
        let ready = engine.frame(&tick).expect("frame");
        if let Some(old) = sink.show(ready).expect("show") {
            engine.release(old);
        }
        let seen = sink.shown_bytes();
        if pixel(&seen, WIDTH / 2, HEIGHT / 2) != pixel(&seen, 0, 0) {
            break;
        }
    }
    let started = std::time::Instant::now();
    for _ in 0..TIMED {
        let ready = engine.frame(&tick).expect("frame");
        if let Some(old) = sink.show(ready).expect("show") {
            engine.release(old);
        }
    }
    println!(
        "{WIDTH}x{HEIGHT}: {:?} per frame()",
        started.elapsed() / TIMED
    );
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
