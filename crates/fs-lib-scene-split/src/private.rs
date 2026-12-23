//! Pattern: Guard – the ONE check that a directory is the user's alone: both ends of the split line use it (the host before it
//! makes its place, the engine before it listens), so the two can never drift apart.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// `Ok` if `dir` is a real directory (not a link to one) owned by this user, with no group or other permission bit at all.
///
/// # Errors
/// `PermissionDenied`, with the directory and the reason in its text so that a person can fix it: it is a link, it is not a
/// directory, it is not owned by this user, or it is open to the group or others. Any error of reading its metadata.
pub(crate) fn require_private(dir: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    let why = if meta.file_type().is_symlink() {
        "is a link"
    } else if !meta.is_dir() {
        "is not a directory"
    } else if meta.uid() != rustix::process::geteuid().as_raw() {
        "is not owned by you"
    } else if meta.mode() & 0o077 != 0 {
        "is open to the group or others (it must be mode 0700)"
    } else {
        return Ok(());
    };
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the directory {} {why}", dir.display()),
    ))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::PathBuf;

    use super::require_private;

    /// A directory that is removed again also when the test fails half way.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_link_a_file_and_an_open_directory_are_not_private() {
        let base = std::env::temp_dir().join(format!("fs-private-{}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&base)
            .expect("a directory");
        let scratch = Scratch(base.clone());
        let (link, file) = (base.join("link"), base.join("file"));
        std::os::unix::fs::symlink(&base, &link).expect("a link");
        std::fs::write(&file, b"x").expect("a file");
        assert!(require_private(&scratch.0).is_ok());
        for (refused, reason) in [(&link, "is a link"), (&file, "is not a directory")] {
            let error = require_private(refused).expect_err("refused");
            assert_eq!(
                error.kind(),
                std::io::ErrorKind::PermissionDenied,
                "{refused:?}"
            );
            let text = error.to_string();
            assert!(
                text.contains(reason) && text.contains(&refused.display().to_string()),
                "{text}"
            );
        }
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o701)).expect("mode");
        let open = require_private(&base)
            .expect_err("open to others")
            .to_string();
        assert!(open.contains("is open to the group or others"), "{open}");
    }
}
