//! Pattern: Adapter – the calls of `scene.capnp` onto the engine object; `Control` stands next to `Engine`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;

use capnp::any_pointer;
use capnp::capability::{DispatchCallResult, FromServer, Params, Promise, Results, Server};
use capnp::traits::HasTypeId;
use capnp_rpc::RpcSystem;
use fs_kernel_interfaces::common_capnp::control;
use fs_kernel_interfaces::scene_capnp::{self as wire, engine};
use fs_kernel_scene_frame::{BufferIndex, FrameError, SwapSet};
use fs_kernel_scene_stage::{Signal, refuse};
use futures::channel::oneshot;
use futures::future::select;

use crate::SceneEngine;
use crate::codec::{self, Bad, count};
use crate::line::{self, End, MAX_DESCRIPTORS, Outbox};

struct Served {
    engine: RefCell<Box<dyn SceneEngine>>,
    outbox: Outbox,
    /// Signals the engine reported that did not fit into an answer yet.
    backlog: RefCell<VecDeque<Signal>>,
}

impl Served {
    fn signal_page(&self) -> Vec<Signal> {
        let mut backlog = self.backlog.borrow_mut();
        backlog.extend(self.engine.borrow_mut().signals());
        let page = backlog.len().min(wire::MAX_SIGNALS as usize);
        backlog.drain(..page).collect()
    }
}

/// The handles of a swap set as owned descriptors. The tickets moved their ownership here.
fn take_handles(set: &SwapSet) -> Result<Vec<OwnedFd>, FrameError> {
    let fds: Vec<_> = set
        .buffers
        .iter()
        .flat_map(|ticket| &ticket.handles)
        .filter_map(|handle| i32::try_from(handle.0).ok().filter(|fd| *fd > 2))
        // SAFETY: a ticket owns its handles and the engine gave the ticket to us; each number is taken once.
        .map(|fd| unsafe { OwnedFd::from_raw_fd(fd) })
        .collect();
    let named: usize = set.buffers.iter().map(|t| t.handles.len()).sum();
    if fds.len() != named || named > MAX_DESCRIPTORS {
        return Err(FrameError::Lost(
            "the engine's handles cannot be sent".into(),
        ));
    }
    Ok(fds)
}

