//! Pattern: Adapter – the engine in its own process: `BevyEngine` served over the socket to the host that started this program.
//!
//! `fs-service-scene-runner --socket <absolute path> --graphics <backend>`. It accepts one connection, from its parent process only,
//! and ends when that connection closes. It gets no `Dispatch` and no store: it only draws what it is sent.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Duration;

    /// The host connects right after it started this program.
    const CONNECT_LIMIT: Duration = Duration::from_secs(30);

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [socket_flag, socket, graphics_flag, graphics] = args.as_slice() else {
        eprintln!("usage: fs-service-scene-runner --socket <path> --graphics <backend>");
        return ExitCode::from(2);
    };
    if socket_flag != "--socket" || graphics_flag != "--graphics" {
        eprintln!("usage: fs-service-scene-runner --socket <path> --graphics <backend>");
        return ExitCode::from(2);
    }
    let run = || -> Result<(), Box<dyn std::error::Error>> {
        // Nothing but the three standard handles may be open when anything else starts. The host starts this program with
        // close-on-exec handles (the first line); whatever a host or a test harness left open anyway is closed here, and if one
        // stays open this does not run.
        let closed = fs_lib_scene_split::close_inherited(close_handle)?;
        if closed > 0 {
            // Said out loud: a host that leaks handles must not be invisible.
            eprintln!("fs-service-scene-runner: closed {closed} handles the starter left open");
        }
        // No core dump and nobody may attach: set BEFORE the first byte of the host is read (the handle list above needed `/proc/self/fd`).
        no_dump()?;
        let stream = fs_lib_scene_split::accept_host(&PathBuf::from(socket), CONNECT_LIMIT)?;
        // Nothing the host sends is parsed before this is in force: the order is handles closed, line accepted, confinement, engine.
        let folder = std::env::current_exe()?
            .parent()
            .map(std::path::Path::to_path_buf)
            .ok_or("the runner has no folder")?;
        let confined =
            fs_lib_scene_split::confine_engine(&fs_lib_scene_split::Plan::standard(&folder))?;
        eprintln!("fs-service-scene-runner: {}", confined.say());
        let engine = fs_lib_scene_bevy::BevyEngine::new(&graphics.to_string_lossy())?;
        fs_lib_scene_split::serve(stream, Box::new(engine))?;
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            // The text may come from the engine or a model: one bounded line, no control characters.
            eprintln!(
                "fs-service-scene-runner: {}",
                fs_lib_scene_split::log_line(&why.to_string())
            );
            ExitCode::FAILURE
        }
    }
}

/// This process leaves no core dump (its memory holds the model files and the host's pictures) and cannot be attached to by another
/// process of the same user.
#[cfg(target_os = "linux")]
fn no_dump() -> std::io::Result<()> {
    use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};
    let none = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    setrlimit(Resource::Core, none)?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    Ok(())
}

/// Close one inherited handle by its number.
///
/// The ONE place of this program that needs `unsafe`. It is called first, in the only thread there is, before this program has
/// opened anything of its own, and only with numbers read from the list of what is open and above 2.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn close_handle(number: u32) {
    if let Ok(raw) = i32::try_from(number) {
        // SAFETY: single-threaded start; the handle was inherited and this program holds no wrapper of it; closing a number that
        // is no longer open only returns an error.
        unsafe { rustix::io::close(raw) };
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("fs-service-scene-runner: unsupported: the split mode needs Linux");
    std::process::ExitCode::from(2)
}
