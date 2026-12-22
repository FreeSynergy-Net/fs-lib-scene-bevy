# Changelog

Versions follow ADR 0064 (0.N.x: appending = x, a break = N). No tag is set by the work branch.

## 0.1.1 (unreleased)

- Linux confinement of the engine process (Landlock through the maintainers' `landlock` crate, no unsafe of ours): after the line to the host is accepted and BEFORE the engine starts, the runner can read only a plan (system libraries, graphics drivers, its own folder, `/proc/self`), use the listed device nodes, write no file, open no TCP connection (kernel level 4+), signal nothing outside itself (level 6+), reads nothing under `/home`, `/root`, `/run/user`, `/var/home`, `/tmp`, `/var/tmp` (floors in code, not from the environment; the own folder is left out and said when it lies there), `/proc` only as `/proc/self`, connects to no pathname Unix socket (level 9+) and sends no UDP (level 10+), and holds at most 6 GiB of data memory (`RLIMIT_DATA`, a floor of 16 GiB no plan may pass). The wait for the host is synchronous with no helper thread, and the confinement is refused unless the process runs exactly ONE thread (it binds only the calling thread and those made later). A rule the kernel lacks is left out and SAID in the start report, together with what Landlock never covers (raw sockets, new sockets); a plan may ask for a minimum level and the start is refused below it. Windows: job object and named-pipe line still open (CHECKLIST).

Additive: a new crate and a new program; no existing public item changes. Working version, only lightly tested, may change.

- Split mode, after the security review: the host takes only answers from the engine and at most a fixed number of bytes per call, limits the text of an engine error, and `Control.version.protocol` states the RPC level only, no longer one of the scene wire. Shared blocks are copied out (`fs-scene-transport-shm` 0.2.0). Written with AI help (Claude Sonnet 5.5, worker).
- Split mode: crate `fs-lib-scene-split` (the proxy that is `FrameSource` and `Stage` over a private Unix socket, the engine end, the way `process` of the link plan) and the program `fs-service-scene-runner`. Linux only; elsewhere starting is refused as unsupported. Written with AI help (Claude Sonnet 5.5, worker).
- Program `fs-service-scene-runner` (final name; the crate-names keyword `fs-service-`): the engine in its own process. It closes every handle beyond the three standard ones at its very start (the one `unsafe` call of the program, before it opens anything) and refuses to run if one stays open.
- The host starts the engine with a cleared environment and a short allow-list of names (`Seal`, data; loader and driver path variables such as `LD_*`, `VK_*_PATH`, `VK_DRIVER_FILES`, `LIBGL_DRIVERS_PATH`, `GLIBC_TUNABLES` never pass) and the engine's stderr is dropped. Names only, no patterns.
- Model gate `ModelLimits` (data with floors: file, JSON part, nodes, vertices, bytes READ as the decoder keeps them (every number a 32-bit float, every accessor reference counted, one read per animation channel, sparse accessors as what they become, triangle lists without normals as rebuilt), meshes, primitives, materials, textures, pixels counted per TEXTURE from the picture headers (a JPEG walked the way the decoder walks it), required extensions); only PNG and JPEG pictures; `KHR_texture_basisu`, `EXT_texture_webp` and `EXT_texture_avif` refused even when only used; every buffer, buffer view and accessor must lie inside the binary part: a model is checked before the decoder sees it; a buffer or image that names a `uri` (path, `../`, `file:`, `data:`, address, other source) is refused; `BevyEngine::with_models_limited`.
- The memory entry of a model has a random 128-bit name and is removed when the model is decoded or its node is gone.

## 0.1.0

First release of the wrapper. Working version, only lightly tested, may change. A model file is decoded inside the program (no own process yet) and the decoder has no limits on vertices or texture sizes yet: a crafted file can use up the memory or end the program. Use only model files you chose yourself. Written with AI help (Claude Sonnet 5.5, worker).

- `scene.model`: a node kind that shows a 3D model from glTF binary bytes (`.glb`). The bytes come through the port `Models` (`BevyEngine::with_models`); Bevy decodes them from memory (an in-memory asset source; the engine opens no file itself, and `uri` references inside a model are not checked yet), with a floor of 64 MiB per model. Bevy features `bevy_gltf`, `jpeg` and `reflect_auto_register` (without the last one the glTF spawner panics on an unregistered `Transform`).
- A model that is decoded in the background gets its room (the union of its meshes) so the engine's own camera frames it and a press can hit it.
- The engine's cameras are exposed for indoors (`Exposure::INDOOR`): light is given in lux, and Bevy's default exposure (a sunny day) made a lit room look nearly black.
- Pins: the released scene contracts `fs-kernel-scene-frame`, `fs-kernel-scene-stage` and `fs-interfaces` 0.7.18 and `fs-scene-transport-shm` 0.2.1, all from the registry `freesynergy`; no git or path dependency is left. Adapted to `Refusal` (`refuse::unavailable`) and to the read-only `View` of the shared block.
- Tests: a hand-built glTF quad through port, decoder, engine and fake sink; a model file named by `FS_SCENE_MODEL_FILE` (skipped when unset, never kept in the repository).
- Not here yet: the `Models` port inside the contract, limits of a model as data (vertices, textures), animation clips, shapes, generated things, physics; the split-mode security review of the decoder (a model file is untrusted input: until then use it only with files the person chose).

- `BevyEngine` is also the `Stage` of the contract `scene-stage`: groups, markers, cameras and lights from a scene tree, changes, anchors for labels drawn by the host, picking. Node kinds and fields are objects in registries; anything else is refused. Written with AI help (Claude Sonnet 5.5, worker).
- Auf Deutsch: `BevyEngine` ist auch die `Stage` des Vertrags `scene-stage`: Gruppen, Marker, Kameras und Lichter aus einem Szenenbaum, Änderungen, Ankerpunkte für Beschriftungen (die der Host zeichnet), Anklicken. Knotenarten und Felder sind Objekte in Registries; alles andere wird abgelehnt. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).

