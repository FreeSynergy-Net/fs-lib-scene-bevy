//! The floors of the confinement plan: what a plan may never allow, and the minimum a system must give.

use std::path::PathBuf;

use fs_lib_scene_split::{Plan, Refused};

/// Plans that break a floor are refused, and the minimum is kept.
pub(super) fn floors() {
    let runner = std::path::Path::new("/opt/runner");
    for bad in [
        "/",
        "relative/path",
        "/home",
        "/home/x/.cache",
        "/root",
        "/run/user/1000",
        "/var/home/x",
        "/tmp",
        "/var/tmp/x",
        "/run",
        "/var",
        "/proc",
        "/proc/1/mem",
    ] {
        let mut plan = Plan::standard(runner);
        plan.read.push(bad.into());
        assert_eq!(plan.check(), Err(Refused::Floor(bad.into())), "{bad}");
    }
    let mut plan = Plan::standard(runner);
    plan.read.push("/proc/self/maps".into());
    assert_eq!(plan.check(), Ok(()));
    // The own folder inside a private root is left out and said, never read.
    let inside = Plan::standard(std::path::Path::new("/home/someone/bin"));
    assert!(!inside.read.iter().any(|p| p.starts_with("/home")));
    assert_eq!(inside.left_out, [PathBuf::from("/home/someone/bin")]);
    // The text of a path is not the file: `..` is refused, and a link that leads into a private root is refused after resolving.
    for dots in ["/opt/../home", "/usr/./lib", "/usr/lib/.."] {
        let mut plan = Plan::standard(runner);
        plan.read.push(dots.into());
        assert_eq!(plan.check(), Err(Refused::Floor(dots.into())), "{dots}");
    }
    let link = std::env::temp_dir().join(format!("fs-confine-link-{}", std::process::id()));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink("/home", &link).expect("a link");
    let mut plan = Plan::standard(runner);
    plan.read.push(link.clone());
    let resolved = plan.resolved();
    let _ = std::fs::remove_file(&link);
    assert_eq!(resolved, Err(Refused::Floor(link)));
    // A path that does not exist here is left out and said, not an error.
    let mut plan = Plan::standard(runner);
    plan.read.push("/usr/definitely-not-here".into());
    let (_, _, gone) = plan.resolved().expect("resolves");
    assert!(gone.contains(&PathBuf::from("/usr/definitely-not-here")));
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
