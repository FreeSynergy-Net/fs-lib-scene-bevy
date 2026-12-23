//! Pattern: Guard – the ONE check that a directory is the user's alone: both ends of the split line use it (the host before it
//! makes its place, the engine before it listens), so the two can never drift apart.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// `Ok` if `dir` is a real directory (not a link to one) owned by this user, with no group or other permission bit at all.
///
/// # Errors
/// `PermissionDenied` when it is a link, not a directory, somebody else's, or open to the group or others; any error of
/// reading its metadata.
#[allow(clippy::verbose_bit_mask)] // permission bits read better as bits
pub(crate) fn require_private(dir: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.is_dir()
        && meta.uid() == rustix::process::geteuid().as_raw()
        && meta.mode() & 0o077 == 0
    {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the directory is not private to this user",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    use super::require_private;

    #[test]
    fn a_link_a_file_and_an_open_directory_are_not_private() {
        let base = std::env::temp_dir().join(format!("fs-private-{}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&base)
            .expect("a directory");
        let (link, file) = (base.join("link"), base.join("file"));
        std::os::unix::fs::symlink(&base, &link).expect("a link");
        std::fs::write(&file, b"x").expect("a file");
        assert!(require_private(&base).is_ok());
        for refused in [&link, &file] {
            let kind = require_private(refused).map_err(|e| e.kind());
            assert_eq!(
                kind,
                Err(std::io::ErrorKind::PermissionDenied),
                "{refused:?}"
            );
        }
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o701)).expect("mode");
        assert!(require_private(&base).is_err());
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("mode");
        std::fs::remove_file(&link).expect("link");
        std::fs::remove_file(&file).expect("file");
        std::fs::remove_dir(&base).expect("empty");
    }
}
