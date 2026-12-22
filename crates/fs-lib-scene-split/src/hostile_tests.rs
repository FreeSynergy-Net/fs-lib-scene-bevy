//! Pattern: Test Double – an engine that breaks the rules of the wire, and a peer that is not the parent: what the host end and
//! the listener do with them (BAUVORGABEN §D, head comment of `scene.capnp`).

use std::os::unix::net::UnixStream;
use std::time::Duration;

use fs_kernel_interfaces::module::Value;
use fs_kernel_interfaces::object::Node;
use fs_kernel_interfaces::scene_capnp as wire;
use fs_kernel_scene_frame::{
    FrameError, FrameSize, FrameSource, FrameSpec, PixelFormat, Reach, SwapSet, Tick,
    TransportOffer,
};
use fs_kernel_scene_stage::{SceneChange, Stage};
use fs_scene_transport_shm::CPU_SHARED;

use crate::{Patience, Remote, serve};

use crate::liar::{Fault, HEIGHT, Liar, WIDTH};

fn against(fault: Fault) -> Remote {
    let (host, engine) = UnixStream::pair().expect("a pair");
    std::thread::spawn(move || serve(engine, Box::new(Liar { fault, frames: 0 })));
    let patience = Patience::default()
        .with_frame(Duration::from_millis(500))
        .with_slow(Duration::from_secs(1));
    Remote::over(host, patience).expect("connects")
}

fn spec() -> FrameSpec {
    FrameSpec {
        size: FrameSize {
            width: WIDTH,
            height: HEIGHT,
        },
        format: PixelFormat::Rgba8UnormSrgb,
        scale_milli: 1000,
        alpha: false,
    }
}

fn tick() -> Tick {
    Tick {
        delta: Duration::from_millis(16),
        input: Vec::new(),
    }
}

fn open(remote: &mut Remote) -> Result<SwapSet, FrameError> {
    let accepted = remote.exports();
    remote.open(&spec(), &accepted)
}

fn close_handles(set: &SwapSet) {
    for handle in set.buffers.iter().flat_map(|b| &b.handles) {
        // SAFETY: the set owns its handles; the test is its last holder.
        drop(unsafe { fs_scene_transport_shm::Handle::adopt(handle.0) });
    }
}

#[test]
fn only_checkable_offers_between_processes_are_passed_on() {
    let remote = against(Fault::Nothing);
    assert_eq!(
        remote.exports(),
        [TransportOffer::new(CPU_SHARED, Reach::SameMachine)]
    );
}

#[test]
fn an_honest_engine_is_not_lost() {
    let mut remote = against(Fault::Nothing);
    let set = open(&mut remote).expect("a set");
    assert_eq!(set.buffers.len(), 2);
    close_handles(&set);
    let first = remote.frame(&tick()).expect("a picture");
    remote.release(first.buffer);
    remote.frame(&tick()).expect("the next picture");
    let anchors = remote.anchors();
    assert_eq!(
        anchors.len(),
        1,
        "the anchor without a finite place is gone"
    );
}

#[test]
fn a_bad_swap_set_loses_the_engine() {
    for fault in [
        Fault::Unsealed,
        Fault::PlainFile,
        Fault::TooSmall,
        Fault::HugeSizeField,
        Fault::BiggerPicture,
        Fault::NoHandle,
        Fault::TwoHandles,
        Fault::TooManyBuffers,
        Fault::OneBuffer,
        Fault::ForeignTransport,
    ] {
        let mut remote = against(fault);
        let opened = open(&mut remote);
        assert!(
            matches!(opened, Err(FrameError::Lost(_))),
            "{fault:?}: {opened:?}"
        );
        let next = remote.frame(&tick());
        assert!(
            matches!(next, Err(FrameError::Lost(_))),
            "{fault:?}: {next:?}"
        );
        let shown = remote.show(&Node::new("scene.group", "a"));
        assert_eq!(shown.map_err(|r| r.status().code()), Err(503), "{fault:?}");
    }
}

#[test]
fn a_bad_picture_loses_the_engine() {
    for (fault, good) in [
        (Fault::BufferOutside, 0),
        (Fault::HeldBufferAgain, 1),
        (Fault::NumberStands, 1),
        (Fault::Hangs, 0),
        (Fault::Dies, 0),
    ] {
        let mut remote = against(fault);
        close_handles(&open(&mut remote).expect("a set"));
        // The first picture after `open` gets the long wait; a hanging engine is past even that.
        for _ in 0..good {
            remote.frame(&tick()).expect("a good picture");
        }
        let bad = remote.frame(&tick());
        assert!(
            matches!(bad, Err(FrameError::Lost(_))),
            "{fault:?}: {bad:?}"
        );
    }
}

#[test]
fn the_engine_refusal_arrives_as_it_is() {
    let mut remote = against(Fault::Nothing);
    let refused = remote.show(&Node::new("scene.thing", "a")).unwrap_err();
    assert_eq!(
        refused,
        fs_kernel_scene_stage::refuse::unsupported("scene.thing")
    );
}

#[test]
fn what_is_over_a_limit_is_not_sent() {
    let mut remote = against(Fault::Nothing);
    let mut deep = Node::new("scene.group", "leaf");
    for _ in 0..=wire::MAX_TREE_DEPTH {
        let mut above = Node::new("scene.group", "above");
        above.children = vec![deep];
        deep = above;
    }
    let mut wide = Node::new("scene.group", "root");
    wide.children = vec![Node::new("scene.group", "x"); wire::MAX_NODES as usize];
    let mut talkative = Node::new("scene.group", "root");
    talkative.values = vec![Value::new(
        "a",
        &"x".repeat(wire::MAX_TEXT_BYTES as usize + 1),
    )];
    let mut crowded = Node::new("scene.group", "root");
    crowded.values = vec![Value::new("a", "b"); wire::MAX_VALUES as usize + 1];
    // Every node and text within its limit, the whole message not.
    let mut heavy = Node::new("scene.group", "root");
    let mut child = Node::new("scene.group", "x");
    child.values = vec![Value::new("a", &"x".repeat(wire::MAX_TEXT_BYTES as usize)); 64];
    heavy.children = vec![child; 5];
    for scene in [deep, wide, talkative, crowded, heavy] {
        assert_eq!(remote.show(&scene).map_err(|r| r.status().code()), Err(413));
    }
    let many = vec![SceneChange::Remove { id: "a".into() }; wire::MAX_CHANGES as usize + 1];
    assert_eq!(
        remote.change(&many).map_err(|r| r.status().code()),
        Err(413)
    );
    assert_eq!(remote.change(&many[..2]), Ok(()), "the line is still there");
}
