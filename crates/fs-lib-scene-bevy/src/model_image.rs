//! Pattern: Guard (part of `model_check`) – the size of a picture inside a model, read from its header, never by decoding it.
//!
//! Only PNG and JPEG are read; the gate counts pixels before Bevy decodes anything, so a small file that unpacks to a huge picture
//! is refused.

/// The width and height of a PNG or JPEG file, from its header alone.
pub(crate) fn size(mime: &str, bytes: &[u8]) -> Option<(u64, u64)> {
    match mime {
        "image/png" => png(bytes),
        "image/jpeg" => jpeg(bytes),
        _ => None,
    }
}

fn png(bytes: &[u8]) -> Option<(u64, u64)> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let head = bytes.get(..24)?;
    if head[..8] != SIGNATURE || &head[12..16] != b"IHDR" {
        return None;
    }
    let side = |at: usize| {
        u64::from(u32::from_be_bytes([
            head[at],
            head[at + 1],
            head[at + 2],
            head[at + 3],
        ]))
    };
    Some((side(16), side(20)))
}

fn jpeg(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    // Marker segments until the first frame header (SOF0..SOF15 except DHT, JPG and DAC).
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return None;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let frame = bytes.get(at + 4..at + 9)?;
            let height = u64::from(u16::from_be_bytes([frame[1], frame[2]]));
            let width = u64::from(u16::from_be_bytes([frame[3], frame[4]]));
            return Some((width, height));
        }
        if length < 2 {
            return None;
        }
        at += 2 + length;
    }
    None
}
