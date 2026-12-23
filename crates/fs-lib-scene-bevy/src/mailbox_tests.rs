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
    assert_eq!(ask_when_free(&mut mail), 7);
}

#[test]
fn the_next_ask_is_refused_at_once_while_the_stuck_job_still_runs() {
    let (go, wait) = mpsc::channel::<()>();
    let mut mail = Mailbox::start(|| ()).expect("starts");
    let late = mail.ask(Some(Duration::from_millis(10)), move |()| wait.recv());
    assert_eq!(late, Err(FrameError::Lost("gpu timeout".into())));
    // No limit given: before, this waited behind the stuck job for ever.
    let busy = FrameError::Lost("the engine is still busy".into());
    assert_eq!(mail.ask(None, |()| 1), Err(busy.clone()));
    assert_eq!(mail.ask(Some(Duration::from_secs(5)), |()| 1), Err(busy));
    go.send(()).expect("the job still waits");
    assert_eq!(ask_when_free(&mut mail), 7);
}

#[test]
fn a_stuck_job_that_panics_frees_the_door() {
    let mut mail = Mailbox::start(|| ()).expect("starts");
    let late = mail.ask(Some(Duration::from_millis(10)), |()| {
        std::thread::sleep(Duration::from_millis(100));
        panic!("the engine failed (test)");
    });
    assert_eq!(late, Err(FrameError::Lost("gpu timeout".into())));
    // The thread is gone: the answer is the loss of the thread, never a hang and never "busy" for ever.
    let mut last = Err(FrameError::Lost(String::new()));
    for _ in 0..200 {
        last = mail.ask(None, |()| 7);
        if last != Err(FrameError::Lost("the engine is still busy".into())) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(
        last,
        Err(FrameError::Lost("the engine thread ended".into()))
    );
}

/// Asks until the door is free again (the job that timed out has ended), at most five seconds.
fn ask_when_free(mail: &mut Mailbox<()>) -> i32 {
    for _ in 0..200 {
        if let Ok(value) = mail.ask(None, |()| 7) {
            return value;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("the door never became free");
}

#[test]
fn a_value_that_cannot_be_built_is_a_loss() {
    let built = Mailbox::<()>::start(|| panic!("no graphics device (test)"));
    assert!(matches!(built, Err(FrameError::Lost(_))));
}
