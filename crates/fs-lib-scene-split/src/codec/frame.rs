//! Pattern: Data Mapper – the values of `scene-frame`.

use std::time::Duration;

use fs_kernel_interfaces::scene_capnp as wire;
use fs_kernel_scene_frame::{
    BufferIndex, DeviceKey, FrameError, FrameReady, FrameSeq, FrameSize, FrameSpec, PixelFormat,
    Reach, SceneInput, Tick, TransportId, TransportOffer,
};

use super::{Bad, count, masked, text, within};

fn write_duration(mut to: wire::duration::Builder<'_>, from: Duration) {
    to.set_seconds(from.as_secs());
    to.set_nanos(from.subsec_nanos());
}

fn read_duration(from: wire::duration::Reader<'_>) -> Result<Duration, Bad> {
    if from.get_nanos() >= 1_000_000_000 {
        return Err(Bad("a duration with too many nanoseconds"));
    }
    Ok(Duration::new(from.get_seconds(), from.get_nanos()))
}

pub(crate) fn write_spec(mut to: wire::frame_spec::Builder<'_>, from: &FrameSpec) {
    let mut size = to.reborrow().init_size();
    size.set_width(from.size.width);
    size.set_height(from.size.height);
    to.set_format(match from.format {
        PixelFormat::Rgba8UnormSrgb => wire::PixelFormat::Rgba8UnormSrgb,
        PixelFormat::Bgra8UnormSrgb => wire::PixelFormat::Bgra8UnormSrgb,
        PixelFormat::Rgba16Float => wire::PixelFormat::Rgba16Float,
    });
    to.set_scale_milli(from.scale_milli);
    to.set_alpha(from.alpha);
}

pub(crate) fn read_spec(from: wire::frame_spec::Reader<'_>) -> Result<FrameSpec, Bad> {
    let size = from.get_size()?;
    Ok(FrameSpec {
        size: FrameSize {
            width: size.get_width(),
            height: size.get_height(),
        },
        format: match from.get_format()? {
            wire::PixelFormat::Rgba8UnormSrgb => PixelFormat::Rgba8UnormSrgb,
            wire::PixelFormat::Bgra8UnormSrgb => PixelFormat::Bgra8UnormSrgb,
            wire::PixelFormat::Rgba16Float => PixelFormat::Rgba16Float,
        },
        scale_milli: from.get_scale_milli(),
        alpha: from.get_alpha(),
    })
}

pub(crate) fn write_offers(
    mut to: capnp::struct_list::Builder<'_, wire::transport_offer::Owned>,
    from: &[TransportOffer],
) {
    for (i, offer) in (0..).zip(from) {
        let mut one = to.reborrow().get(i);
        one.set_id(offer.id.0.as_str());
        one.set_reach(match offer.reach {
            Reach::SameProcess => wire::Reach::SameProcess,
            Reach::SameMachine => wire::Reach::SameMachine,
        });
        match &offer.device {
            None => one.set_no_device(()),
            Some(key) => one.set_device_key(&key.0),
        }
    }
}

pub(crate) fn read_offers(
    from: capnp::struct_list::Reader<'_, wire::transport_offer::Owned>,
) -> Result<Vec<TransportOffer>, Bad> {
    within(from.len(), wire::MAX_OFFERS)?;
    from.iter()
        .map(|one| {
            let reach = match one.get_reach()? {
                wire::Reach::SameProcess => Reach::SameProcess,
                wire::Reach::SameMachine => Reach::SameMachine,
            };
            let mut offer = TransportOffer::new(&text(one.get_id())?, reach);
            if let wire::transport_offer::DeviceKey(key) = one.which()? {
                let key = key?;
                if key.len() > wire::MAX_DEVICE_KEY_BYTES as usize {
                    return Err(Bad("a device key is over the limit"));
                }
                offer = offer.on(DeviceKey(key.to_vec()));
            }
            Ok(offer)
        })
        .collect()
}

/// Inputs with a number that is not finite are left out.
fn finite(input: &SceneInput) -> bool {
    match input {
        SceneInput::PointerMoved { x, y } => x.is_finite() && y.is_finite(),
        SceneInput::Wheel { dx, dy } => dx.is_finite() && dy.is_finite(),
        _ => true,
    }
}

/// `false`: over a limit of the wire.
pub(crate) fn tick_fits(tick: &Tick) -> bool {
    tick.input.len() <= wire::MAX_INPUTS as usize
        && tick.input.iter().all(|input| match input {
            SceneInput::Key { code, .. } => code.len() <= wire::MAX_TEXT_BYTES as usize,
            _ => true,
        })
}

