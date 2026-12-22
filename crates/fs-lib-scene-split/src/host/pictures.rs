//! Pattern: Remote Proxy – the `FrameSource` half of a connection.

use std::collections::BTreeSet;

use fs_kernel_interfaces::scene_capnp::{self as wire, engine};
use fs_kernel_scene_frame::{
    BufferIndex, FrameError, FrameReady, FrameSpec, SwapSet, Tick, TransportId, TransportOffer,
};

use super::client::{Client, Gone, KEPT_SIGNALS, Stream, bad, rpc};
use super::import::importable;
use super::set::take_set;
use crate::codec::{self, count};

impl Client {
    /// `Ok(Err(..))`: the engine's own answer. `Err`: the connection is unusable.
    pub(super) fn open(
        &mut self,
        spec: &FrameSpec,
        accepted: &[TransportOffer],
    ) -> Result<Result<SwapSet, FrameError>, Gone> {
        if accepted.len() > wire::MAX_OFFERS as usize {
            return Ok(Err(FrameError::NoCommonTransport));
        }
        // Only what this end can check is asked for.
        let known = importable();
        let accepted: Vec<_> = accepted
            .iter()
            .filter(|o| known.get(&o.id.0).is_some())
            .cloned()
            .collect();
        self.stream = None;
        self.anchors.clear();
        let mut request = self.engine.open_request();
        codec::write_spec(request.get().init_spec(), spec);
        codec::write_offers(
            request.get().init_accepted(count(accepted.len())),
            &accepted,
        );
        self.inbox.borrow_mut().pending = true;
        let answered = self.wait(self.patience.slow, request.send().promise);
        let fds = {
            let mut inbox = self.inbox.borrow_mut();
            inbox.pending = false;
            std::mem::take(&mut inbox.fds)
        };
        let answered = answered?;
        let answer = answered
            .get()
            .and_then(engine::open_results::Reader::get_answer)
            .map_err(rpc)?;
        match answer.which().map_err(|e| bad(e.into()))? {
            wire::open_answer::Error(error) => {
                if !fds.is_empty() {
                    return Err("descriptors with an error".to_owned());
                }
                let error = codec::read_error(error.map_err(rpc)?).map_err(bad)?;
                Ok(Err(error))
            }
            wire::open_answer::SwapSet(set) => {
                let set = take_set(set.map_err(rpc)?, spec, &accepted, fds).map_err(bad)?;
                self.stream = Some(Stream {
                    buffers: set.buffers.len(),
                    held: BTreeSet::new(),
                    last: None,
                });
                self.fresh = true;
                Ok(Ok(set))
            }
        }
    }

    pub(super) fn frame(&mut self, tick: &Tick) -> Result<Result<FrameReady, FrameError>, Gone> {
        if !codec::tick_fits(tick) {
            return Ok(Err(FrameError::Unsupported {
                transport: TransportId::new(""),
                why: "the tick is over a limit of the wire".to_owned(),
            }));
        }
        let limit = if self.fresh {
            self.patience.slow
        } else {
            self.patience.frame
        };
        let mut request = self.engine.frame_request();
        codec::write_tick(request.get().init_tick(), tick);
        let answered = self.wait(limit, request.send().promise)?;
        let answer = answered
            .get()
            .and_then(engine::frame_results::Reader::get_answer)
            .map_err(rpc)?;
        let step = match answer.which().map_err(|e| bad(e.into()))? {
            wire::frame_answer::Error(error) => {
                let error = codec::read_error(error.map_err(rpc)?).map_err(bad)?;
                return Ok(Err(error));
            }
            wire::frame_answer::Step(step) => step.map_err(rpc)?,
        };
        let ready = codec::read_ready(step.get_ready().map_err(rpc)?).map_err(bad)?;
        let anchors = codec::read_anchors(step.get_anchors().map_err(rpc)?).map_err(bad)?;
        let signals = codec::read_signals(step.get_signals().map_err(rpc)?).map_err(bad)?;
        let Some(stream) = self.stream.as_mut() else {
            return Err("a picture without an open stream".to_owned());
        };
        if usize::from(ready.buffer.0) >= stream.buffers {
            return Err("a picture in a buffer that does not exist".to_owned());
        }
        if stream.last.is_some_and(|last| ready.seq.0 <= last) {
            return Err("a picture number that does not rise".to_owned());
        }
        if !stream.held.insert(ready.buffer.0) {
            return Err("a picture in a buffer the host still holds".to_owned());
        }
        stream.last = Some(ready.seq.0);
        self.anchors = anchors;
        self.signals.extend(signals);
        if self.signals.len() > KEPT_SIGNALS {
            return Err("more signals than are kept".to_owned());
        }
        self.fresh = false;
        Ok(Ok(ready))
    }

    pub(super) fn release(&mut self, buffer: BufferIndex) {
        let Some(stream) = self.stream.as_mut() else {
            return;
        };
        if usize::from(buffer.0) < stream.buffers {
            stream.held.remove(&buffer.0);
            let mut request = self.engine.release_request();
            request.get().set_buffer(buffer.0);
            let sent = request.send().promise;
            self.post(async move { sent.await.map(|_| ()) });
        }
    }

    pub(super) fn close(&mut self) {
        self.stream = None;
        self.anchors.clear();
        let sent = self.engine.close_request().send().promise;
        self.post(async move { sent.await.map(|_| ()) });
    }
}
