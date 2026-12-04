use super::{four_bytes, le_u16, positive, ImageInfo};

fn palette_len(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        6 << (flags & 7)
    }
}

fn after_sub_blocks(mut bytes: &[u8]) -> Option<&[u8]> {
    loop {
        let (&len, rest) = bytes.split_first()?;
        if len == 0 {
            return Some(rest);
        }
        bytes = rest.get(usize::from(len)..)?;
    }
}

pub(super) fn gif(data: &[u8], info: &mut ImageInfo) {
    if data.len() < 13 {
        return;
    }
    info.width = positive(le_u16(data, 6).into());
    info.height = positive(le_u16(data, 8).into());
    let mut blocks = data.get(13 + palette_len(data[10])..);
    let mut frames = 0i64;
    while let Some((&tag, rest)) = blocks.and_then(|bytes| bytes.split_first()) {
        let sub_blocks = match tag {
            0x21 => rest.get(1..), // Skip the extension label.
            0x2c if rest.len() >= 9 => {
                // The descriptor counts even if the palette or pixel data is truncated.
                frames += 1;
                rest.get(9 + palette_len(rest[8]) + 1..) // Skip the LZW code size as well.
            }
            _ => break,
        };
        blocks = sub_blocks.and_then(after_sub_blocks);
    }
    info.frame_count = positive(frames);
}

fn le_u24(data: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], 0])
}

pub(super) fn webp(data: &[u8], info: &mut ImageInfo) {
    match data.get(12..16) {
        Some(b"VP8 ") if data.len() >= 30 && data[23..26] == [0x9d, 1, 0x2a] => {
            info.width = positive((le_u16(data, 26) & 0x3fff).into());
            info.height = positive((le_u16(data, 28) & 0x3fff).into());
            info.frame_count = Some(1);
        }
        Some(b"VP8L") if data.len() >= 25 && data[20] == 0x2f => {
            let packed = u32::from_le_bytes(four_bytes(data, 21));
            info.width = Some(1 + (packed & 0x3fff));
            info.height = Some(1 + ((packed >> 14) & 0x3fff));
            info.frame_count = Some(1);
        }
        Some(b"VP8X") if data.len() >= 30 => {
            info.width = Some(1 + le_u24(data, 24));
            info.height = Some(1 + le_u24(data, 27));
            info.frame_count = if data[20] & 2 == 0 {
                Some(1)
            } else {
                animation_frames(data)
            };
        }
        _ => {}
    }
}

fn after_padded_payload(bytes: &[u8], size: u32) -> Option<&[u8]> {
    let len = usize::try_from(size).ok()?;
    bytes.get(len..)?.get(len % 2..)
}

fn animation_frames(data: &[u8]) -> Option<u32> {
    let riff_size = usize::try_from(u32::from_le_bytes(four_bytes(data, 4))).ok()?;
    let riff = data[8..].get(..riff_size)?;
    let header_size = u32::from_le_bytes(four_bytes(data, 16));
    if header_size < 10 {
        return None;
    }
    // RIFF payload starts with WEBP, followed by the VP8X chunk header.
    let mut chunks = after_padded_payload(riff.get(12..)?, header_size)?;
    let mut has_anim = false;
    let mut frames = 0i64;
    while !chunks.is_empty() {
        let header = chunks.get(..8)?;
        let size = u32::from_le_bytes(four_bytes(header, 4));
        chunks = after_padded_payload(&chunks[8..], size)?;
        match &header[..4] {
            b"ANIM" if has_anim || size != 6 => return None,
            b"ANIM" => has_anim = true,
            b"ANMF" if !has_anim || size < 24 => return None,
            b"ANMF" => frames += 1,
            _ => {}
        }
    }
    positive(frames)
}