pub(crate) fn write_tick(mut to: wire::tick::Builder<'_>, from: &Tick) {
    write_duration(to.reborrow().init_delta(), from.delta);
    let inputs: Vec<_> = from.input.iter().filter(|i| finite(i)).collect();
    let mut list = to.init_input(count(inputs.len()));
    for (i, input) in (0..).zip(inputs) {
        let mut one = list.reborrow().get(i);
        match input {
            SceneInput::PointerLeft => one.set_pointer_left(()),
            SceneInput::PointerMoved { x, y } => {
                let mut moved = one.init_pointer_moved();
                moved.set_x(*x);
                moved.set_y(*y);
            }
            SceneInput::PointerButton { button, down } => {
                let mut pressed = one.init_pointer_button();
                pressed.set_button(*button);
                pressed.set_down(*down);
            }
            SceneInput::Wheel { dx, dy } => {
                let mut wheel = one.init_wheel();
                wheel.set_dx(*dx);
                wheel.set_dy(*dy);
            }
            SceneInput::Key { code, down } => {
                let mut key = one.init_key();
                key.set_code(code.as_str());
                key.set_down(*down);
            }
            SceneInput::Focus(on) => one.set_focus(*on),
        }
    }
}

pub(crate) fn read_tick(from: wire::tick::Reader<'_>) -> Result<Tick, Bad> {
    use wire::scene_input::Which;
    let list = from.get_input()?;
    within(list.len(), wire::MAX_INPUTS)?;
    let mut input = Vec::new();
    for one in list {
        let read = match one.which()? {
            Which::PointerLeft(()) => SceneInput::PointerLeft,
            Which::PointerMoved(m) => SceneInput::PointerMoved {
                x: m.get_x(),
                y: m.get_y(),
            },
            Which::PointerButton(b) => SceneInput::PointerButton {
                button: b.get_button(),
                down: b.get_down(),
            },
            Which::Wheel(w) => SceneInput::Wheel {
                dx: w.get_dx(),
                dy: w.get_dy(),
            },
            Which::Key(k) => SceneInput::Key {
                code: text(k.get_code())?,
                down: k.get_down(),
            },
            Which::Focus(on) => SceneInput::Focus(on),
        };
        if finite(&read) {
            input.push(read);
        }
    }
    Ok(Tick {
        delta: read_duration(from.get_delta()?)?,
        input,
    })
}

pub(crate) fn write_ready(mut to: wire::frame_ready::Builder<'_>, from: FrameReady) {
    to.set_buffer(from.buffer.0);
    to.set_seq(from.seq.0);
    write_duration(to.init_scene_time(), from.scene_time);
}

pub(crate) fn read_ready(from: wire::frame_ready::Reader<'_>) -> Result<FrameReady, Bad> {
    Ok(FrameReady {
        buffer: BufferIndex(from.get_buffer()),
        seq: FrameSeq(from.get_seq()),
        scene_time: read_duration(from.get_scene_time()?)?,
    })
}

pub(crate) fn write_error(mut to: wire::frame_error::Builder<'_>, from: &FrameError) {
    match from {
        FrameError::Lost(what) => to.set_lost(what.as_str()),
        FrameError::NoCommonTransport => to.set_no_common_transport(()),
        FrameError::Unsupported { transport, why } => {
            let mut group = to.init_unsupported();
            group.set_transport(transport.0.as_str());
            group.set_why(why.as_str());
        }
        FrameError::NotOpen => to.set_not_open(()),
        FrameError::NoFreeBuffer => to.set_no_free_buffer(()),
        FrameError::UnknownBuffer(index) => to.set_unknown_buffer(index.0),
    }
}

/// A member this end does not know is `Bad`, which the host treats as lost.
pub(crate) fn read_error(from: wire::frame_error::Reader<'_>) -> Result<FrameError, Bad> {
    use wire::frame_error::Which;
    Ok(match from.which()? {
        Which::Lost(what) => FrameError::Lost(masked(&text(what)?)),
        Which::NoCommonTransport(()) => FrameError::NoCommonTransport,
        Which::Unsupported(u) => FrameError::Unsupported {
            transport: TransportId::new(&masked(&text(u.get_transport())?)),
            why: masked(&text(u.get_why())?),
        },
        Which::NotOpen(()) => FrameError::NotOpen,
        Which::NoFreeBuffer(()) => FrameError::NoFreeBuffer,
        Which::UnknownBuffer(index) => FrameError::UnknownBuffer(BufferIndex(index)),
    })
}
