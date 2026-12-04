use super::{four_bytes, le_u16, positive, ImageInfo, Source};

use std::io;

fn palette_len(flags: u8) -> u64 {
    if flags & 0x80 == 0 {
        0
    } else {
        6 << (flags & 7)
    }
}

pub(super) async fn gif(
    source: &mut impl Source,
    data: &[u8],
    info: &mut ImageInfo,
) -> io::Result<()> {
    if data.len() < 13 {
        return Ok(());
    }
    info.width = positive(le_u16(data, 6).into());
    info.height = positive(le_u16(data, 8).into());
    let mut pos = 13 + palette_len(data[10]);
    let mut frames = 0i64;
    'blocks: while let Some([tag]) = source.field(pos).await? {
        pos += 1;
        match tag {
            0x21 => pos = pos.saturating_add(1), // Extension label.
            0x2c => {
                let Some(descriptor) = source.field::<9>(pos).await? else {
                    break;
                };
                frames += 1;
                pos = pos.saturating_add(10 + palette_len(descriptor[8])); // Includes LZW code size.
            }
            _ => break,
        }
        loop {
            let Some([length]) = source.field(pos).await? else {
                break 'blocks;
            };
            pos = pos.saturating_add(1 + u64::from(length));
            if length == 0 {
                break;
            }
        }
    }
    info.frame_count = positive(frames);
    Ok(())
}

fn le_u24(data: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], 0])
}

pub(super) async fn webp(
    source: &mut impl Source,
    data: &[u8],
    info: &mut ImageInfo,
) -> io::Result<()> {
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
                animation_frames(source, data).await?
            };
        }
        _ => {}
    }
    Ok(())
}

async fn animation_frames(source: &mut impl Source, data: &[u8]) -> io::Result<Option<u32>> {
    let end = 8 + u64::from(u32::from_le_bytes(four_bytes(data, 4)));
    let header_size = u64::from(u32::from_le_bytes(four_bytes(data, 16)));
    let mut pos = 20 + header_size + header_size % 2;
    if end > source.length() || header_size < 10 || pos > end {
        return Ok(None);
    }
    let mut has_anim = false;
    let mut frames = 0i64;
    while pos < end {
        if end - pos < 8 {
            return Ok(None);
        }
        let Some(header) = source.field::<8>(pos).await? else {
            return Ok(None);
        };
        let size = u64::from(u32::from_le_bytes(four_bytes(&header, 4)));
        pos += 8 + size + size % 2;
        if pos > end {
            return Ok(None);
        }
        match &header[..4] {
            b"ANIM" if has_anim || size != 6 => return Ok(None),
            b"ANIM" => has_anim = true,
            b"ANMF" if !has_anim || size < 24 => return Ok(None),
            b"ANMF" => frames += 1,
            _ => {}
        }
    }
    Ok(positive(frames))
}
