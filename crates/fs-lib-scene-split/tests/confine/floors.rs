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
    devices(runner);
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

/// Devices are an allow-list with a deny floor, and a resolved device is still a character device or a folder.
fn devices(runner: &std::path::Path) {
    // Devices are an allow-list with a deny floor (A4 D1, A3).
    for bad in [
        "/etc",
        "/dev",
        "/dev/shm",
        "/dev/shm/x",
        "/dev/mqueue",
        "/dev/hugepages",
        "/dev/mem",
        "/dev/kmem",
        "/dev/port",
        "/dev/uinput",
        "/dev/input/event0",
        "/dev/tty0",
        "/dev/pts/0",
        "/dev/sda",
        "/dev/random",
        "/dev/nullb0",
        "/dev/nvidiafoo",
        "/dev/driver",
        "/dev/dri/../mem",
    ] {
        let mut plan = Plan::standard(runner);
        plan.devices.push(bad.into());
        assert_eq!(plan.check(), Err(Refused::Floor(bad.into())), "{bad}");
    }
    for good in [
        "/dev/dri/renderD128",
        "/dev/nvidia0",
        "/dev/nvidiactl",
        "/dev/nvidia-uvm",
    ] {
        let mut plan = Plan::standard(runner);
        plan.devices.push(good.into());
        assert_eq!(plan.check(), Ok(()), "{good}");
    }
    // After resolving a device is still a character device or a folder: /dev/null is one.
    let (_, devices, _) = Plan::standard(runner).resolved().expect("resolves");
    assert!(devices.contains(&PathBuf::from("/dev/null")));
}

/// D2: the report says what a device may be used for, and that is all (least rights, a floor in code).
pub(super) fn least_device_rights(report: &fs_lib_scene_split::Report) -> Result<(), String> {
    if report
        .enforced
        .iter()
        .any(|rule| rule.contains("devices read, write and ioctl only"))
    {
        Ok(())
    } else {
        Err(format!(
            "the report does not say the least device rights: {report:?}"
        ))
    }
}
