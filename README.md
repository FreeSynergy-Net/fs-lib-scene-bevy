# FreeSynergy scene engine — 3D behind our own door

**A building block that lets FreeSynergy programs draw 3D with the Bevy engine without knowing Bevy.**

This library is the only place in FreeSynergy that names [Bevy](https://bevyengine.org). Everything else talks to our own scene contracts, so a new Bevy release is handled here and nowhere else. Bevy is used unchanged: no fork, no patch.

## What it can do today

It draws a 3D picture with Bevy without opening a window and hands the finished picture to the program that shows it, through shared memory (Linux and Windows). It shows objects as simple standing markers, with cameras and lights, says where the program should write their names, and reports which one was clicked. It does not draw 3D models, shapes or physics yet; a scene that asks for them is refused.

On Linux the engine can also run as a program of its own, started by the program that shows the picture. If it ends or misbehaves, that program is told so and keeps running. On other systems this is refused; the engine is then built into the program. The separate engine is not sandboxed: it runs as the same user.

## What it will not do

No menus, no text, no window of its own (the GUI draws those), no game rules, no storage.

## For developers

- `BevyEngine` is the `Stage` of the contract `scene-stage` (node kinds and fields are objects in registries) and the `FrameSource` of the contract `scene-frame` (fs-kernel-interfaces): Bevy on its own thread, `frame()` bounded by 250 ms (5 s for the first after `open`). Transports are objects in a registry; today only `cpu-shared` (its ticket and shared block are the crate `fs-scene-transport-shm`, used by both halves).
- Tests need a graphics device or a software one (lavapipe). `FS_SCENE_PICTURE=<path>` keeps the proof picture as PNG.
- Workspace crates: `fs-lib-scene-bevy` (the engine), `fs-lib-scene-split` (the scene contracts over a socket, wire `scene.capnp`, no Bevy), `fs-service-scene-runner` (the engine as a process). Engine: `bevy =0.20.1`, default features off; the list is in `Cargo.toml`.
- Gates: only this crate names `bevy*`, and `cargo tree` has no `bevy_winit`, `bevy_ui`, `bevy_egui` (both in `crates/fs-lib-scene-bevy/tests/gates.rs`); no toolkit word in contracts and data (`neutral: block` in `.github/workflows/check.yml`). Licences and sources are checked by cargo-deny in the same workflow.
- `Cargo.lock` is committed. Bevy is followed release by release.
- Workarounds for upstream bugs are listed in `umgehungen.toml`.

## Part of FreeSynergy

FreeSynergy is a family of programs that are free for everyone, forever, and that keep your data yours. Documentation and manifesto: [fs-documentation](https://github.com/FreeSynergy-Net/fs-documentation).

This repository is written with the help of AI (Claude by Anthropic).

Licence: MIT OR Apache-2.0.
