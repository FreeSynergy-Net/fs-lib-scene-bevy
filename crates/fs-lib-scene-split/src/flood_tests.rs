//! Pattern: Test Double – an engine that sends and sends: the host must give it up before its own memory fills.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use capnp_rpc::rpc_capnp;

use crate::{Patience, Remote};

/// How long the host would listen if nothing else stopped it.
const WAIT: Duration = Duration::from_secs(8);
/// What the peak of this process may grow by while one flooder is taken on.
const BOUND_KB: u64 = 200 * 1024;

fn peak_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("a status");
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .expect("a peak")
}

/// A `Bootstrap` question nobody asked for.
fn unasked(id: u32, into: &mut Vec<u8>) {
    let mut message = capnp::message::Builder::new_default();
    message
        .init_root::<rpc_capnp::message::Builder<'_>>()
        .init_bootstrap()
        .set_question_id(id);
    capnp::serialize::write_message(into, &message).expect("into memory");
}

/// Unasked questions, as fast as the socket takes them.
fn flood(mut engine: UnixStream) {
    let mut id: u32 = 1;
    loop {
        let mut bytes = Vec::new();
        for _ in 0..10_000 {
            unasked(id, &mut bytes);
            id = id.wrapping_add(1);
        }
        if engine.write_all(&bytes).is_err() {
            return;
        }
    }
}

fn is_given_up(reads: bool) {
    let (host, engine) = UnixStream::pair().expect("a pair");
    if reads {
        let mut answers = engine.try_clone().expect("a second end");
        std::thread::spawn(move || {
            let mut bytes = vec![0; 1 << 20];
            while answers.read(&mut bytes).is_ok_and(|n| n > 0) {}
        });
    }
    std::thread::spawn(move || flood(engine));
    let before = peak_kb();
    let start = Instant::now();
    let refused = Remote::over(host, Patience::default().with_slow(WAIT))
        .map(drop)
        .expect_err("a flooder is no engine");
    let grown = peak_kb() - before;
    assert!(
        grown < BOUND_KB,
        "reads={reads}: the host grew by {} MB",
        grown / 1024
    );
    assert!(
        start.elapsed() < WAIT / 2,
        "reads={reads}: only the clock stopped it: {refused:?}"
    );
}

#[test]
fn a_flooder_is_given_up_before_the_memory_fills() {
    is_given_up(false);
    is_given_up(true);
}

/// The host offers nothing to ask for: one question is a broken rule, it need not become a flood.
#[test]
fn one_unasked_question_ends_the_line() {
    let (host, mut engine) = UnixStream::pair().expect("a pair");
    let mut bytes = Vec::new();
    unasked(1, &mut bytes);
    engine.write_all(&bytes).expect("sent");
    let start = Instant::now();
    let refused = Remote::over(host, Patience::default().with_slow(WAIT))
        .map(drop)
        .expect_err("not an engine");
    assert!(
        start.elapsed() < WAIT / 2,
        "only the clock stopped it: {refused:?}"
    );
}
