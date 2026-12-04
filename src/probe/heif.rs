use super::{positive, ByteOrder::Big, ImageInfo};

const MAX_PROPERTY_INDEX: usize = 0x7fff;
const MAX_IPMA_BYTES: usize = 1024 * 1024;

type Dimensions = (u32, u32);

fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let header = bytes.get(..8)?;
        let (size, header_len) = match Big.u32(header) {
            0 => (bytes.len() as u64, 8),
            1 => {
                let size = u64::from_be_bytes(bytes.get(8..16)?.try_into().ok()?);
                (size, 16)
            }
            size => (u64::from(size), 8),
        };
        if size < header_len as u64 {
            return None;
        }
        let end = size.min(bytes.len() as u64) as usize;
        let (current, rest) = bytes.split_at(end);
        bytes = rest;
        Some((&header[4..], &current[header_len..]))
    })
}

fn child<'a>(bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(bytes)
        .find(|(id, _)| id == kind)
        .map(|(_, payload)| payload)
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

fn primary_item(meta: &[u8]) -> Option<u32> {
    let pitm = child(meta, b"pitm")?;
    if pitm.len() > 64 {
        return None;
    }
    let (header, rest) = pitm.split_at_checked(4)?;
    Some(item_id(header[0], rest)?.0)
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

fn dimensions(data: &[u8]) -> Option<Dimensions> {
    let meta = child(data, b"meta")?.get(4..)?;
    let iprp = child(meta, b"iprp")?;
    let properties = child(iprp, b"ipco")?;
    let sizes: Vec<_> = boxes(properties)
        .take(MAX_PROPERTY_INDEX)
        .enumerate()
        .filter(|(_, (kind, payload))| *kind == b"ispe" && (12..=64).contains(&payload.len()))
        .map(|(index, (_, payload))| (index + 1, (Big.u32(&payload[4..]), Big.u32(&payload[8..]))))
        .collect();
    if sizes.is_empty() {
        return None;
    }

    if let Some(primary) = primary_item(meta) {
        let mut associations = boxes(iprp).filter(|(kind, _)| *kind == b"ipma");
        if let Some(size) =
            associations.find_map(|(_, payload)| associated_size(payload, primary, &sizes))
        {
            return Some(size);
        }
    }
    sizes
        .into_iter()
        .map(|(_, size)| size)
        .max_by_key(|&(w, h)| u64::from(w) * u64::from(h))
}

pub(super) fn heif(data: &[u8], info: &mut ImageInfo) {
    if let Some((width, height)) = dimensions(data) {
        info.width = positive(width.into());
        info.height = positive(height.into());
    }
}
