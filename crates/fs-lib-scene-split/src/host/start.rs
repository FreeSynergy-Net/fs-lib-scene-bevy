//! Pattern: Factory – starting the engine process and connecting to its private socket.
//!
//! No existing launcher fits: those of the store and of the program shell either detach or wait for the end; this one must keep
//! the child, to see it end and to end it.

use std::fs::DirBuilder;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::seal::Seal;

/// How long a process whose socket was closed may take to end before it is killed.
const END_GRACE: Duration = Duration::from_secs(2);

/// Pattern: RAII – the engine process; dropping it makes sure it is gone.
pub(super) struct Process(Child);

impl Process {
    pub(super) fn id(&self) -> u32 {
        self.0.id()
    }

    /// For an engine that is lost: no grace.
    pub(super) fn end_now(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let end = Instant::now() + END_GRACE;
        while Instant::now() < end {
            match self.0.try_wait() {
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                _ => return,
            }
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A fresh directory of this user alone inside the user's runtime directory, removed again when dropped.
struct Place(PathBuf);

impl Place {
    fn new(runtime: &Path) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let refused = |why| io::Error::new(io::ErrorKind::PermissionDenied, why);
        if !runtime.is_absolute() {
            return Err(refused("XDG_RUNTIME_DIR is not set"));
        }
        let meta = std::fs::metadata(runtime)?;
        if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o077 != 0 {
            return Err(refused("the runtime directory is not private to this user"));
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir = runtime.join(format!(
            "fs-scene-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Not recursive: an existing entry (anybody's) is an error.
        DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }

    fn socket(&self) -> PathBuf {
        self.0.join("s")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.socket());
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// `true` if the one at the other end of `stream` is the process `child` of this user.
fn answers_as(stream: &UnixStream, child: u32) -> io::Result<bool> {
    let peer = rustix::net::sockopt::socket_peercred(stream.as_fd())?;
    Ok(peer.uid == rustix::process::geteuid()
        && u32::try_from(peer.pid.as_raw_nonzero().get()) == Ok(child))
}

/// Start `runner` and connect to it, at most `limit` long.
pub(super) fn start(
    runtime: &Path,
    runner: &Path,
    graphics: &str,
    limit: Duration,
    seal: &Seal,
) -> io::Result<(Process, UnixStream)> {
    if !runner.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the runner is not named by an absolute path",
        ));
    }
    let place = Place::new(runtime)?;
    let socket = place.socket();
    let mut command = Command::new(runner);
    seal.apply(
        &mut command,
        std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))),
    );
    let mut process = Process(
        command
            .arg("--socket")
            .arg(&socket)
            .arg("--graphics")
            .arg(graphics)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            // The engine's own words never reach the host's screen or log: a hostile file that takes it over could print into them.
            .stderr(Stdio::null())
            .spawn()?,
    );
    let end = Instant::now() + limit;
    loop {
        match UnixStream::connect(&socket) {
            Ok(stream) => {
                // The one who answers must be the process just started.
                if !answers_as(&stream, process.id())? {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "somebody else answers on the engine's socket",
                    ));
                }
                return Ok((process, stream));
            }
            Err(e) => {
                if process.0.try_wait()?.is_some() || Instant::now() >= end {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn only_the_started_process_may_answer() {
        // Both ends of a pair belong to this process.
        let (end, _other) = UnixStream::pair().expect("a pair");
        let me = std::process::id();
        assert!(answers_as(&end, me).expect("credentials"));
        assert!(!answers_as(&end, me + 1).expect("credentials"));
    }

    #[test]
    fn a_runtime_directory_others_can_enter_is_refused() {
        let dir = std::env::temp_dir().join(format!("fs-scene-private-{}", std::process::id()));
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("a directory");
        let mode = |bits| {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(bits)).expect("mode");
            Place::new(&dir).map(drop).map_err(|e| e.kind())
        };
        let private = mode(0o700);
        let open: Vec<_> = [0o750, 0o705, 0o710, 0o701].into_iter().map(mode).collect();
        std::fs::remove_dir(&dir).expect("left empty");
        assert_eq!(private, Ok(()));
        assert_eq!(open, [Err(io::ErrorKind::PermissionDenied); 4]);
    }
}