- `Waiting` is `#[non_exhaustive]`: build it from `Waiting::default()` with `with_frame` and `with_first_frame`. Written with AI help (Claude Sonnet 5.5, worker).
- Auf Deutsch: `Waiting` ist `#[non_exhaustive]`: gebaut wird es aus `Waiting::default()` mit `with_frame` und `with_first_frame`. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).
- How long `frame` waits is the caller's choice (`Waiting`, `BevyEngine::with_waiting`); the default stays 250 ms, 5 s for the first picture. Written with AI help (Claude Sonnet 5.5, worker).
- Auf Deutsch: Wie lange `frame` wartet, bestimmt der Aufrufer (`Waiting`, `BevyEngine::with_waiting`); Vorgabe bleibt 250 ms, 5 s für das erste Bild. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).
- Camera control from the raw input of a tick: `orbit` (drag turns, wheel zooms) and `none`, one object each; the engine's default camera orbits. Written with AI help (Claude Sonnet 5.5, worker).
- Auf Deutsch: Kamerasteuerung aus der rohen Eingabe: `orbit` (ziehen dreht, Rad zoomt) und `none`, je ein Objekt; die Standardkamera kreist. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).
- The frame of the wrapper: crate `fs-lib-scene-bevy`, `bevy =0.20.1` with an explicit feature list, the wrapper gates, the register `umgehungen.toml`.
- `BevyEngine`: the frame source of the contract `scene-frame` with the exporting half of the transport `cpu-shared` (shared memory on Linux and Windows). No scene input yet.
- The shared-memory block of `cpu-shared` is no longer a copy here: it is the crate `fs-scene-transport-shm`. Written with AI help (Claude Sonnet 5.5).
- Auf Deutsch: Der gemeinsame Speicher von `cpu-shared` ist keine eigene Kopie mehr, sondern die crate `fs-scene-transport-shm`. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5).
- Auf Deutsch: Das Gerüst des wrapper: crate `fs-lib-scene-bevy`, `bevy =0.20.1` mit fester Feature-Liste, die gates, das Register `umgehungen.toml`.
- Auf Deutsch: `BevyEngine` liefert Bilder nach dem Vertrag `scene-frame`, Übergabe `cpu-shared` (gemeinsamer Speicher unter Linux und Windows). Noch keine Szene als Eingabe.
