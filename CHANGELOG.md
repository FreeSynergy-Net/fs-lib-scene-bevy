# Changelog

Versions follow ADR 0064 (0.N.x: appending = x, a break = N). No tag is set by the work branch.

## 0.1.0 (unreleased)

- The frame of the wrapper: crate `fs-lib-scene-bevy`, `bevy =0.20.1` with an explicit feature list, the wrapper gates, the register `umgehungen.toml`.
- `BevyEngine`: the frame source of the contract `scene-frame` with the exporting half of the transport `cpu-shared` (shared memory on Linux and Windows). No scene input yet.
- Auf Deutsch: Das Gerüst des wrapper: crate `fs-lib-scene-bevy`, `bevy =0.20.1` mit fester Feature-Liste, die gates, das Register `umgehungen.toml`.
- Auf Deutsch: `BevyEngine` liefert Bilder nach dem Vertrag `scene-frame`, Übergabe `cpu-shared` (gemeinsamer Speicher unter Linux und Windows). Noch keine Szene als Eingabe.
