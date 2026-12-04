use super::{positive, ByteOrder::Big, ImageInfo, Source};

use std::io;
use std::ops::Range;

const MAX_PROPERTY_INDEX: usize = 0x7fff;
const MAX_IPMA_BYTES: usize = 1024 * 1024;

type Dimensions = (u32, u32);

struct IsoBox {
    kind: [u8; 4],
    payload: Range<u64>,
}

async fn next_box(source: &mut impl Source, region: &mut Range<u64>) -> io::Result<Option<IsoBox>> {
    let remaining = region.end.saturating_sub(region.start);
    if remaining < 8 {
        return Ok(None);
    }
    let Some(header) = source.field::<8>(region.start).await? else {
        return Ok(None);
    };
    let (size, header_len) = match Big.u32(&header) {
        0 => (remaining, 8),
        1 if remaining >= 16 => {
            let Some(size) = source.field(region.start + 8).await? else {
                return Ok(None);
            };
            (u64::from_be_bytes(size), 16)
        }
        size => (u64::from(size), 8),
    };
    if size < header_len {
        return Ok(None);
    }
    let end = region.start + size.min(remaining);
    let payload = region.start + header_len..end;
    region.start = end;
    Ok(Some(IsoBox {
        kind: super::four_bytes(&header, 4),
        payload,
    }))
}

async fn child(
    source: &mut impl Source,
    mut region: Range<u64>,
    kind: &[u8; 4],
) -> io::Result<Option<Range<u64>>> {
    while let Some(child) = next_box(source, &mut region).await? {
        if &child.kind == kind {
            return Ok(Some(child.payload));
        }
    }
    Ok(None)
}

fn item_id(version: u8, bytes: &[u8]) -> Option<(u32, &[u8])> {
    if version == 0 {
        let (id, rest) = bytes.split_at_checked(2)?;
        Some((Big.u16(id).into(), rest))
    } else {
        let (id, rest) = bytes.split_at_checked(4)?;
        Some((Big.u32(id), rest))
    }
}

async fn primary_item(source: &mut impl Source, meta: Range<u64>) -> io::Result<Option<u32>> {
    let Some(pitm) = child(source, meta, b"pitm").await? else {
        return Ok(None);
    };
    let len = pitm.end - pitm.start;
    if !(6..=64).contains(&len) {
        return Ok(None);
    }
    let mut bytes = [0; 8];
    let field = &mut bytes[..len.min(8) as usize];
    if !source.read_at(pitm.start, field).await? {
        return Ok(None);
    }
    Ok(item_id(field[0], &field[4..]).map(|(id, _)| id))
}

// Property indices include non-ispe children and start at one. The list of
// dimensions stays sorted by index, so associations can be looked up directly.
fn associated_size(ipma: &[u8], primary: u32, sizes: &[(usize, Dimensions)]) -> Option<Dimensions> {
    if ipma.len() > MAX_IPMA_BYTES {
        return None;
    }
    let (header, mut entries) = ipma.split_at_checked(8)?;
    let index_bytes = if header[3] & 1 == 0 { 1 } else { 2 };
    for _ in 0..Big.u32(&header[4..]) {
        let (id, rest) = item_id(header[0], entries)?;
        let (&count, rest) = rest.split_first()?;
        let (indices, next) = rest.split_at_checked(usize::from(count) * index_bytes)?;
        entries = next;
        if id == primary {
            return indices.chunks_exact(index_bytes).find_map(|index| {
                let number = if index_bytes == 1 {
                    usize::from(index[0] & 0x7f)
                } else {
                    usize::from(Big.u16(index) & 0x7fff)
                };
                sizes
                    .binary_search_by_key(&number, |&(i, _)| i)
                    .ok()
                    .map(|pos| sizes[pos].1)
            });
        }
    }
    None
}

async fn dimensions(source: &mut impl Source) -> io::Result<Option<Dimensions>> {
    let Some(mut meta) = child(source, 0..source.length(), b"meta").await? else {
        return Ok(None);
    };
    meta.start = meta.start.saturating_add(4);
    let Some(iprp) = child(source, meta.clone(), b"iprp").await? else {
        return Ok(None);
    };
    let Some(mut properties) = child(source, iprp.clone(), b"ipco").await? else {
        return Ok(None);
    };
    let mut sizes = Vec::new();
    for index in 1..=MAX_PROPERTY_INDEX {
        let Some(property) = next_box(source, &mut properties).await? else {
            break;
        };
        let p = property.payload;
        if &property.kind == b"ispe" && (12..=64).contains(&(p.end - p.start)) {
            if let Some(size) = source.field::<8>(p.start + 4).await? {
                sizes.push((index, (Big.u32(&size), Big.u32(&size[4..]))));
            }
        }
    }
    if sizes.is_empty() {
        return Ok(None);
    }

    if let Some(primary) = primary_item(source, meta).await? {
        let mut children = iprp;
        while let Some(property) = next_box(source, &mut children).await? {
            let p = property.payload;
            let length = p.end - p.start;
            if &property.kind == b"ipma" && length <= MAX_IPMA_BYTES as u64 {
                let mut data = vec![0; length as usize];
                if source.read_at(p.start, &mut data).await? {
                    if let Some(size) = associated_size(&data, primary, &sizes) {
                        return Ok(Some(size));
                    }
                }
            }
        }
    }
    Ok(sizes
        .into_iter()
        .map(|(_, size)| size)
        .max_by_key(|&(w, h)| u64::from(w) * u64::from(h)))
}

pub(super) async fn heif(source: &mut impl Source, info: &mut ImageInfo) -> io::Result<()> {
    if let Some((width, height)) = dimensions(source).await? {
        info.width = positive(width.into());
        info.height = positive(height.into());
    }
    Ok(())
}
