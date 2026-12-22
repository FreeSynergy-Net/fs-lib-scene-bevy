//! Pattern: Adapter – a Bevy `App` without window, event loop or GUI, driven one picture at a time.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use bevy::app::TerminalCtrlCHandlerPlugin;
use bevy::asset::io::AssetSourceBuilder;
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::PollType;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::{Backends, WgpuSettings};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use fs_kernel_scene_frame::{FrameError, SceneInput};

use crate::control::{self, Controlled};
use crate::models::{ModelDir, SOURCE};
use crate::parts::DefaultCamera;

/// Longest side served, in pixels, even if the device could do more.
const MAX_SIDE: u32 = 16_384;

pub(crate) struct Headless {
    app: App,
    target: Option<Handle<Image>>,
    transparent: bool,
    backdrop: Option<Color>,
}

impl Headless {
    pub(crate) fn new(graphics: &str) -> Self {
        let mut settings = WgpuSettings::default();
        let asked = Backends::from_comma_list(graphics);
        if !asked.is_empty() {
            settings.backends = Some(asked);
        }
        let mut app = App::new();
        // The memory the glTF decoder reads from: registered before the asset plugin builds its sources.
        let models = Dir::default();
        let reader = models.clone();
        app.register_asset_source(
            SOURCE,
            AssetSourceBuilder::new(move || {
                Box::new(MemoryAssetReader {
                    root: reader.clone(),
                })
            }),
        );
        app.insert_resource(ModelDir(models));
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: settings.into(),
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                // The process belongs to the host: no signal handler of ours, and one update is one finished render.
                .disable::<TerminalCtrlCHandlerPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        );
        app.finish();
        app.cleanup();
        // The default camera is nobody's data, so the person may turn it.
        let eye = Vec3::new(0.0, 2.0, 6.0);
        let orbit = control::controls()
            .get(control::ORBIT)
            .map(|way| Controlled(way.take(eye, Vec3::ZERO)));
        let mut camera = app.world_mut().spawn((
            Camera3d::default(),
            crate::look::EXPOSURE,
            Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y),
            DefaultCamera::default(),
        ));
        if let Some(orbit) = orbit {
            camera.insert(orbit);
        }
        Self {
            app,
            target: None,
            transparent: false,
            backdrop: None,
        }
    }

    /// The color behind everything, as the scene asks (`None`: the engine's own).
    pub(crate) fn backdrop(&mut self, color: Option<Color>) {
        self.backdrop = color;
        self.clear();
    }

    fn clear(&mut self) {
        let clear = if self.transparent {
            ClearColor(Color::NONE)
        } else {
            self.backdrop.map_or_else(ClearColor::default, ClearColor)
        };
        self.app.world_mut().insert_resource(clear);
    }

    pub(crate) fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    /// Hand the raw input of a tick to the controlled cameras.
    pub(crate) fn input(&mut self, input: &[SceneInput]) {
        control::drive(self.app.world_mut(), input);
    }

    pub(crate) fn max_side(&self) -> u32 {
        let device = self.app.world().resource::<RenderDevice>();
        device.limits().max_texture_dimension_2d.min(MAX_SIDE)
    }

    /// Draw into `target` from now on; with `transparent` the empty parts stay clear.
    pub(crate) fn attach(&mut self, target: Handle<Image>, transparent: bool) {
        self.transparent = transparent;
        self.clear();
        self.target = Some(target);
    }

    /// Stop drawing into a target.
    pub(crate) fn detach(&mut self) {
        self.target = None;
        for camera in self.cameras() {
            let world = self.app.world_mut();
            world.entity_mut(camera).insert(RenderTarget::default());
        }
    }

    fn cameras(&mut self) -> Vec<Entity> {
        let world = self.app.world_mut();
        let mut cameras = world.query_filtered::<Entity, With<Camera>>();
        cameras.iter(world).collect()
    }

    /// Every camera, also one that came later, looks into the target.
    fn aim(&mut self, target: &Handle<Image>) {
        for camera in self.cameras() {
            let mut entity = self.app.world_mut().entity_mut(camera);
            let aimed = entity
                .get::<RenderTarget>()
                .and_then(RenderTarget::as_image);
            if aimed != Some(target) {
                entity.insert(RenderTarget::from(target.clone()));
            }
        }
    }

    /// Advance the scene by `delta`, draw, and read the finished picture back (tightly packed rows).
    pub(crate) fn picture(
        &mut self,
        delta: Duration,
        deadline: Instant,
    ) -> Result<Vec<u8>, FrameError> {
        let target = self.target.clone().ok_or(FrameError::NotOpen)?;
        self.aim(&target);
        let (send, captured) = mpsc::channel();
        self.app
            .world_mut()
            .spawn(Screenshot::image(target))
            .observe(move |shot: On<ScreenshotCaptured>| {
                let _ = send.send(shot.image.data.clone());
            });
        // The read-back arrives some updates later; only the first of them moves the time.
        let mut step = delta;
        loop {
            self.app
                .world_mut()
                .insert_resource(TimeUpdateStrategy::ManualDuration(step));
            step = Duration::ZERO;
            self.app.update();
            let left = deadline.saturating_duration_since(Instant::now());
            // A timeout here is found by the deadline check below.
            let _ = self
                .app
                .world()
                .resource::<RenderDevice>()
                .poll(PollType::Wait {
                    submission_index: None,
                    timeout: Some(left),
                });
            if let Ok(data) = captured.try_recv() {
                return data.ok_or_else(|| FrameError::Lost("the read-back is empty".into()));
            }
            if Instant::now() >= deadline {
                return Err(FrameError::Lost("gpu timeout".into()));
            }
        }
    }
}
