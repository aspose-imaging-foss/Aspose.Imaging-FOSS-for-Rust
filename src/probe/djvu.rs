use super::{four_bytes, positive, ImageInfo};

// A chunk header must fit within its parent. Its metadata can be readable even
// when the declared payload or the parent FORM is truncated.
fn chunks(mut bytes: &[u8], mut remaining: u32) -> impl Iterator<Item = (&[u8], u32, &[u8])> {
    std::iter::from_fn(move || {
        if remaining < 8 || bytes.len() < 8 {
            return None;
        }
        let id = &bytes[..4];
        let size = u32::from_be_bytes(four_bytes(bytes, 4));
        let payload = &bytes[8..];
        let advance = 8 + u64::from(size) + u64::from(size % 2);
        if size == 0 || advance > u64::from(remaining) || advance > bytes.len() as u64 {
            remaining = 0;
        } else {
            remaining -= advance as u32;
            bytes = &bytes[advance as usize..];
        }
        Some((id, size, payload))
    })
}

fn page_dimensions(bytes: &[u8], remaining: u32) -> (Option<u32>, Option<u32>) {
    for (id, size, payload) in chunks(bytes, remaining) {
        if id == b"INFO" && size >= 4 {
            if let [a, b, c, d, ..] = *payload {
                return (
                    positive(u16::from_be_bytes([a, b]).into()),
                    positive(u16::from_be_bytes([c, d]).into()),
                );
            }
            break;
        }
    }
    (None, None)
}

pub(super) fn djvu(data: &[u8], info: &mut ImageInfo) {
    let Some(kind) = data.get(12..16) else { return };
    let form_size = u32::from_be_bytes(four_bytes(data, 8));
    let remaining = form_size.saturating_sub(4);
    match kind {
        b"DJVU" => {
            (info.width, info.height) = page_dimensions(&data[16..], remaining);
            info.frame_count = Some(1);
        }
        b"DJVM" => {
            let mut bundled = false;
            let mut pages = 0i64;
            for (id, size, payload) in chunks(&data[16..], remaining) {
                match id {
                    b"DIRM" => {
                        bundled = size > 0 && payload.first().is_some_and(|flags| flags & 0x80 != 0)
                    }
                    b"FORM" if payload.starts_with(b"DJVU") => {
                        pages += 1;
                        if info.width.is_none() {
                            (info.width, info.height) =
                                page_dimensions(&payload[4..], size.saturating_sub(4));
                        }
                    }
                    _ => {}
                }
            }
            if bundled && u64::from(form_size) <= (data.len() - 12) as u64 {
                info.frame_count = positive(pages);
            }
        }
        _ => {}
    }
}
