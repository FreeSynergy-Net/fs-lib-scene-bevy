//! Pattern: Adapter – the Unix socket as the byte stream of Cap'n Proto RPC, with the handles beside the bytes (`SCM_RIGHTS`).
//!
//! The host end collects descriptors, and only while an `open` is pending. The engine end sends them and takes none: it reads
//! without room for ancillary data, so the kernel closes anything a host would send.

use std::cell::RefCell;
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use async_io::Async;
use capnp::message::ReaderOptions;
use capnp_rpc::{rpc_twoparty_capnp::Side, twoparty};
use fs_interfaces::scene_capnp;
use futures::{AsyncRead, AsyncWrite};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags,
};

/// The most descriptors one `open` answer may carry.
pub(crate) const MAX_DESCRIPTORS: usize =
    scene_capnp::MAX_BUFFERS as usize * scene_capnp::MAX_HANDLES_PER_BUFFER as usize;

/// Pattern: Value Object – the descriptors the host has received and not yet handed to an `open` answer.
#[derive(Default)]
pub(crate) struct Inbox {
    pub(crate) pending: bool,
    pub(crate) fds: Vec<OwnedFd>,
}

/// Descriptors the engine end attaches to the next bytes it writes.
pub(crate) type Outbox = Rc<RefCell<Vec<OwnedFd>>>;

/// What the two ends do differently with ancillary data.
pub(crate) enum End {
    Host(Rc<RefCell<Inbox>>),
    Engine(Outbox),
}

struct Reader {
    socket: Arc<Async<UnixStream>>,
    inbox: Option<Rc<RefCell<Inbox>>>,
}

struct Writer {
    socket: Arc<Async<UnixStream>>,
    outbox: Option<Outbox>,
}

fn broken(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Read with room for exactly the descriptors an `open` may carry; anything more or at another time ends the line.
pub(crate) fn receive(
    socket: &UnixStream,
    buf: &mut [u8],
    inbox: &RefCell<Inbox>,
) -> io::Result<usize> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_DESCRIPTORS))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let got = rustix::net::recvmsg(
        socket.as_fd(),
        &mut [IoSliceMut::new(buf)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    let mut inbox = inbox.borrow_mut();
    let mut any = false;
    for message in control.drain() {
        if let RecvAncillaryMessage::ScmRights(fds) = message {
            for fd in fds {
                any = true;
                inbox.fds.push(fd);
            }
        }
    }
    // Dropping the descriptors closes them.
    if got.flags.contains(ReturnFlags::CTRUNC) || inbox.fds.len() > MAX_DESCRIPTORS {
        inbox.fds.clear();
        return Err(broken("more descriptors than an answer may carry"));
    }
    if any && !inbox.pending {
        inbox.fds.clear();
        return Err(broken("a descriptor while no open was pending"));
    }
    Ok(got.bytes)
}

fn send(socket: &UnixStream, buf: &[u8], outbox: Option<&Outbox>) -> io::Result<usize> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_DESCRIPTORS))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let held = outbox.map(|o| o.borrow());
    let borrowed: Vec<_> = held
        .iter()
        .flat_map(|fds| fds.iter().map(AsFd::as_fd))
        .collect();
    if !borrowed.is_empty() && !control.push(SendAncillaryMessage::ScmRights(&borrowed)) {
        return Err(broken("too many descriptors to send"));
    }
    let sent = rustix::net::sendmsg(
        socket.as_fd(),
        &[IoSlice::new(buf)],
        &mut control,
        SendFlags::NOSIGNAL,
    )?;
    drop(borrowed);
    drop(held);
    if sent > 0
        && let Some(outbox) = outbox
    {
        outbox.borrow_mut().clear();
    }
    Ok(sent)
}

impl AsyncRead for Reader {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        loop {
            let socket = self.socket.get_ref();
            let read = match &self.inbox {
                Some(inbox) => receive(socket, buf, inbox),
                None => rustix::io::read(socket, &mut *buf).map_err(io::Error::from),
            };
            match read {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    ready!(self.socket.poll_readable(cx))?;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                done => return Poll::Ready(done),
            }
        }
    }
}

impl AsyncWrite for Writer {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        loop {
            match send(self.socket.get_ref(), buf, self.outbox.as_ref()) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    ready!(self.socket.poll_writable(cx))?;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                done => return Poll::Ready(done),
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let _ = self.socket.get_ref().shutdown(std::net::Shutdown::Write);
        Poll::Ready(Ok(()))
    }
}

/// The RPC network over `socket`, with the message limit of the wire.
pub(crate) fn network(
    socket: UnixStream,
    end: End,
) -> io::Result<Box<twoparty::VatNetwork<impl AsyncRead + Unpin + 'static>>> {
    let socket = Arc::new(Async::new(socket)?);
    let (side, inbox, outbox) = match end {
        End::Host(inbox) => (Side::Client, Some(inbox), None),
        End::Engine(outbox) => (Side::Server, None, Some(outbox)),
    };
    let reader = Reader {
        socket: Arc::clone(&socket),
        inbox,
    };
    let writer = Writer { socket, outbox };
    let mut limits = ReaderOptions::new();
    limits.traversal_limit_in_words(Some(scene_capnp::MAX_MESSAGE_WORDS as usize));
    Ok(Box::new(twoparty::VatNetwork::new(
        reader, writer, side, limits,
    )))
}
