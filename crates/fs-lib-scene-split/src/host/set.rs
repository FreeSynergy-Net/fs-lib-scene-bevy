//! Pattern: Guard – a swap set from another process is checked as a whole before the host owns any of it.

use std::os::fd::{IntoRawFd, OwnedFd};

use fs_kernel_interfaces::scene_capnp::{self as wire};
use fs_kernel_scene_frame::{
    BufferTicket, FrameSpec, RawOsHandle, SwapSet, TransportId, TransportOffer,
};

use super::import::importable;
use crate::codec::{self, Bad, text, within};

/// The swap set of an `open` answer, checked as a whole; only then do the handles move into the tickets.
pub(super) fn take_set(
    from: wire::swap_set::Reader<'_>,
    asked: &FrameSpec,
    accepted: &[TransportOffer],
    fds: Vec<OwnedFd>,
) -> Result<SwapSet, Bad> {
    let transport = text(from.get_transport())?;
    let known = importable();
    let check = known
        .get(&transport)
        .filter(|_| accepted.iter().any(|o| o.id.0 == transport))
        .ok_or(Bad("a transport that was not asked for"))?;
    let spec = codec::read_spec(from.get_spec()?)?;
    let side =
        |answered: u32, wanted: u32| (1..=wire::MAX_SIDE).contains(&answered) && answered <= wanted;
    if !side(spec.size.width, asked.size.width) || !side(spec.size.height, asked.size.height) {
        return Err(Bad("a picture size that was not asked for"));
    }
    let list = from.get_buffers()?;
    if !(wire::MIN_BUFFERS..=wire::MAX_BUFFERS).contains(&list.len()) {
        return Err(Bad("a number of buffers outside the limits"));
    }
    let mut left = fds.into_iter();
    let mut checked: Vec<(BufferTicket, Vec<OwnedFd>)> = Vec::new();
    for one in list {
        let wire::buffer_ticket::Descriptors(descriptors) = one.which()? else {
            return Err(Bad("handle values in a ticket"));
        };
        let descriptors = within(u32::from(descriptors), wire::MAX_HANDLES_PER_BUFFER)? as usize;
        let own: Vec<_> = left.by_ref().take(descriptors).collect();
        if own.len() != descriptors {
            return Err(Bad("fewer descriptors than the tickets say"));
        }
        let fields = one.get_fields()?;
        within(fields.len(), wire::MAX_TICKET_FIELDS)?;
        let mut ticket = BufferTicket::default();
        for field in fields {
            ticket = ticket.with(&text(field.get_name())?, field.get_value());
        }
        if !check.check(&spec, &ticket, &own) {
            return Err(Bad("a buffer that fails the check of its transport"));
        }
        checked.push((ticket, own));
    }
    if left.next().is_some() {
        return Err(Bad("more descriptors than the tickets say"));
    }
    let buffers = checked
        .into_iter()
        .map(|(mut ticket, own)| {
            ticket.handles = own
                .into_iter()
                .map(|fd| RawOsHandle(i64::from(fd.into_raw_fd())))
                .collect();
            ticket
        })
        .collect();
    Ok(SwapSet {
        transport: TransportId::new(&transport),
        spec,
        buffers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_kernel_scene_frame::Reach;

    fn four_by_four() -> FrameSpec {
        FrameSpec {
            size: fs_kernel_scene_frame::FrameSize {
                width: 4,
                height: 4,
            },
            format: fs_kernel_scene_frame::PixelFormat::Rgba8UnormSrgb,
            scale_milli: 1000,
            alpha: false,
        }
    }

    #[allow(clippy::similar_names)]
    /// `take_set` over a set whose two tickets announce `says` descriptors each while `sent` arrived.
    fn taken(says: u8, sent: usize, values: bool) -> Result<(), Bad> {
        let mut message = capnp::message::Builder::new_default();
        let mut set = message.init_root::<wire::swap_set::Builder<'_>>();
        set.set_transport(fs_scene_transport_shm::CPU_SHARED);
        codec::write_spec(set.reborrow().init_spec(), &four_by_four());
        let mut buffers = set.reborrow().init_buffers(2);
        for i in 0..2 {
            let mut one = buffers.reborrow().get(i);
            if values {
                one.reborrow().init_handle_values(1).set(0, 5);
            } else {
                one.set_descriptors(says);
            }
            let mut fields = one.init_fields(2);
            fields.reborrow().get(0).set_name("stride");
            fields.reborrow().get(0).set_value(16);
            fields.reborrow().get(1).set_name("size");
            fields.get(1).set_value(64);
        }
        let fds = (0..sent)
            .map(|_| {
                let block = fs_scene_transport_shm::Block::new(64).expect("a block");
                let number = block.share().expect("share").release();
                let number = i32::try_from(number).expect("a descriptor");
                // SAFETY: `release` gave up ownership of this descriptor.
                unsafe { std::os::fd::FromRawFd::from_raw_fd(number) }
            })
            .collect();
        let accepted = [TransportOffer::new(
            fs_scene_transport_shm::CPU_SHARED,
            Reach::SameMachine,
        )];
        take_set(set.into_reader(), &four_by_four(), &accepted, fds).map(|set| {
            for handle in set.buffers.iter().flat_map(|b| &b.handles) {
                // SAFETY: the set owns its handles; the test is its last holder.
                drop(unsafe { fs_scene_transport_shm::Handle::adopt(handle.0) });
            }
        })
    }

    #[test]
    fn the_number_of_descriptors_is_the_one_the_tickets_say() {
        assert_eq!(taken(1, 2, false), Ok(()));
        assert!(taken(1, 1, false).is_err(), "one missing");
        assert!(taken(1, 3, false).is_err(), "one too many");
        assert!(taken(5, 10, false).is_err(), "over the limit per buffer");
        assert!(taken(1, 0, true).is_err(), "Windows handle values on Unix");
    }
}
