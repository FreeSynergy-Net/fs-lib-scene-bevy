//! Pattern: Value Object – what the confinement is asked to allow. Data, with floors in code: a plan that breaks a floor is refused.

use std::fmt;
use std::path::{Component, Path, PathBuf};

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
    /// The process has other threads than the calling one, which a confinement would leave out (thread count found).
    Threads(usize),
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
            Self::Threads(n) => write!(
                to,
                "{n} threads run; a confinement binds only the calling thread and those it makes later"
            ),
            Self::System(why) => write!(to, "the system refused the confinement: {why}"),
        }
    }
}

impl std::error::Error for Refused {}

/// Floor: where people's own files live; a plan reads none of them and no folder above them (decided in code, never read from the
/// environment, which the host supplies).
const PRIVATE_ROOTS: [&str; 6] = [
    "/home",
    "/root",
    "/run/user",
    "/var/home",
    "/tmp",
    "/var/tmp",
];

/// Whether `path` is `/`, is, holds or lies below a private root, or is a `/proc` path other than `/proc/self` and below.
fn forbidden(path: &Path) -> bool {
    let private = PRIVATE_ROOTS
        .iter()
        .map(Path::new)
        .any(|root| path.starts_with(root) || root.starts_with(path));
    let own = Path::new("/proc").join(std::process::id().to_string());
    let proc =
        path.starts_with("/proc") && !path.starts_with("/proc/self") && !path.starts_with(own);
    !path.is_absolute() || path == Path::new("/") || private || proc
}

/// A path with a `.` or `..` component, or one that is not text: its text says one thing and the file system another.
fn has_dots(path: &Path) -> bool {
    // The text, not `components()`: that already drops a `.` in the middle of a path.
    path.to_str()
        .is_none_or(|text| text.split('/').any(|part| part == "." || part == ".."))
}

/// Floor (deny, no profile lifts it): the first name below `/dev` that is never a device of a plan (A4 D1, A3): memory and port access,
/// input injection, terminals, and the folders that hold FILES (tmpfs). A name that STARTS with one of these counts (`tty0`).
const DENIED_IN_DEV: [&str; 11] = [
    "mem",
    "kmem",
    "port",
    "uinput",
    "input",
    "tty",
    "pts",
    "ptmx",
    "shm",
    "mqueue",
    "hugepages",
];

/// Floor (allow-list): the only first names below `/dev` a plan may list, as exact names: the graphics render nodes, the NVIDIA nodes and
/// `null`. A profile may list fewer, never other ones.
const ALLOWED_IN_DEV: [&str; 7] = [
    "dri",
    "null",
    "nvidiactl",
    "nvidia-uvm",
    "nvidia-uvm-tools",
    "nvidia-modeset",
    "nvidia-caps",
];

/// Whether the first name below `/dev` is on the allow-list: an EXACT name (so `nullb0`, a block device, is not `null`), or `nvidia`
/// followed by digits only (`nvidia0`, `nvidia1`).
fn allowed_name(first: &str) -> bool {
    ALLOWED_IN_DEV.contains(&first)
        || first
            .strip_prefix("nvidia")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `path` is a device path a plan may list: a clean absolute path below `/dev` whose first name is on the allow-list and not on
/// the deny floor. Asked of the text AND of the resolved target.
fn device_ok(path: &Path) -> bool {
    let Ok(below) = path.strip_prefix("/dev") else {
        return false;
    };
    let mut names = below.components();
    let Some(Component::Normal(first)) = names.next() else {
        return false;
    };
    let first = first.to_string_lossy();
    names.all(|part| matches!(part, Component::Normal(_)))
        && !DENIED_IN_DEV.iter().any(|bad| first.starts_with(bad))
        && allowed_name(&first)
}

/// Whether the resolved `target` is a character device or a folder (the allow-listed `/dev/dri`); never a plain file, a block device
/// or a socket.
#[cfg(unix)]
fn device_kind_ok(target: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(target).is_ok_and(|meta| meta.file_type().is_char_device() || meta.is_dir())
}

/// Where the system has no device nodes of this kind (Windows) nothing is a device: closed.
#[cfg(not(unix))]
fn device_kind_ok(_target: &Path) -> bool {
    false
}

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
    /// What the plan wanted but a floor forbids (said in the report, never silently dropped).
    pub left_out: Vec<PathBuf>,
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
        let (own, left_out) = if forbidden(own_folder) {
            (None, vec![own_folder.to_path_buf()])
        } else {
            (Some(own_folder.to_path_buf()), Vec::new())
        };
        Self {
            read: read.iter().map(PathBuf::from).chain(own).collect(),
            devices: ["/dev/dri", "/dev/null"]
                .iter()
                .map(PathBuf::from)
                .collect(),
            minimum: None,
            left_out,
            memory: 6 * GIB,
        }
    }

    /// The floors: no path is relative, `/` and the private roots (`/home`, `/root`, `/run/user`, `/var/home`, `/tmp`, `/var/tmp`,
    /// and every folder above them) are never read, `/proc` only as `/proc/self`, a device is on the allow-list below `/dev` (`dri`, `nvidia*`, `null`), never on the deny floor (`mem`, `kmem`, `port`, `uinput`, `input`, `tty*`, `pts`, `ptmx`, `shm`, `mqueue`, `hugepages`), and after resolving still a character device or a folder.
    ///
    /// # Errors
    /// [`Refused::Floor`] naming the first path that breaks one.
    pub fn check(&self) -> Result<(), Refused> {
        for path in self.read.iter().chain(&self.devices) {
            if has_dots(path) {
                return Err(Refused::Floor(path.clone()));
            }
        }
        for path in &self.read {
            if forbidden(path) {
                return Err(Refused::Floor(path.clone()));
            }
        }
        if self.memory == 0 || self.memory > MOST_MEMORY {
            return Err(Refused::Memory(self.memory));
        }
        for path in &self.devices {
            if !device_ok(path) {
                return Err(Refused::Floor(path.clone()));
            }
        }
        Ok(())
    }

    /// The paths the confinement really uses: every path resolved through the file system (links followed) and the floors asked of
    /// the RESULT, because the system opens the real target, not the text. A path that cannot be resolved (it does not exist here)
    /// is left out and returned in the third list so the report can say it.
    ///
    /// # Errors
    /// [`Refused::Floor`] naming the path whose target breaks a floor.
    #[allow(clippy::type_complexity)]
    pub fn resolved(&self) -> Result<(Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>), Refused> {
        self.check()?;
        let mut gone = Vec::new();
        let mut read = Vec::new();
        for path in &self.read {
            match std::fs::canonicalize(path) {
                Ok(target) if forbidden(&target) => return Err(Refused::Floor(path.clone())),
                Ok(target) => read.push(target),
                Err(_) => gone.push(path.clone()),
            }
        }
        let mut devices = Vec::new();
        for path in &self.devices {
            match std::fs::canonicalize(path) {
                Ok(target) if !device_ok(&target) || !device_kind_ok(&target) => {
                    return Err(Refused::Floor(path.clone()));
                }
                Ok(target) => devices.push(target),
                Err(_) => gone.push(path.clone()),
            }
        }
        Ok((read, devices, gone))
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
