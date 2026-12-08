//! Pattern: Decorator – the host's RPC network that takes answers from the engine and nothing else.
//!
//! The host offers no capability, so the engine has no question to ask. Cap'n Proto RPC would still keep an entry for every
//! unasked `Bootstrap` or `Call` until the asker finishes it, and a hostile engine never does: its memory use would be ours.
//! The other kinds of `Return` (cancelled, sent elsewhere, taken from elsewhere) belong to things this host never does, and
//! the library sends some of them back whole as `Unimplemented`, as often as they come. So any message that is not an answer
//! (`Return` with results or an exception) or the engine's goodbye (`Abort`) ends the line.

use capnp::Error;
use capnp::capability::Promise;
use capnp_rpc::rpc_capnp::{message, return_};
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::{Connection, IncomingMessage, OutgoingMessage, VatNetwork};

pub(super) struct AnswersOnly(pub(super) Box<dyn VatNetwork<Side>>);

struct Answers(Box<dyn Connection<Side>>);

fn only_answers(from: &dyn IncomingMessage) -> Result<(), Error> {
    match from.get_body()?.get_as::<message::Reader<'_>>()?.which() {
        Ok(message::Return(Ok(answer)))
            if matches!(
                answer.which(),
                Ok(return_::Results(_) | return_::Exception(_))
            ) =>
        {
            Ok(())
        }
        Ok(message::Abort(_)) => Ok(()),
        _ => Err(Error::failed(
            "the engine sent something that is no answer".to_owned(),
        )),
    }
}

impl VatNetwork<Side> for AnswersOnly {
    fn connect(&mut self, side: Side) -> Option<Box<dyn Connection<Side>>> {
        let line = self.0.connect(side)?;
        Some(Box::new(Answers(line)))
    }

    fn accept(&mut self) -> Promise<Box<dyn Connection<Side>>, Error> {
        let accepted = self.0.accept();
        Promise::from_future(async move {
            let line: Box<dyn Connection<Side>> = Box::new(Answers(accepted.await?));
            Ok(line)
        })
    }

    fn drive_until_shutdown(&mut self) -> Promise<(), Error> {
        self.0.drive_until_shutdown()
    }
}

impl Connection<Side> for Answers {
    fn get_peer_vat_id(&self) -> Side {
        self.0.get_peer_vat_id()
    }

    fn new_outgoing_message(&mut self, words: u32) -> Box<dyn OutgoingMessage> {
        self.0.new_outgoing_message(words)
    }

    fn receive_incoming_message(&mut self) -> Promise<Option<Box<dyn IncomingMessage>>, Error> {
        let next = self.0.receive_incoming_message();
        Promise::from_future(async move {
            let next = next.await?;
            if let Some(message) = &next {
                only_answers(message.as_ref())?;
            }
            Ok(next)
        })
    }

    fn shutdown(&mut self, result: Result<(), Error>) -> Promise<(), Error> {
        self.0.shutdown(result)
    }
}
