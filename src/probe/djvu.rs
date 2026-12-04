use super::{four_bytes, positive, ImageInfo, Source};
use std::io;
use std::ops::Range;

struct Chunk {
    id: [u8; 4],
    start: u64,
    size: u32,
}

// Only the chunk header must fit its parent. Fields in a truncated payload
// are still usable when their own bytes are present.
async fn next_chunk(
    source: &mut impl Source,
    region: &mut Range<u64>,
) -> io::Result<Option<Chunk>> {
    if region.end.saturating_sub(region.start) < 8 {
        return Ok(None);
    }
    let Some(header) = source.field::<8>(region.start).await? else {
        return Ok(None);
    };
    let size = u32::from_be_bytes(four_bytes(&header, 4));
    let start = region.start + 8;
    region.start = if size == 0 {
        region.end
    } else {
        start + u64::from(size) + u64::from(size % 2)
    };
    Ok(Some(Chunk {
        id: four_bytes(&header, 0),
        size,
        start,
    }))
}

async fn page_dimensions(
    source: &mut impl Source,
    mut region: Range<u64>,
    info: &mut ImageInfo,
) -> io::Result<()> {
    info.width = None;
    info.height = None;
    while let Some(chunk) = next_chunk(source, &mut region).await? {
        if &chunk.id == b"INFO" && chunk.size >= 4 {
            if let Some([a, b, c, d]) = source.field(chunk.start).await? {
                info.width = positive(u16::from_be_bytes([a, b]).into());
                info.height = positive(u16::from_be_bytes([c, d]).into());
            }
            break;
        }
    }
    Ok(())
}

pub(super) async fn djvu(
    source: &mut impl Source,
    data: &[u8],
    info: &mut ImageInfo,
) -> io::Result<()> {
    let Some(kind) = data.get(12..16) else {
        return Ok(());
    };
    let end = 12 + u64::from(u32::from_be_bytes(four_bytes(data, 8)));
    let mut region = 16..end;
    match kind {
        b"DJVU" => {
            page_dimensions(source, region, info).await?;
            info.frame_count = Some(1);
        }
        b"DJVM" => {
            let mut bundled = false;
            let mut pages = 0i64;
            while let Some(chunk) = next_chunk(source, &mut region).await? {
                match &chunk.id {
                    b"DIRM" => {
                        bundled = chunk.size > 0
                            && source
                                .field::<1>(chunk.start)
                                .await?
                                .is_some_and(|[flags]| flags & 0x80 != 0)
                    }
                    b"FORM" if source.field::<4>(chunk.start).await? == Some(*b"DJVU") => {
                        pages += 1;
                        if info.width.is_none() {
                            page_dimensions(
                                source,
                                chunk.start + 4..chunk.start + u64::from(chunk.size),
                                info,
                            )
                            .await?;
                        }
                    }
                    _ => {}
                }
            }
            if bundled && end <= source.length() {
                info.frame_count = positive(pages);
            }
        }
        _ => {}
    }
    Ok(())
}