fn write_set(mut to: wire::swap_set::Builder<'_>, set: &SwapSet) {
    to.set_transport(set.transport.0.as_str());
    codec::write_spec(to.reborrow().init_spec(), &set.spec);
    let mut buffers = to.init_buffers(count(set.buffers.len()));
    for (i, ticket) in (0..).zip(&set.buffers) {
        let mut one = buffers.reborrow().get(i);
        one.set_descriptors(u8::try_from(ticket.handles.len()).unwrap_or(u8::MAX));
        let mut fields = one.init_fields(count(ticket.fields.len()));
        for (j, field) in (0..).zip(&ticket.fields) {
            let mut named = fields.reborrow().get(j);
            named.set_name(field.name.as_str());
            named.set_value(field.value);
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // the shape `map_err` wants
fn foreign(bad: Bad) -> capnp::Error {
    capnp::Error::failed(bad.0.to_owned())
}

#[allow(clippy::unused_async_trait_impl)] // the generated trait wants futures; the engine is synchronous
impl engine::Server for Served {
    async fn exports(
        self: capnp::capability::Rc<Self>,
        _: engine::ExportsParams,
        mut results: engine::ExportsResults,
    ) -> Result<(), capnp::Error> {
        let offers = self.engine.borrow().exports();
        codec::write_offers(results.get().init_offers(count(offers.len())), &offers);
        Ok(())
    }

    async fn open(
        self: capnp::capability::Rc<Self>,
        params: engine::OpenParams,
        mut results: engine::OpenResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let spec = codec::read_spec(params.get_spec()?).map_err(foreign)?;
        let accepted = codec::read_offers(params.get_accepted()?).map_err(foreign)?;
        let opened = self.engine.borrow_mut().open(&spec, &accepted);
        let answer = results.get().init_answer();
        match opened.and_then(|set| take_handles(&set).map(|fds| (set, fds))) {
            Ok((set, fds)) => {
                write_set(answer.init_swap_set(), &set);
                *self.outbox.borrow_mut() = fds;
            }
            Err(error) => codec::write_error(answer.init_error(), &error),
        }
        Ok(())
    }

    async fn frame(
        self: capnp::capability::Rc<Self>,
        params: engine::FrameParams,
        mut results: engine::FrameResults,
    ) -> Result<(), capnp::Error> {
        let tick = codec::read_tick(params.get()?.get_tick()?).map_err(foreign)?;
        let drawn = self.engine.borrow_mut().frame(&tick);
        let answer = results.get().init_answer();
        match drawn {
            Ok(ready) => {
                let anchors = self.engine.borrow_mut().anchors();
                let signals = self.signal_page();
                let mut step = answer.init_step();
                codec::write_ready(step.reborrow().init_ready(), ready);
                codec::write_anchors(step.reborrow().init_anchors(count(anchors.len())), &anchors);
                codec::write_signals(step.init_signals(count(signals.len())), &signals);
            }
            Err(error) => codec::write_error(answer.init_error(), &error),
        }
        Ok(())
    }

    async fn release(
        self: capnp::capability::Rc<Self>,
        params: engine::ReleaseParams,
        _: engine::ReleaseResults,
    ) -> Result<(), capnp::Error> {
        let buffer = BufferIndex(params.get()?.get_buffer());
        self.engine.borrow_mut().release(buffer);
        Ok(())
    }

    async fn close(
        self: capnp::capability::Rc<Self>,
        _: engine::CloseParams,
        _: engine::CloseResults,
    ) -> Result<(), capnp::Error> {
        self.engine.borrow_mut().close();
        Ok(())
    }

    async fn show(
        self: capnp::capability::Rc<Self>,
        params: engine::ShowParams,
        mut results: engine::ShowResults,
    ) -> Result<(), capnp::Error> {
        let done = match codec::read_node(params.get()?.get_scene()?, 0, &mut 0) {
            Ok(scene) => self.engine.borrow_mut().show(&scene),
            Err(bad) => Err(refuse::invalid(bad.0)),
        };
        if let Err(refusal) = done {
            let mut answer = results.get();
            answer.set_failed(true);
            codec::write_problem(answer.init_problem(), &refusal);
        }
        Ok(())
    }

    async fn change(
        self: capnp::capability::Rc<Self>,
        params: engine::ChangeParams,
        mut results: engine::ChangeResults,
    ) -> Result<(), capnp::Error> {
        let done = match codec::read_changes(params.get()?.get_changes()?) {
            Ok(changes) => self.engine.borrow_mut().change(&changes),
            Err(bad) => Err(refuse::invalid(bad.0)),
        };
        if let Err(refusal) = done {
            let mut answer = results.get();
            answer.set_failed(true);
            codec::write_problem(answer.init_problem(), &refusal);
        }
        Ok(())
    }

    async fn signals(
        self: capnp::capability::Rc<Self>,
        _: engine::SignalsParams,
        mut results: engine::SignalsResults,
    ) -> Result<(), capnp::Error> {
        let page = self.signal_page();
        codec::write_signals(results.get().init_signals(count(page.len())), &page);
        Ok(())
    }

    async fn anchors(
        self: capnp::capability::Rc<Self>,
        _: engine::AnchorsParams,
        mut results: engine::AnchorsResults,
    ) -> Result<(), capnp::Error> {
        let anchors = self.engine.borrow_mut().anchors();
        codec::write_anchors(results.get().init_anchors(count(anchors.len())), &anchors);
        Ok(())
    }
}

/// Pattern: Decorator – the engine capability that also answers `Control`. Repeats `fs-rpc`: see the crate header.
struct Controlled {
    engine: capnp::capability::Rc<Served>,
    stop: Cell<Option<oneshot::Sender<()>>>,
}

#[derive(Clone)]
struct Dispatch(capnp::capability::Rc<Controlled>);

impl FromServer<Controlled> for capnp::capability::Client {
    type Dispatch = Dispatch;
    fn from_server(server: capnp::capability::Rc<Controlled>) -> Dispatch {
        Dispatch(server)
    }
}

impl std::ops::Deref for Dispatch {
    type Target = Controlled;
    fn deref(&self) -> &Controlled {
        &self.0
    }
}

impl Server for Dispatch {
    fn dispatch_call(
        self,
        interface_id: u64,
        method_id: u16,
        params: Params<any_pointer::Owned>,
        mut results: Results<any_pointer::Owned>,
    ) -> DispatchCallResult {
        if interface_id != <control::Client as HasTypeId>::TYPE_ID {
            let engine = engine::ServerDispatch {
                server: self.0.engine.clone(),
            };
            return engine.dispatch_call(interface_id, method_id, params, results);
        }
        let done = match method_id {
            0 => {
                if let Some(stop) = self.0.stop.take() {
                    let _ = stop.send(());
                }
                Ok(())
            }
            1 => {
                let mut out = results.get().init_as::<control::version_results::Builder>();
                out.set_program("fs-service-scene-runner");
                out.set_version(env!("CARGO_PKG_VERSION"));
                out.set_protocol(crate::RPC_LEVEL);
                Ok(())
            }
            _ => Err(capnp::Error::unimplemented(
                "Method not implemented.".into(),
            )),
        };
        let promise = match done {
            Ok(()) => Promise::ok(()),
            Err(e) => Promise::err(e),
        };
        DispatchCallResult::new(promise, false)
    }

    fn as_ptr(&self) -> usize {
        capnp::capability::Rc::as_ptr(&self.0) as usize
    }
}

/// Serve `engine` to the host on `socket` until the socket closes or the host says stop. The engine is handed nothing else.
///
/// # Errors
/// The socket cannot be used. A connection that ends, in order or not, is not an error.
pub fn serve(socket: UnixStream, engine: Box<dyn SceneEngine>) -> io::Result<()> {
    let outbox: Outbox = Rc::default();
    let network = line::network(socket, End::Engine(Rc::clone(&outbox)))?;
    let (stop, stopped) = oneshot::channel();
    let served = Served {
        engine: RefCell::new(engine),
        outbox,
        backlog: RefCell::default(),
    };
    let capability: capnp::capability::Client = capnp_rpc::new_client(Controlled {
        engine: capnp::capability::Rc::new(served),
        stop: Cell::new(Some(stop)),
    });
    let rpc = RpcSystem::new(network, Some(capability));
    futures::executor::block_on(async {
        let _ = select(rpc, stopped).await;
    });
    Ok(())
}
