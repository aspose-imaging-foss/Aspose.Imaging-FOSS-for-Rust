use super::{four_bytes, positive, ImageInfo, Source};
use std::io;

pub(super) async fn jpeg(source: &mut impl Source, info: &mut ImageInfo) -> io::Result<()> {
    let mut pos = 2;
    let mut prefix = false;
    while let Some([byte]) = source.field(pos).await? {
        pos += 1;
        if byte == 0xff {
            prefix = true;
            continue;
        }
        if !prefix {
            continue;
        }
        prefix = false;
        if matches!(byte, 0x01 | 0xd0..=0xd9) {
            continue;
        }
        let Some(length) = source.field(pos).await? else {
            break;
        };
        let length = u16::from_be_bytes(length);
        if length < 2 || byte == 0xda {
            break;
        }
        if matches!(byte, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let Some([depth, h1, h2, w1, w2]) = source.field(pos + 2).await? else {
                break;
            };
            info.bit_depth = positive(depth.into());
            info.width = positive(u16::from_be_bytes([w1, w2]).into());
            info.height = positive(u16::from_be_bytes([h1, h2]).into());
            info.frame_count = Some(1);
            break;
        }
        pos = pos.saturating_add(u64::from(length));
    }
    Ok(())
}

pub(super) async fn png(
    source: &mut impl Source,
    data: &[u8],
    info: &mut ImageInfo,
) -> io::Result<()> {
    if data.len() < 25 || data[8..16] != *b"\0\0\0\rIHDR" {
        return Ok(());
    }
    info.width = positive(u32::from_be_bytes(four_bytes(data, 16)).into());
    info.height = positive(u32::from_be_bytes(four_bytes(data, 20)).into());
    info.bit_depth = positive(data[24].into());
    let mut pos = 33;
    while let Some(chunk) = source.field::<8>(pos).await? {
        let kind = &chunk[4..];
        if kind == b"IDAT" {
            info.frame_count = Some(1);
            break;
        }
        let payload = pos + 8;
        let length = u64::from(u32::from_be_bytes(four_bytes(&chunk, 0)));
        if kind == b"IEND" || length + 4 > source.length() - payload {
            break;
        }
        if kind == b"acTL" {
            if length == 8 {
                if let Some(count) = source.field(payload).await? {
                    info.frame_count = positive(u32::from_be_bytes(count).into());
                }
            }
            break;
        }
        pos = payload + length + 4;
    }
    Ok(())
}
