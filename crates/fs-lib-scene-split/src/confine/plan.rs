//! Pattern: Value Object – what the confinement is asked to allow. Data, with floors in code: a plan that breaks a floor is refused.

use std::fmt;
use std::path::{Path, PathBuf};

/// Why a confinement was not made.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The plan breaks a floor (a path that must never be allowed).
    Floor(PathBuf),
    /// The system gives less than the plan's minimum.
    Below {
        /// The level the plan asks for.
        wanted: u8,
        /// The level the system gives.
        got: u8,
    },
    /// The memory the plan allows is nothing or more than the floor.
    Memory(u64),
    /// The system refused the request.
    System(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Floor(path) => write!(
                to,
                "the confinement plan allows {}, which no plan may",
                path.display()
            ),
            Self::Below { wanted, got } => write!(
                to,
                "the system confines at level {got}, the plan needs {wanted}"
            ),
            Self::Memory(bytes) => write!(
                to,
                "the confinement plan allows {bytes} bytes of memory, which no plan may"
            ),
            Self::System(why) => write!(to, "the system refused the confinement: {why}"),
        }
    }
}

impl std::error::Error for Refused {}

/// Bytes in a gibibyte.
const GIB: u64 = 1 << 30;
/// Floor: no plan may allow more memory than this (stricter yes, weaker never).
pub(crate) const MOST_MEMORY: u64 = 16 * GIB;

/// What the engine process may reach. Everything else is closed to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Read-only: the runner's own files, system libraries and graphics drivers.
    pub read: Vec<PathBuf>,
    /// Read and write: only device nodes (the graphics device), never a directory of files.
    pub devices: Vec<PathBuf>,
    /// The lowest confinement level (the system's own number) the plan accepts; below it the start is refused. `None` = best
    /// effort, said out loud in the report (a stricter profile asks for a number, never a weaker one).
    pub minimum: Option<u8>,
    /// The most memory (bytes of data segment and private writable mappings) the process may hold, set before the engine starts.
    /// Not the whole address space: graphics drivers reserve large virtual ranges.
    pub memory: u64,
}

impl Plan {
    /// What a graphics engine needs on a Linux system: these paths are data and may be changed by a profile; the floors are not.
    #[must_use]
    pub fn standard(own_folder: &Path) -> Self {
        let read = [
            "/usr",
            "/lib",
            "/lib64",
            "/etc/ld.so.cache",
            "/etc/ld.so.conf",
            "/etc/ld.so.conf.d",
            "/etc/vulkan",
            "/etc/glvnd",
            "/etc/os-release",
            "/sys/devices",
            "/sys/class/drm",
            "/proc/self",
        ];
        Self {
            read: read
                .iter()
                .map(PathBuf::from)
                .chain([own_folder.to_path_buf()])
                .collect(),
            devices: ["/dev/dri", "/dev/null"]
                .iter()
                .map(PathBuf::from)
                .collect(),
            minimum: None,
            memory: 6 * GIB,
        }
    }

    /// The floors: no path is relative, `/` and the home folder are never read, a device is below `/dev`.
    ///
    /// # Errors
    /// [`Refused::Floor`] naming the first path that breaks one.
    pub fn check(&self) -> Result<(), Refused> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        for path in &self.read {
            let broken = !path.is_absolute()
                || path == Path::new("/")
                || home.as_deref().is_some_and(|home| path == home);
            if broken {
                return Err(Refused::Floor(path.clone()));
            }
        }
        if self.memory == 0 || self.memory > MOST_MEMORY {
            return Err(Refused::Memory(self.memory));
        }
        for path in &self.devices {
            if !path.is_absolute() || !path.starts_with("/dev") || path == Path::new("/dev") {
                return Err(Refused::Floor(path.clone()));
            }
        }
        Ok(())
    }

    /// Whether `got` (the system's level, `None` = nothing) meets the minimum the plan asks for.
    ///
    /// # Errors
    /// [`Refused::Below`].
    pub fn minimum_met(&self, got: Option<u8>) -> Result<(), Refused> {
        match self.minimum {
            Some(wanted) if got.unwrap_or(0) < wanted => Err(Refused::Below {
                wanted,
                got: got.unwrap_or(0),
            }),
            _ => Ok(()),
        }
    }
}
