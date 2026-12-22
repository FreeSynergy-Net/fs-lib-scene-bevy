//! Pattern: Specification – a confined process cannot do what a taken-over decoder would try: read other files, write any file,
//! open a TCP connection or a pathname Unix socket, read the memory of its parent, signal it, hold more memory than allowed.
//!
//! No test harness: the confinement binds the calling thread and the threads made later, so the confined child must be the MAIN
//! thread of its own process. The parent (this binary without a switch) starts itself once per row with the row's name in the
//! environment and judges the exit.
#![allow(missing_docs)]

#[cfg(target_os = "linux")]
#[path = "confine/floors.rs"]
mod floors_rows;

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(target_os = "linux")]
mod linux {

    use std::io::ErrorKind;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::process::Command;

    use fs_lib_scene_split::{Plan, Refused, Report, confine_engine};

    const SWITCH: &str = "FS_CONFINE_ROW";

    /// The rows: a name and what the confined child does.
    type Row = (&'static str, fn() -> Result<(), String>);
    const ROWS: [Row; 5] = [
        ("hostile", hostile),
        ("hostile-from-a-later-thread", from_a_later_thread),
        ("a-second-thread-refuses", a_second_thread_refuses),
        ("pathname-socket", pathname_socket),
        ("memory-bomb", memory_bomb),
    ];

    /// The names of the tests, as the libtest protocol lists them (a harness such as nextest asks `--list --format terse`).
    fn names() -> Vec<&'static str> {
        std::iter::once("floors")
            .chain(ROWS.iter().map(|(name, _)| *name))
            .collect()
    }

    pub(super) fn main() {
        if let Some(row) = std::env::var_os(SWITCH) {
            child(&row.to_string_lossy());
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|arg| arg == "--list") {
            // Only the plain list: no ignored tests exist.
            if !args.iter().any(|arg| arg == "--ignored") {
                for name in names() {
                    println!("{name}: test");
                }
            }
            return;
        }
        let asked: Vec<&str> = match args.iter().position(|arg| arg == "--exact") {
            Some(at) => args
                .iter()
                .skip(at + 1)
                .filter(|arg| !arg.starts_with("--"))
                .map(String::as_str)
                .collect(),
            None => names(),
        };
        let mut failed = false;
        for name in asked {
            let ok = parent(name);
            println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
            failed |= !ok;
        }
        if failed {
            std::process::exit(101);
        }
    }

    /// The confined child: runs ONE row on the main thread of its own process and ends with the verdict.
    fn child(row: &str) -> ! {
        let Some((_, run)) = ROWS.iter().find(|(name, _)| *name == row) else {
            eprintln!("no row {row}");
            std::process::exit(2);
        };
        match run() {
            Ok(()) => std::process::exit(0),
            Err(why) => {
                eprintln!("CONFINE-FAILED {row}: {why}");
                std::process::exit(3);
            }
        }
    }

    /// One test: the floors in this process, every other row in a child of its own.
    fn parent(name: &str) -> bool {
        if name == "floors" {
            return std::panic::catch_unwind(super::floors_rows::floors).is_ok();
        }
        let out = Command::new(std::env::current_exe().expect("this binary"))
            .env(SWITCH, name)
            .env("FS_CONFINE_SOCKET", parent_socket())
            .output()
            .expect("the child starts");
        let said = String::from_utf8_lossy(&out.stdout);
        let wrong = String::from_utf8_lossy(&out.stderr);
        // The memory bomb is MEANT to end badly: it must not print that it got through, and it must not end in order.
        let ok = if name == "memory-bomb" {
            !said.contains("NOT-LIMITED") && !out.status.success()
        } else {
            out.status.success()
        };
        if !ok {
            println!("{wrong}\n{said}");
        }
        ok
    }

    /// A pathname socket the PARENT listens on, outside every plan.
    fn parent_socket() -> PathBuf {
        use std::sync::OnceLock;
        static SOCKET: OnceLock<(PathBuf, UnixListener)> = OnceLock::new();
        SOCKET
            .get_or_init(|| {
                let path =
                    std::env::temp_dir().join(format!("fs-confine-parent-{}", std::process::id()));
                let _ = std::fs::remove_file(&path);
                let listener = UnixListener::bind(&path).expect("the parent's socket");
                (path, listener)
            })
            .0
            .clone()
    }

    fn folder() -> PathBuf {
        std::env::current_exe()
            .expect("this binary")
            .parent()
            .expect("a folder")
            .to_path_buf()
    }

    fn denied<T>(what: &str, got: std::io::Result<T>) -> Result<(), String> {
        match got {
            Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(()),
            Err(e) => Err(format!(
                "{what}: refused, but as {e} and not as permission denied"
            )),
            Ok(_) => Err(format!("{what}: it worked")),
        }
    }

    fn confined() -> Result<Report, String> {
        let report = confine_engine(&Plan::standard(&folder())).map_err(|e| e.to_string())?;
        println!("{}", report.say());
        Ok(report)
    }

