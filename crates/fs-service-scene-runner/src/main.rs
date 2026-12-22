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
        // Nothing but the three standard handles may be open when anything else starts: whatever the host (or the test harness around
        // it) left open is closed first, and if one is still there afterwards this does not run.
        close_inherited_handles()?;
        let held = fs_lib_scene_split::inherited_handles()?;
        if !held.is_empty() {
            return Err(format!("{} handles could not be closed", held.len()).into());
        }
        let stream = fs_lib_scene_split::accept_host(&PathBuf::from(socket), CONNECT_LIMIT)?;
        let engine = fs_lib_scene_bevy::BevyEngine::new(&graphics.to_string_lossy())?;
        fs_lib_scene_split::serve(stream, Box::new(engine))?;
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("fs-service-scene-runner: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Close every handle but the three standard ones.
///
/// The ONE place of this program that needs `unsafe`: closing a descriptor by number. It runs first, in the only thread there is,
/// before this program has opened anything of its own, so every number it finds is one the starter left open and nobody else owns.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn close_inherited_handles() -> std::io::Result<()> {
    let found = fs_lib_scene_split::inherited_handles()?;
    for number in found {
        if let Ok(raw) = i32::try_from(number) {
            // SAFETY: single-threaded start; the descriptor was inherited, this program holds no wrapper of it; closing a
            // number that is no longer open only returns an error.
            unsafe { rustix::io::close(raw) };
        }
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("fs-service-scene-runner: unsupported: the split mode needs Linux");
    std::process::ExitCode::from(2)
}
