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
use fs_kernel_interfaces::scene_capnp;
use futures::{AsyncRead, AsyncWrite};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags,
};

/// The most descriptors one `open` answer may carry.
pub(crate) const MAX_DESCRIPTORS: usize =
    scene_capnp::MAX_BUFFERS as usize * scene_capnp::MAX_HANDLES_PER_BUFFER as usize;

/// The bytes the host takes from the engine between two calls of its own: two messages of the largest size and the small
/// answers to `release` and `close`. More ends the line, so an engine cannot make the host queue without end.
pub(crate) const ALLOWANCE: usize = 2 * scene_capnp::MAX_MESSAGE_WORDS as usize * 8 + 64 * 1024;

/// Pattern: Value Object – what the host has received: the descriptors not yet handed to an `open` answer, and how many
/// bytes since its last call.
#[derive(Default)]
pub(crate) struct Inbox {
    pub(crate) pending: bool,
    pub(crate) fds: Vec<OwnedFd>,
    /// Set to zero by the host when it calls. NOT by writing: the RPC library writes on its own to answer the engine.
    pub(crate) received: usize,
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
    inbox.received = inbox.received.saturating_add(got.bytes);
    if inbox.received > ALLOWANCE {
        return Err(broken("the engine sends more than its answers can be"));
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

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// `count` descriptors beside one byte, past the limit of `send`.
    fn send_descriptors(to: &UnixStream, count: usize) {
        let file = std::fs::File::open("/proc/self/exe").expect("a file");
        let many: Vec<_> = (0..count).map(|_| file.as_fd()).collect();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(64))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        assert!(control.push(SendAncillaryMessage::ScmRights(&many)));
        rustix::net::sendmsg(to, &[IoSlice::new(b"x")], &mut control, SendFlags::NOSIGNAL)
            .expect("sent");
    }

    fn waiting() -> RefCell<Inbox> {
        RefCell::new(Inbox {
            pending: true,
            ..Inbox::default()
        })
    }

    /// Credentials take room in the control buffer first, so the kernel cuts a legal number of descriptors short. Fewer than
    /// the limit arrive: only `MSG_CTRUNC` tells.
    #[test]
    fn a_cut_control_message_ends_the_line() {
        let (host, engine) = UnixStream::pair().expect("a pair");
        let mut buf = [0; 8];
        let inbox = waiting();
        send_descriptors(&engine, MAX_DESCRIPTORS);
        receive(&host, &mut buf, &inbox).expect("as many as allowed");
        assert_eq!(inbox.borrow().fds.len(), MAX_DESCRIPTORS);
        rustix::net::sockopt::set_socket_passcred(&host, true).expect("credentials");
        let inbox = waiting();
        send_descriptors(&engine, MAX_DESCRIPTORS);
        let cut = receive(&host, &mut buf, &inbox);
        assert_eq!(cut.map_err(|e| e.kind()), Err(io::ErrorKind::InvalidData));
        assert!(inbox.borrow().fds.is_empty());
    }

    #[test]
    fn the_engine_has_an_allowance_between_two_calls() {
        let (host, mut engine) = UnixStream::pair().expect("a pair");
        let writer = std::thread::spawn(move || {
            let bytes = vec![0; 1 << 16];
            while engine.write_all(&bytes).is_ok() {}
        });
        let inbox = RefCell::new(Inbox::default());
        let mut buf = vec![0; 1 << 16];
        let mut taken = 0;
        let refused = loop {
            match receive(&host, &mut buf, &inbox) {
                Ok(n) => taken += n,
                Err(e) => break e,
            }
            assert!(taken <= ALLOWANCE, "no end to what is taken");
        };
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        inbox.borrow_mut().received = 0;
        receive(&host, &mut buf, &inbox).expect("a new call, a new allowance");
        drop(host);
        writer.join().expect("the writer ends");
    }
}
