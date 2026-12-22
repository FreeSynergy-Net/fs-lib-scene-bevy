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
        // Nothing but the three standard handles came with the start: the host closes the rest, or this does not run.
        let held = fs_lib_scene_split::inherited_handles()?;
        if !held.is_empty() {
            return Err(format!("{} handles were inherited from the host", held.len()).into());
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

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("fs-service-scene-runner: unsupported: the split mode needs Linux");
    std::process::ExitCode::from(2)
}
