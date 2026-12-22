//! Pattern: Specification – a confined process cannot do what a taken-over decoder would try: read other files, write any file,
//! open a TCP connection, read the memory of its parent, signal it. The test starts ITSELF as the confined child (the same binary,
//! one switch), because a confinement cannot be undone inside the test process.
#![cfg(target_os = "linux")]

use std::io::ErrorKind;
use std::process::Command;

use fs_lib_scene_split::{Plan, Refused, confine_engine};

const SWITCH: &str = "FS_CONFINE_TEST_CHILD";
const THIS: &str = "a_confined_process_cannot_do_what_a_taken_over_decoder_would_try";

fn denied<T>(what: &str, got: std::io::Result<T>) -> Result<(), String> {
    match got {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(()),
        Err(e) => Err(format!(
            "{what}: refused, but as {e} and not as permission denied"
        )),
        Ok(_) => Err(format!("{what}: it worked")),
    }
}

/// What the confined child tries; the first thing that works is the failure.
fn hostile_child() -> Result<(), String> {
    let folder = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("no folder")?
        .to_path_buf();
    let report = confine_engine(&Plan::standard(&folder)).map_err(|e| e.to_string())?;
    println!("{}", report.say());
    if report.level.is_none() {
        // The kernel has no Landlock: nothing can be proven here; the report said so out loud.
        return Ok(());
    }
    let parent = std::os::unix::process::parent_id();
    denied("read /etc/passwd", std::fs::File::open("/etc/passwd"))?;
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/root".into());
    denied("read the home folder", std::fs::read_dir(home))?;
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
    if !report.missing.iter().any(|(rule, _)| *rule == "tcp") {
        denied(
            "a TCP connection",
            std::net::TcpStream::connect("127.0.0.1:9"),
        )?;
    }
    if !report.missing.iter().any(|(rule, _)| *rule == "scope") {
        let pid = i32::try_from(parent).map_err(|e| e.to_string())?;
        let signal = rustix::process::Pid::from_raw(pid).map(rustix::process::test_kill_process);
        match signal {
            Some(Err(e)) if e == rustix::io::Errno::PERM => {}
            other => {
                return Err(format!(
                    "a signal to the parent: {other:?}, not permission denied"
                ));
            }
        }
    }
    // What it MAY do still works: it reads its own folder.
    std::fs::read_dir(&folder).map_err(|e| format!("its own folder: {e}"))?;
    Ok(())
}

#[test]
fn a_confined_process_cannot_do_what_a_taken_over_decoder_would_try() {
    if std::env::var_os(SWITCH).is_some() {
        match hostile_child() {
            Ok(()) => return,
            Err(why) => {
                eprintln!("CONFINE-FAILED: {why}");
                std::process::exit(3);
            }
        }
    }
    let out = Command::new(std::env::current_exe().expect("this binary"))
        .args(["--exact", THIS, "--nocapture", "--test-threads=1"])
        .env(SWITCH, "1")
        .output()
        .expect("the child starts");
    let said = String::from_utf8_lossy(&out.stdout);
    let wrong = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "the confined child: {wrong}\n{said}");
    assert!(
        said.contains("confinement landlock") || said.contains("confinement none"),
        "no report was said: {said}"
    );
}

/// The child that allocates far over its memory limit: it must end (an abort), and the parent must survive it.
fn greedy_child() {
    let folder = std::env::current_exe()
        .expect("this binary")
        .parent()
        .expect("a folder")
        .to_path_buf();
    let mut plan = Plan::standard(&folder);
    plan.memory = 256 << 20;
    confine_engine(&plan).expect("confined");
    // A gibibyte, touched: with the limit in force the allocation fails and the process aborts.
    let big = vec![1u8; 1 << 30];
    println!("NOT-LIMITED {}", big.iter().take(10).count());
}

#[test]
fn an_allocation_over_the_memory_limit_ends_the_process_and_the_parent_survives() {
    const NAME: &str =
        "an_allocation_over_the_memory_limit_ends_the_process_and_the_parent_survives";
    if std::env::var_os("FS_CONFINE_TEST_GREEDY").is_some() {
        greedy_child();
        return;
    }
    let out = Command::new(std::env::current_exe().expect("this binary"))
        .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
        .env("FS_CONFINE_TEST_GREEDY", "1")
        .output()
        .expect("the child starts");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        !said.contains("NOT-LIMITED"),
        "the allocation over the limit worked: {said}"
    );
    assert!(
        !out.status.success(),
        "the greedy child ended in order: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_plan_that_breaks_a_floor_is_refused_and_the_minimum_is_kept() {
    let runner = std::path::Path::new("/opt/runner");
    let mut plan = Plan::standard(runner);
    plan.read.push("/".into());
    assert_eq!(plan.check(), Err(Refused::Floor("/".into())));
    let mut plan = Plan::standard(runner);
    plan.read.push("relative/path".into());
    assert!(matches!(plan.check(), Err(Refused::Floor(_))));
    let mut plan = Plan::standard(runner);
    plan.devices.push("/etc".into());
    assert!(matches!(plan.check(), Err(Refused::Floor(_))));
    let mut plan = Plan::standard(runner);
    plan.minimum = Some(200);
    assert_eq!(
        plan.minimum_met(Some(6)),
        Err(Refused::Below {
            wanted: 200,
            got: 6
        })
    );
    assert_eq!(
        plan.minimum_met(None),
        Err(Refused::Below {
            wanted: 200,
            got: 0
        })
    );
    plan.minimum = Some(4);
    assert_eq!(plan.minimum_met(Some(6)), Ok(()));
    assert_eq!(Plan::standard(runner).minimum_met(None), Ok(()));
    let mut plan = Plan::standard(runner);
    plan.memory = 0;
    assert_eq!(plan.check(), Err(Refused::Memory(0)));
    plan.memory = u64::MAX;
    assert_eq!(plan.check(), Err(Refused::Memory(u64::MAX)));
}
