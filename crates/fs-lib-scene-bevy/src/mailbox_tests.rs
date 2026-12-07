//! Pattern: Specification – the waiting rules of the engine's door, checked without an engine.

use std::sync::mpsc;
use std::time::Duration;

use fs_kernel_scene_frame::FrameError;

use crate::mailbox::Mailbox;

#[test]
fn a_job_that_takes_too_long_is_a_loss_and_not_a_hang() {
    let (go, wait) = mpsc::channel::<()>();
    let mut mail = Mailbox::start(|| ()).expect("starts");
    let late = mail.ask(Some(Duration::from_millis(10)), move |()| wait.recv());
    assert_eq!(late, Err(FrameError::Lost("gpu timeout".into())));
    go.send(()).expect("the job still waits");
    assert_eq!(mail.ask(None, |()| 7), Ok(7));
}

#[test]
fn a_value_that_cannot_be_built_is_a_loss() {
    let built = Mailbox::<()>::start(|| panic!("no graphics device (test)"));
    assert!(matches!(built, Err(FrameError::Lost(_))));
}
