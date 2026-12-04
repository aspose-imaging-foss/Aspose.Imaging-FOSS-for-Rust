use super::{four_bytes, positive, ImageInfo};

pub(super) fn jpeg(data: &[u8], info: &mut ImageInfo) {
    let mut bytes = &data[2..]; // Skip SOI.
    while let Some(prefix) = bytes.iter().position(|&b| b == 0xff) {
        let marker_run = &bytes[prefix..];
        let Some(code) = marker_run.iter().position(|&b| b != 0xff) else {
            break;
        };
        let marker = marker_run[code];
        bytes = &marker_run[code + 1..];
        if matches!(marker, 0x01 | 0xd0..=0xd9) {
            continue;
        }
        let [hi, lo, rest @ ..] = bytes else { break };
        let length = u16::from_be_bytes([*hi, *lo]);
        if length < 2 || marker == 0xda {
            break;
        }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let [depth, h1, h2, w1, w2, ..] = rest else {
                break;
            };
            info.bit_depth = positive((*depth).into());
            info.width = positive(u16::from_be_bytes([*w1, *w2]).into());
            info.height = positive(u16::from_be_bytes([*h1, *h2]).into());
            info.frame_count = Some(1);
            break;
        }
        // The declared length includes its two length bytes.
        let Some(next) = bytes.get(usize::from(length)..) else {
            break;
        };
        bytes = next;
    }
}

pub(super) fn png(data: &[u8], info: &mut ImageInfo) {
    if data.len() < 25 || data[8..16] != *b"\0\0\0\rIHDR" {
        return;
    }
    info.width = positive(u32::from_be_bytes(four_bytes(data, 16)).into());
    info.height = positive(u32::from_be_bytes(four_bytes(data, 20)).into());
    info.bit_depth = positive(data[24].into());
    info.frame_count = data.get(33..).and_then(png_frames);
}

fn png_frames(mut chunks: &[u8]) -> Option<u32> {
    while chunks.len() >= 8 {
        let kind = &chunks[4..8];
        match kind {
            b"IDAT" => return Some(1),
            b"IEND" => return None,
            _ => {}
        }

        let length = usize::try_from(u32::from_be_bytes(four_bytes(chunks, 0))).ok()?;
        let payload = &chunks[8..];
        // Require the payload and its CRC, even for acTL.
        chunks = payload.get(length..)?.get(4..)?;
        if kind == b"acTL" {
            if length != 8 {
                return None;
            }
            return positive(u32::from_be_bytes(four_bytes(payload, 0)).into());
        }
    }
    None
}
