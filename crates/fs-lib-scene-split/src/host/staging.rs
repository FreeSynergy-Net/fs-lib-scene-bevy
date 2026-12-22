//! Pattern: Remote Proxy – the `Stage` half of a connection.

use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Node;
use fs_kernel_interfaces::scene_capnp::{self as wire};
use fs_kernel_scene_stage::{Anchor, SceneChange, Signal, refuse};

use super::client::{Client, Gone, bad, rpc};
use crate::codec::{self, count};

impl Client {
    pub(super) fn show(&mut self, scene: &Node) -> Result<Result<(), Refusal>, Gone> {
        if let Err(limit) = codec::tree_fits(scene) {
            return Ok(Err(refuse::too_large(limit)));
        }
        let mut request = self.engine.show_request();
        codec::write_node(request.get().init_scene(), scene);
        if over_message_size(request.get().into_reader().total_size()) {
            return Ok(Err(refuse::too_large("message size")));
        }
        self.fresh = true;
        let answered = self.wait(self.patience.slow, request.send().promise)?;
        let answer = answered.get().map_err(rpc)?;
        if !answer.get_failed() {
            return Ok(Ok(()));
        }
        let problem = answer.get_problem().map_err(rpc)?;
        Ok(Err(codec::read_problem(problem).map_err(bad)?))
    }

    pub(super) fn change(&mut self, changes: &[SceneChange]) -> Result<Result<(), Refusal>, Gone> {
        if let Err(limit) = codec::changes_fit(changes) {
            return Ok(Err(refuse::too_large(limit)));
        }
        let mut request = self.engine.change_request();
        codec::write_changes(request.get().init_changes(count(changes.len())), changes);
        if over_message_size(request.get().into_reader().total_size()) {
            return Ok(Err(refuse::too_large("message size")));
        }
        self.fresh = true;
        let answered = self.wait(self.patience.slow, request.send().promise)?;
        let answer = answered.get().map_err(rpc)?;
        if !answer.get_failed() {
            return Ok(Ok(()));
        }
        let problem = answer.get_problem().map_err(rpc)?;
        Ok(Err(codec::read_problem(problem).map_err(bad)?))
    }

    pub(super) fn signals(&mut self) -> Vec<Signal> {
        let page = self.signals.len().min(wire::MAX_SIGNALS as usize);
        self.signals.drain(..page).collect()
    }

    pub(super) fn anchors(&self) -> Vec<Anchor> {
        self.anchors.clone()
    }
}

/// Room is left for the envelope of the call.
fn over_message_size(size: capnp::Result<capnp::MessageSize>) -> bool {
    size.map_or(true, |s| {
        s.word_count > u64::from(wire::MAX_MESSAGE_WORDS) - 1024
    })
}