    /// Everything a taken-over decoder would try, from the calling thread.
    fn probe(report: &Report) -> Result<(), String> {
        let parent = std::os::unix::process::parent_id();
        denied("read /etc/passwd", std::fs::File::open("/etc/passwd"))?;
        let home = std::env::var_os("HOME").unwrap_or_else(|| "/root".into());
        denied("read the home folder", std::fs::read_dir(home))?;
        denied("read /home", std::fs::read_dir("/home"))?;
        denied("read /tmp", std::fs::read_dir("/tmp"))?;
        let probe = std::env::temp_dir().join("fs-confine-probe");
        denied(
            "write a file",
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(probe),
        )?;
        denied(
            "read the memory of the parent",
            std::fs::File::open(format!("/proc/{parent}/mem")),
        )?;
        denied(
            "read the environment of the parent",
            std::fs::File::open(format!("/proc/{parent}/environ")),
        )?;
        let covered = |rule: &str| !report.missing.iter().any(|(r, _)| *r == rule);
        if covered("tcp") {
            denied(
                "a TCP connection",
                std::net::TcpStream::connect("127.0.0.1:9"),
            )?;
        }
        if covered("scope") {
            let pid = i32::try_from(parent).map_err(|e| e.to_string())?;
            match rustix::process::Pid::from_raw(pid).map(rustix::process::test_kill_process) {
                Some(Err(e)) if e == rustix::io::Errno::PERM => {}
                other => {
                    return Err(format!(
                        "a signal to the parent: {other:?}, not permission denied"
                    ));
                }
            }
        }
        // What it MAY do still works: it reads its own folder, unless the folder lies in a private root (a CI checkout under /home):
        // then the floors left it out, the report said so, and it is closed like the rest.
        let left_out = report
            .notes
            .iter()
            .any(|note| note.contains("left out (a floor"));
        let own = std::fs::read_dir(folder());
        if left_out {
            denied("its own folder, which a floor left out", own)?;
        } else {
            own.map_err(|e| format!("its own folder: {e}"))?;
        }
        Ok(())
    }

    fn hostile() -> Result<(), String> {
        let report = confined()?;
        if report.level.is_none() {
            return Ok(());
        }
        // D2: the report says what a device may be used for, and that is all (least rights, a floor in code).
        if !report
            .enforced
            .iter()
            .any(|rule| rule.contains("devices read, write and ioctl only"))
        {
            return Err(format!(
                "the report does not say the least device rights: {report:?}"
            ));
        }
        probe(&report)
    }

    /// The same, from a thread made AFTER the confinement: it inherits it.
    fn from_a_later_thread() -> Result<(), String> {
        let report = confined()?;
        if report.level.is_none() {
            return Ok(());
        }
        std::thread::spawn(move || probe(&report))
            .join()
            .map_err(|_| "the thread panicked".to_owned())?
    }

    /// A confinement asked while a second thread runs is refused, not applied to one of them.
    fn a_second_thread_refuses() -> Result<(), String> {
        let (keep, hold) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            let _ = hold.recv();
        });
        let result = confine_engine(&Plan::standard(&folder()));
        let _ = keep.send(());
        let _ = other.join();
        match result {
            Err(Refused::Threads(n)) if n >= 2 => Ok(()),
            other => Err(format!("with two threads the confinement gave {other:?}")),
        }
    }

    /// `connect()` to a pathname socket outside the plan (`D-Bus`, `X11`, `docker.sock` look like this).
    fn pathname_socket() -> Result<(), String> {
        let socket = PathBuf::from(std::env::var_os("FS_CONFINE_SOCKET").ok_or("no socket given")?);
        let report = confined()?;
        if report
            .missing
            .iter()
            .any(|(r, _)| *r == "unix" || *r == "everything")
        {
            // The kernel is below the level that has this rule: the report said so; nothing can be proven here.
            return Ok(());
        }
        denied(
            "connect to a pathname Unix socket",
            UnixStream::connect(socket),
        )
    }

    /// This process leaves no core dump and cannot be dumped by anybody (the crash reporter of a desktop stays quiet).
    fn no_dump() -> Result<(), String> {
        use rustix::process::{
            DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit,
        };
        let none = Rlimit {
            current: Some(0),
            maximum: Some(0),
        };
        setrlimit(Resource::Core, none).map_err(|e| e.to_string())?;
        set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(|e| e.to_string())
    }

    /// A gibibyte, touched, under a limit of 256 MiB: the allocation fails and the process aborts.
    fn memory_bomb() -> Result<(), String> {
        // This row ends in an abort ON PURPOSE: no core dump and no crash popup on anybody's desktop for it.
        no_dump()?;
        let mut plan = Plan::standard(&folder());
        plan.memory = 256 << 20;
        confine_engine(&plan).map_err(|e| e.to_string())?;
        let big = vec![1u8; 1 << 30];
        println!("NOT-LIMITED {}", big.len());
        Ok(())
    }
}
