//! Pattern: Test Double – an engine that sends and sends: the host must give it up before its own memory fills.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use capnp_rpc::rpc_capnp::{self, return_};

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

/// A kind of `Return` that carries neither results nor an exception.
type Kind = fn(return_::Builder<'_>);

/// A `Return` of `kind` for the host's first call (question 1; question 0 is its `Bootstrap`), while that call is in flight.
fn returned(kind: Kind, into: &mut Vec<u8>) {
    let mut message = capnp::message::Builder::new_default();
    let mut answer = message
        .init_root::<rpc_capnp::message::Builder<'_>>()
        .init_return();
    answer.set_answer_id(1);
    kind(answer);
    capnp::serialize::write_message(into, &message).expect("into memory");
}

/// Unasked questions.
fn questions(id: u32, into: &mut Vec<u8>) {
    unasked(id, into);
}

/// The same non-answer again and again: the RPC library would send each one back whole.
fn cancellations(_: u32, into: &mut Vec<u8>) {
    returned(|mut answer| answer.set_canceled(()), into);
}

/// `message`s, as fast as the socket takes them.
fn flood(mut engine: UnixStream, message: fn(u32, &mut Vec<u8>)) {
    let mut id: u32 = 1;
    loop {
        let mut bytes = Vec::new();
        for _ in 0..10_000 {
            message(id, &mut bytes);
            id = id.wrapping_add(1);
        }
        if engine.write_all(&bytes).is_err() {
            return;
        }
    }
}

fn is_given_up(message: fn(u32, &mut Vec<u8>), reads: bool) {
    let (host, engine) = UnixStream::pair().expect("a pair");
    if reads {
        let mut answers = engine.try_clone().expect("a second end");
        std::thread::spawn(move || {
            let mut bytes = vec![0; 1 << 20];
            while answers.read(&mut bytes).is_ok_and(|n| n > 0) {}
        });
    }
    std::thread::spawn(move || flood(engine, message));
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
    for message in [questions, cancellations] {
        is_given_up(message, false);
        is_given_up(message, true);
    }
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

#[test]
fn a_return_without_results_or_exception_ends_the_line() {
    let kinds: [(&str, Kind); 4] = [
        ("canceled", |mut answer| answer.set_canceled(())),
        ("resultsSentElsewhere", |mut answer| {
            answer.set_results_sent_elsewhere(());
        }),
        ("takeFromOtherQuestion", |mut answer| {
            answer.set_take_from_other_question(0);
        }),
        ("acceptFromThirdParty", |answer| {
            answer.init_accept_from_third_party();
        }),
    ];
    let taken: Vec<_> = kinds
        .into_iter()
        .filter_map(|(name, kind)| {
            let (host, mut engine) = UnixStream::pair().expect("a pair");
            let mut bytes = Vec::new();
            returned(kind, &mut bytes);
            engine.write_all(&bytes).expect("sent");
            let patience = Patience::default().with_slow(Duration::from_secs(1));
            let refused = Remote::over(host, patience)
                .map(drop)
                .expect_err("not an engine");
            (!refused.detail().contains("is no answer"))
                .then_some((name, refused.detail().to_owned()))
        })
        .collect();
    assert!(taken.is_empty(), "not refused by the gate: {taken:#?}");
}
