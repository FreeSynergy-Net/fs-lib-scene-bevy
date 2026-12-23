//! Pattern: Specification - where there is no split mode (not Linux) it is refused out loud: no child, nothing parsed, and the
//! confinement says "none" truthfully (A4 W3, A1 22.12.2026). This file is compiled out on Linux (where `tests/confine.rs` runs).
#![allow(missing_docs)]
#![cfg(not(target_os = "linux"))]

use std::path::Path;

use fs_kernel_interfaces::object::Keyed;
use fs_lib_scene_split::{Plan, Remote, confine_engine};

#[test]
fn split_start_is_refused_as_unsupported_and_starts_nothing() {
    let Err(refused) = Remote::start(Path::new("no-such-runner"), "any") else {
        panic!("a split start must be refused here");
    };
    assert_eq!(refused.kind().key(), "unsupported");
}

#[test]
fn the_confinement_says_none_and_confines_nothing() {
    let plan = Plan {
        read: Vec::new(),
        devices: Vec::new(),
        minimum: None,
        left_out: Vec::new(),
        memory: 1 << 30,
    };
    let report = confine_engine(&plan).expect("a plan without paths is allowed");
    assert_eq!(report.level, None);
    assert_eq!(report.enforced, Vec::<String>::new());
    assert_ne!(report.missing, Vec::<(&str, &str)>::new());
}
