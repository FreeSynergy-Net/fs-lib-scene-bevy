//! Pattern: Guard – who may become the host: the process that started this one, of the same user, and only once.

use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

use async_io::{Async, Timer};
use futures::future::{Either, select};

/// `true` if `peer` is the process that started this one, running as the same user.
fn is_parent(peer: &UnixStream) -> bool {
    rustix::net::sockopt::socket_peercred(peer.as_fd()).is_ok_and(|cred| {
        cred.uid == rustix::process::geteuid() && Some(cred.pid) == rustix::process::getppid()
    })
}

/// A directory nobody but this user can enter.
#[allow(clippy::verbose_bit_mask)] // permission bits read better as bits
fn private(dir: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.is_dir()
        && meta.uid() == rustix::process::geteuid().as_raw()
        && meta.mode() & 0o077 == 0
    {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the socket's directory is not private to this user",
        ))
    }
}

/// Listen at `path` (mode 0600, in a private directory) until the parent process connects, at most `limit`. Anybody else who
/// connects is closed at once. After the one connection the socket is removed and nothing listens any more.
///
/// # Errors
/// The directory is not private, the path exists, or the parent did not connect in time.
pub fn accept_host(path: &Path, limit: Duration) -> io::Result<UnixStream> {
    let dir = path
        .parent()
        .filter(|_| path.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not an absolute path"))?;
    private(dir)?;
    let listener = UnixListener::bind(path)?;
    // Inside the private directory nobody else can reach the socket before its mode is set.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let listener = Async::new(listener)?;
    let accepted = futures::executor::block_on(async {
        let wait = async {
            loop {
                let (stream, _) = listener.accept().await?;
                if is_parent(stream.get_ref()) {
                    return stream.into_inner();
                }
            }
        };
        match select(std::pin::pin!(wait), Timer::after(limit)).await {
            Either::Left((stream, _)) => stream,
            Either::Right(_) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the host did not connect",
            )),
        }
    });
    drop(listener);
    let _ = std::fs::remove_file(path);
    accepted
}
