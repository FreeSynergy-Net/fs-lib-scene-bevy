//! Pattern: Guard – the engine process starts with nothing but its three standard handles. A handle the host forgot to close
//! (a file, a socket, a key store) would be in reach of a hostile model file that takes the engine over: so the engine looks
//! at what it holds and, if there is more, refuses to start (fail closed; the host sees the start fail and finds the leak).

use std::io;
use std::path::PathBuf;

/// The handles this process holds beyond the three standard ones (numbers); the directory handle of the look itself is not counted.
///
/// # Errors
/// The list of handles cannot be read.
pub fn inherited_handles() -> io::Result<Vec<u32>> {
    let own = PathBuf::from(format!("/proc/{}/fd", std::process::id()));
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&own)? {
        let entry = entry?;
        let Some(number) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if number <= 2 || std::fs::read_link(entry.path()).is_ok_and(|to| to == own) {
            continue;
        }
        found.push(number);
    }
    found.sort_unstable();
    Ok(found)
}

/// Close every handle beyond the three standard ones with `close` (the closing itself is the caller's: it needs `unsafe`, which
/// this library does not have), then look again.
///
/// Bounded: the numbers come from the list of what is open (`/proc/<pid>/fd`), never from a loop over the largest possible number.
///
/// # Errors
/// The list cannot be read, or a handle is still open after `close` was called for it.
pub fn close_inherited(mut close: impl FnMut(u32)) -> io::Result<()> {
    for number in inherited_handles()? {
        close(number);
    }
    let left = inherited_handles()?;
    if left.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} handles could not be closed",
            left.len()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_that_is_held_is_found() {
        use std::os::fd::AsRawFd;
        let file = std::fs::File::open("/proc/self/stat").expect("a file");
        let number = u32::try_from(file.as_raw_fd()).expect("a handle number");
        assert!(inherited_handles().expect("readable").contains(&number));
        drop(file);
        assert!(!inherited_handles().expect("readable").contains(&number));
    }

    #[test]
    fn a_leaked_handle_is_closed_and_one_that_cannot_be_closed_refuses() {
        use std::collections::HashMap;
        use std::os::fd::AsRawFd;
        // Other tests of this process open and close handles at the same time, so the proof is about OUR handle.
        let file = std::fs::File::open("/proc/self/stat").expect("a file");
        let number = u32::try_from(file.as_raw_fd()).expect("a handle number");
        // A closer that does nothing: the handle stays, so the result must be a refusal.
        let refused = close_inherited(|_| {});
        assert!(refused.is_err(), "a handle that stays open must refuse");
        // A closer that really closes (by dropping the owner of that number).
        let mut owners: HashMap<u32, std::fs::File> = HashMap::from([(number, file)]);
        let _ = close_inherited(|n| drop(owners.remove(&n)));
        assert!(owners.is_empty(), "the closer was called for our handle");
        assert!(!inherited_handles().expect("readable").contains(&number));
    }
}
