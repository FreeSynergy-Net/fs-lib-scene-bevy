//! Pattern: Conformance kit (test) – the engine runs the contract's own rule set, one row per rule.
//! The engine keeps every rule of the contract `scene-frame` (needs a GPU or a software one such as llvmpipe).

use fs_kernel_scene_frame::conformance::source_rules;
use fs_kernel_scene_frame::{FrameSource, Reach, TransportOffer};
use fs_lib_scene_bevy::{BevyEngine, CPU_SHARED};

#[test]
fn bevy_engine_keeps_every_rule() {
    let accepted = [TransportOffer::new(CPU_SHARED, Reach::SameMachine)];
    let mut engine = BevyEngine::new("").expect("the engine starts");
    assert_eq!(engine.exports(), accepted);
    let mut broken = Vec::new();
    for rule in source_rules().iter() {
        if let Err(what) = rule.check(&mut engine, &accepted) {
            broken.push(format!("{}: {what}", rule.key()));
        }
    }
    assert_eq!(broken, Vec::<String>::new());
}
