# Open work – fs-lib-scene-bevy

Open items for this repo. Done = tick the line in the same commit that does the work.

- [ ] 21.12. A stuck engine blocks the next open forever · After a timeout, the next open waits unbounded behind a job that may never end; propose refusing at once while the engine is still busy
- [ ] 21.12. Bevy S2–S6 r2 branches blocked by a Windows GPU timeout test; rebase components first (started)
- [ ] 21.12. Bevy scene switch to registry versions · Bevy slices S2 to S6 move from git revisions to version and registry once shm is in the registry; components scene block and input slices wait too; Windows gpu-timeout test blocks round r2
- [ ] 21.12. Cargo.lock committed for a library · The repo commits its lock file, which conflicts with the library rule; the two rules need settling in workflow maintenance (decision needed)
- [ ] 21.12. Conformance test file lacks the pattern line · The conformance test file has no pattern line
- [ ] 21.12. Control dispatcher copied and protocol version misused · The control dispatcher is copied from the rpc crate, and the scene wire level is put into the rpc protocol field; export it from the rpc crate or record the decision
- [ ] 21.12. Default camera orbits · Accepted: a camera node without a control setting stays with no control; verify when the tree is read
- [ ] 21.12. Engine does not implement the scene stage · The engine does not yet implement the stage contract; add the dependency and the implementation
- [ ] 21.12. Engine draws an empty world until the tree stage exists · The public engine draws an empty world with a fixed default camera; the test cube is test-only content; bounding framing waits for the tree
- [ ] 21.12. Engine exception text unbounded · An engine exception text over the size limit is not cut to a fixed text
- [ ] 21.12. Engine way for the scene part · the scene part is an engine way registered later by the scene component; the starter must not refuse a plan that names it
- [ ] 21.12. Forbidden-name gate misses bare names · The gate matches only prefixed engine names; add the bare winit and egui names
- [ ] 21.12. Later 3D steps and figure packages · steps S7 to S14 and the figure packages F0 to F7 come after the first picture; not in the current order
- [ ] 21.12. Not covered by the split security review · Branch CI, runner tests, codec limits and Windows and macOS were not checked
- [ ] 21.12. Orbit camera and input are not yet wired to the scene camera from the tree (step S8)
- [ ] 21.12. Premultiplied alpha path untested · The alpha import path has no test
- [ ] 21.12. Repo name versus design name · The repo is named fs-lib-scene-bevy; the design and checklist still say fs-scene-bevy (decision needed)
- [ ] 21.12. Runner hardening cards · Clear the environment with an allow-list, close inherited handles, limit error output, never call the remote on the UI thread, give the parent-process mutant test a timeout, test the signal table overflow
- [ ] 21.12. S2 repo for the Bevy adapter: pin Bevy 0.20.1, feature list, three gates (only this crate names bevy; no bevy_winit, ui or egui; contracts without toolkit words) (started)
- [ ] 21.12. S3 review items: receiver only reads and seals; ticket document says what the importer checks; a hanging engine blocks the next open; winit and egui in the cargo-tree gate; pattern line in conformance tests
- [ ] 21.12. Untested security checks in the split mode · Mutants survive for the peer process check, control-message truncation and the runtime folder privacy; add tests
- [ ] 21.12. Upstream watch entry and catalog entry for the engine · Not done for the engine
- [ ] 21.12. Waiting state set by host from a setting · blocked: no host; needs S8 and S7
- [ ] 21.12. Windows picture tests need a graphics device · Unknown whether the Windows runner can run the picture and conformance tests at all
- [ ] 21.12. Figures step F4: Bevy engine feature for symbios figures, taken from the probe
- [ ] 21.12. Bevy frame source and shared-memory transport · the export half of the shared-memory transport and the frame source built from the probe; picture through a fake sink
- [ ] 21.12. Hostile engine floods host memory · the host reader has no byte budget; an unsolicited flood raised memory by 1 GB in 8 s; add a budget reset per write and the flood probe as a test; file an upstream flow-control request
- [ ] 21.12. S3 review and licence · contains unsafe shared memory so it needs a security review; MIT-0 licence for the pin; git revision on the landed S1 (started)
- [ ] 21.12. S7 split (security module) · proxy and runner over a shared-memory socket; needs an interfaces release containing scene.capnp, drop the patch, final review (started)
- [ ] 21.12. Zero-copy path · waits for a report to the Blinc project
