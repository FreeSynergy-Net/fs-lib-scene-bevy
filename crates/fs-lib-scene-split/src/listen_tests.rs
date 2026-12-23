//! Pattern: Specification – who gets through the socket: its mode, the peer, the directory, the descriptors.

use std::io::{IoSlice, Read};
use std::mem::MaybeUninit;
use std::os::fd::AsFd;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::{Patience, Remote, accept_host};

fn send_descriptors(to: &UnixStream, fds: &[std::os::fd::BorrowedFd<'_>]) {
    let mut space = [MaybeUninit::uninit(); 1024];
    let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
    assert!(control.push(rustix::net::SendAncillaryMessage::ScmRights(fds)));
    rustix::net::sendmsg(
        to,
        &[IoSlice::new(b"x")],
        &mut control,
        rustix::net::SendFlags::empty(),
    )
    .expect("sent");
}

#[test]
fn a_descriptor_at_the_wrong_time_or_too_many_end_the_line() {
    let file = std::fs::File::open("/proc/self/exe").expect("a file");
    for (pending, count) in [(false, 1), (true, crate::line::MAX_DESCRIPTORS + 1)] {
        let (host, engine) = UnixStream::pair().expect("a pair");
        send_descriptors(&engine, &vec![file.as_fd(); count]);
        let inbox = std::cell::RefCell::new(crate::line::Inbox {
            pending,
            ..crate::line::Inbox::default()
        });
        let got = crate::line::receive(&host, &mut [0; 8], &inbox);
        assert!(got.is_err(), "pending {pending}, {count} descriptors");
        assert!(inbox.borrow().fds.is_empty());
    }
}

fn private_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("fs-t-{}-{name}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a fresh directory");
    dir
}

#[test]
fn the_socket_is_0600_and_somebody_who_is_not_the_parent_gets_nothing() {
    let dir = private_dir("listen");
    let socket = dir.join("s");
    let at = socket.clone();
    let listening = std::thread::spawn(move || accept_host(&at, Duration::from_secs(2)));
    let mut peer = loop {
        if let Ok(peer) = UnixStream::connect(&socket) {
            break peer;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mode = std::fs::metadata(&socket)
        .expect("the socket")
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    assert_eq!(peer.read(&mut [0; 1]).expect("closed"), 0, "not the parent");
    let outcome = listening.join().expect("no panic");
    assert_eq!(
        outcome.map(|_| ()).map_err(|e| e.kind()),
        Err(std::io::ErrorKind::TimedOut)
    );
    assert!(!socket.exists(), "nothing listens afterwards");
    std::fs::remove_dir(dir).expect("empty");
}

#[test]
fn a_directory_others_can_enter_is_refused() {
    let dir = private_dir("open");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("mode");
    let refused = accept_host(&dir.join("s"), Duration::from_millis(10));
    assert_eq!(
        refused.map(|_| ()).map_err(|e| e.kind()),
        Err(std::io::ErrorKind::PermissionDenied)
    );
    let started = Remote::start_in(
        &dir,
        std::path::Path::new("/bin/true"),
        "",
        Patience::default(),
    );
    assert_eq!(started.map(|_| ()).map_err(|r| r.status().code()), Err(503));
    std::fs::remove_dir(dir).expect("empty");
}

#[test]
fn a_directory_the_group_or_others_can_use_in_any_way_is_refused() {
    let dir = private_dir("bits");
    // Each of the six group and other bits alone is enough to refuse (a mask that forgets the group bits must fail here).
    for mode in [0o710, 0o720, 0o740, 0o701, 0o702, 0o704] {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).expect("mode");
        let refused = accept_host(&dir.join("s"), Duration::from_millis(10));
        assert_eq!(
            refused.map(|_| ()).map_err(|e| e.kind()),
            Err(std::io::ErrorKind::PermissionDenied),
            "{mode:o}"
        );
    }
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("mode");
    std::fs::remove_dir(dir).expect("empty");
}

#[test]
fn a_link_to_a_private_directory_is_not_a_private_directory() {
    let real = private_dir("real");
    let link = real.with_extension("link");
    std::os::unix::fs::symlink(&real, &link).expect("a link");
    let refused = accept_host(&link.join("s"), Duration::from_millis(10));
    std::fs::remove_file(&link).expect("the link");
    std::fs::remove_dir(real).expect("empty");
    assert_eq!(
        refused.map(|_| ()).map_err(|e| e.kind()),
        Err(std::io::ErrorKind::PermissionDenied)
    );
}

#[test]
fn a_runner_without_an_absolute_path_or_that_ends_at_once_is_unavailable() {
    let dir = private_dir("start");
    for runner in ["true", "/bin/false"] {
        let started = Remote::start_in(&dir, std::path::Path::new(runner), "", Patience::default());
        assert_eq!(
            started.map(|_| ()).map_err(|r| r.status().code()),
            Err(503),
            "{runner}"
        );
    }
    std::fs::remove_dir(dir).expect("the socket directory of a failed start is gone");
}
