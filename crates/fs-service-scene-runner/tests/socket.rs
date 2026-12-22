//! The socket of the runner: mode 0600, one connection, then the runner ends (needs Linux; the runner is started as a real process).
#![cfg(target_os = "linux")]

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const RUNNER: &str = env!("CARGO_BIN_EXE_fs-service-scene-runner");

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let base =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let dir = base.join(format!("fs-r-{}-{name}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("a fresh directory");
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[test]
fn the_runner_listens_0600_and_takes_one_connection_only() {
    let dir = Dir::new("one");
    let socket = dir.0.join("s");
    let mut runner = Command::new(RUNNER)
        .arg("--socket")
        .arg(&socket)
        .args(["--graphics", ""])
        .stdin(Stdio::null())
        .spawn()
        .expect("the runner starts");
    let end = Instant::now() + Duration::from_secs(20);
    while !socket.exists() {
        assert!(Instant::now() < end, "no socket");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The mode is set right after the bind.
    std::thread::sleep(Duration::from_millis(50));
    let mode = std::fs::metadata(&socket)
        .expect("the socket")
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let host = loop {
        if let Ok(host) = UnixStream::connect(&socket) {
            break host;
        }
        assert!(Instant::now() < end, "no connection");
    };
    while socket.exists() {
        assert!(Instant::now() < end, "the socket stays");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(UnixStream::connect(&socket).is_err(), "a second connection");
    drop(host);
    let status = loop {
        if let Some(status) = runner.try_wait().expect("askable") {
            break status;
        }
        if Instant::now() >= end {
            let _ = runner.kill();
            panic!("the runner does not end when the socket closes");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(status.success(), "{status}");
}

/// A handle the starter left open WITHOUT close-on-exec (as the test harness nextest does: here the write end of a pipe, copied to
/// number 7 by a shell that then becomes the runner) is closed by the runner before it serves anything: the read end the test
/// keeps sees the end of the stream while the runner is still alive.
#[test]
fn a_handle_the_starter_left_open_is_closed_by_the_runner() {
    use std::io::Read;
    let dir = Dir::new("leak");
    let socket = dir.0.join("s");
    let (mut reader, writer) = std::io::pipe().expect("a pipe");
    let mut runner = Command::new("sh")
        .arg("-c")
        .arg(r#"exec 7>&1 1>/dev/null; exec "$0" --socket "$1" --graphics """#)
        .arg(RUNNER)
        .arg(&socket)
        .stdin(Stdio::null())
        .stdout(writer)
        .spawn()
        .expect("the shell starts");
    let end = Instant::now() + Duration::from_secs(20);
    while !socket.exists() {
        assert!(Instant::now() < end, "no socket: the runner did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (sent, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut rest = Vec::new();
        let _ = sent.send(reader.read_to_end(&mut rest).map(|_| rest));
    });
    let seen = got.recv_timeout(Duration::from_secs(10));
    let alive = runner.try_wait().expect("askable").is_none();
    let _ = runner.kill();
    let _ = runner.wait();
    assert!(alive, "the runner ended instead of serving");
    assert!(
        matches!(seen, Ok(Ok(_))),
        "the leaked write end is still open in the runner: {seen:?}"
    );
}
