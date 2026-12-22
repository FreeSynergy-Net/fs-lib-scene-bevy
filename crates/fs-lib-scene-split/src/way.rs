//! Pattern: Strategy (one registered way) – the way `process` of the link plan for the part `scene`.

use std::path::PathBuf;

use fs_kernel_interfaces::object::{Keyed, PROCESS, Reply, Way};
use fs_kernel_scene_stage::refuse;

use crate::{Remote, SceneEngine};

/// The part word of the 3D engine in a link plan.
pub const PART: &str = "scene";

/// Pattern: Strategy – reach the engine by starting the runner and connecting to it.
pub struct ProcessWay {
    runner: PathBuf,
    graphics: String,
}

impl ProcessWay {
    /// `runner` is the absolute path of `fs-service-scene-runner`; `graphics` the host's graphics backend (see `BevyEngine::new`).
    #[must_use]
    pub fn new(runner: PathBuf, graphics: &str) -> Self {
        Self {
            runner,
            graphics: graphics.to_owned(),
        }
    }
}

impl Keyed for ProcessWay {
    fn key(&self) -> &str {
        PROCESS
    }
}

impl Way<dyn SceneEngine> for ProcessWay {
    fn open<'a>(&'a self, part: &'a str) -> Reply<'a, Box<dyn SceneEngine>> {
        Box::pin(async move {
            if part != PART {
                return Err(refuse::unsupported(part));
            }
            let remote = Remote::start(&self.runner, &self.graphics)?;
            Ok(Box::new(remote) as Box<dyn SceneEngine>)
        })
    }
}
