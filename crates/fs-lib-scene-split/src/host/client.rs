//! Pattern: Remote Proxy – one connection to one engine process; every answer is checked before the host sees it.
//!
//! Any broken rule, timeout or RPC exception makes the connection unusable (`Err`); the caller then drops it.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::future::Future;
use std::io;
use std::os::unix::net::UnixStream;
use std::pin::pin;
use std::rc::Rc;
use std::time::Duration;

use async_io::Timer;
use capnp_rpc::{RpcSystem, rpc_twoparty_capnp::Side};
use fs_kernel_interfaces::common_capnp::control;
use fs_kernel_interfaces::scene_capnp::{self as wire, engine};
use fs_kernel_scene_frame::{Reach, TransportOffer};
use fs_kernel_scene_stage::{Anchor, Signal};
use futures::executor::LocalPool;
use futures::future::{Either, select};
use futures::task::LocalSpawnExt;

use super::answers::AnswersOnly;
use super::import::importable;
use super::start::Process;
use crate::codec::{self, Bad};
use crate::line::{self, End, Inbox};

/// Signals kept for a host that has not asked for them yet.
pub(super) const KEPT_SIGNALS: usize = 4 * wire::MAX_SIGNALS as usize;

/// Pattern: Value Object – longest waits of the host for the engine process; past them the engine is lost and ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Patience {
    /// One picture (the engine bounds its own drawing more tightly).
    pub frame: Duration,
    /// Everything that may compile or load: start, `open`, `show`, `change`, the first picture after them.
    pub slow: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            frame: Duration::from_secs(2),
            slow: Duration::from_secs(60),
        }
    }
}

impl Patience {
    /// Wait at most `limit` for a picture.
    #[must_use]
    pub const fn with_frame(mut self, limit: Duration) -> Self {
        self.frame = limit;
        self
    }

    /// Wait at most `limit` for the slow calls.
    #[must_use]
    pub const fn with_slow(mut self, limit: Duration) -> Self {
        self.slow = limit;
        self
    }
}

pub(super) struct Stream {
    pub(super) buffers: usize,
    pub(super) held: BTreeSet<u8>,
    pub(super) last: Option<u64>,
}

/// What one connection keeps. Field order is drop order: the socket closes before the process is waited for.
pub(super) struct Client {
    pub(super) engine: engine::Client,
    pub(super) pool: LocalPool,
    pub(super) inbox: Rc<RefCell<Inbox>>,
    pub(super) patience: Patience,
    pub(super) stream: Option<Stream>,
    pub(super) anchors: Vec<Anchor>,
    pub(super) signals: VecDeque<Signal>,
    pub(super) fresh: bool,
    pub(super) process: Option<Process>,
}

/// Why the connection is unusable.
pub(super) type Gone = String;

#[allow(clippy::needless_pass_by_value)] // the shape `map_err` wants
pub(super) fn rpc(error: capnp::Error) -> Gone {
    // An exception carries the engine's text: limited like every other text of the wire.
    if error.extra.len() > wire::MAX_TEXT_BYTES as usize {
        return "the engine's error text is over the limit".to_owned();
    }
    codec::masked(&error.to_string())
}

#[allow(clippy::needless_pass_by_value)] // the shape `map_err` wants
pub(super) fn bad(bad: Bad) -> Gone {
    bad.0.to_owned()
}

impl Client {
    pub(super) fn connect(socket: UnixStream, patience: Patience) -> io::Result<Self> {
        let inbox = Rc::new(RefCell::new(Inbox::default()));
        let network = line::network(socket, End::Host(Rc::clone(&inbox)))?;
        let network = Box::new(AnswersOnly(network));
        // No bootstrap capability on the host side: the engine can call nothing here.
        let mut system = RpcSystem::new(network, None);
        let engine: engine::Client = system.bootstrap(Side::Server);
        let pool = LocalPool::new();
        pool.spawner()
            .spawn_local(async move {
                let _ = system.await;
            })
            .map_err(io::Error::other)?;
        Ok(Self {
            engine,
            pool,
            inbox,
            patience,
            stream: None,
            anchors: Vec::new(),
            signals: VecDeque::new(),
            fresh: true,
            process: None,
        })
    }

    pub(super) fn wait<T>(
        &mut self,
        limit: Duration,
        call: impl Future<Output = Result<T, capnp::Error>>,
    ) -> Result<T, Gone> {
        self.inbox.borrow_mut().received = 0;
        self.pool.run_until(async {
            match select(pin!(call), Timer::after(limit)).await {
                Either::Left((done, _)) => done.map_err(rpc),
                Either::Right(_) => Err("the engine did not answer in time".to_owned()),
            }
        })
    }

    /// Send a call without waiting for its answer; the promise lives until it is answered.
    pub(super) fn post(&mut self, call: impl Future<Output = Result<(), capnp::Error>> + 'static) {
        self.inbox.borrow_mut().received = 0;
        let _ = self.pool.spawner().spawn_local(async move {
            let _ = call.await;
        });
        self.pool.run_until_stalled();
    }

    /// The version handshake and the offers that work between two processes.
    pub(super) fn offers(&mut self) -> Result<Vec<TransportOffer>, Gone> {
        let slow = self.patience.slow;
        let control: control::Client = capnp::capability::FromClientHook::new(
            capnp::capability::FromClientHook::into_client_hook(self.engine.clone()),
        );
        let version = control.version_request().send().promise;
        let version = self.wait(slow, version)?;
        if version.get().map_err(rpc)?.get_protocol() != crate::RPC_LEVEL {
            return Err("the engine speaks another level of RPC".to_owned());
        }
        let exports = self.engine.exports_request().send().promise;
        let exports = self.wait(slow, exports)?;
        let offers = exports
            .get()
            .and_then(engine::exports_results::Reader::get_offers)
            .map_err(rpc)?;
        let known = importable();
        let mut offers = codec::read_offers(offers).map_err(bad)?;
        offers.retain(|o| o.reach == Reach::SameMachine && known.get(&o.id.0).is_some());
        Ok(offers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liar::{Fault, Liar};

    #[test]
    fn every_call_gives_the_engine_a_new_allowance() {
        let (host, engine) = UnixStream::pair().expect("a pair");
        let liar = Liar {
            fault: Fault::Nothing,
            frames: 0,
        };
        std::thread::spawn(move || crate::serve(engine, Box::new(liar)));
        let mut client = Client::connect(host, Patience::default()).expect("connects");
        client.inbox.borrow_mut().received = line::ALLOWANCE;
        client.offers().expect("what came before does not count");
    }

    #[test]
    fn an_error_text_over_the_limit_is_not_passed_on() {
        let short = rpc(capnp::Error::failed("a\nb".to_owned()));
        assert!(short.ends_with("a?b"), "{short}");
        let long = rpc(capnp::Error::failed(
            "x".repeat(wire::MAX_TEXT_BYTES as usize + 1),
        ));
        assert_eq!(long, "the engine's error text is over the limit");
    }
}
