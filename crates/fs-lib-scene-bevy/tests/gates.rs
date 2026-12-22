//! Pattern: Specification – each wrapper gate is one predicate over the output of `cargo tree`.
//!
//! Gate 1: only the wrapper crate names `bevy*`. Gate 2: the engine has no window and no GUI of its own.
//! Gate 3 (no toolkit word in contracts and data) is `fs-neutral-check`, switched on in `check.yml`.

use std::process::Command;

const WRAPPER: &str = "fs-lib-scene-bevy";
const FORBIDDEN: [&str; 5] = ["bevy_winit", "bevy_ui", "bevy_egui", "winit", "egui"];

/// `cargo tree` over every feature, target and dependency kind; a failed run is a failed gate.
fn tree(extra: &[&str]) -> String {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--workspace", "--all-features", "--target", "all"])
        .args(["--edges", "normal,build,dev", "--format", "{p}"])
        .args(extra)
        .output()
        .expect("cargo tree does not start");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("cargo tree output is not UTF-8")
}

/// True for a forbidden crate and for its sub-crates (`bevy_ui_render`, `egui-winit`): the name goes on with `_` or `-`.
fn is_forbidden(name: &str) -> bool {
    FORBIDDEN.iter().any(|f| {
        name.strip_prefix(f)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '-']))
    })
}

fn forbidden_in(list: &str) -> Vec<&str> {
    list.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| is_forbidden(name))
        .collect()
}

/// Reads `--prefix depth --depth 1` lines (`0<package>`, `1<dependency>`): every member that names `bevy*` itself.
fn members_naming_bevy(list: &str) -> Vec<&str> {
    let mut member = "";
    let mut found = Vec::new();
    for line in list.lines() {
        let name = |rest: &'static str| line.strip_prefix(rest)?.split_whitespace().next();
        if let Some(root) = name("0") {
            member = root;
        } else if name("1").is_some_and(|dep| dep.starts_with("bevy")) && !found.contains(&member) {
            found.push(member);
        }
    }
    found
}

#[test]
fn only_the_wrapper_names_bevy() {
    let list = tree(&["--depth", "1", "--prefix", "depth"]);
    assert_eq!(members_naming_bevy(&list), [WRAPPER]);
}

#[test]
fn no_window_and_no_gui_from_the_engine() {
    let list = tree(&["--prefix", "none"]);
    assert!(
        list.lines().any(|line| line.starts_with("bevy v")),
        "the tree does not contain bevy: the gate did not look at the engine"
    );
    assert_eq!(forbidden_in(&list), Vec::<&str>::new());
}

#[test]
fn the_gates_can_fail() {
    let list = "bevy v0.20.1\nbevy_ui_render v0.20.1\nbevy_winit v0.20.1\nbevy_uix v1.0.0\nwinit v0.30.0\negui-wgpu v0.30.0\negui-winit v0.30.0\nwinitx v1.0.0\n";
    assert_eq!(
        forbidden_in(list),
        [
            "bevy_ui_render",
            "bevy_winit",
            "winit",
            "egui-wgpu",
            "egui-winit"
        ]
    );
    let list = "0fs-lib-scene-bevy v0.1.0\n1bevy v0.20.1\n0other v0.1.0\n1bevy_ecs v0.20.1\n";
    assert_eq!(members_naming_bevy(list), [WRAPPER, "other"]);
}
