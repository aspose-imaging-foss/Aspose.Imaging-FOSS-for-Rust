use super::{positive, ByteOrder, ImageInfo, Source};
use std::collections::HashSet;

use std::io;

const MAX_IFDS: u32 = 65_536;

impl ByteOrder {
    async fn first_value(self, source: &mut impl Source, entry: &[u8]) -> io::Result<Option<u32>> {
        let size = match self.u16(&entry[2..]) {
            3 => 2,
            4 => 4,
            _ => return Ok(None),
        };
        let count = self.u32(&entry[4..]);
        if count == 0 {
            return Ok(None);
        }
        let field = &entry[8..12];
        let mut external = [0; 4];
        let bytes = if count <= 4 / size {
            field
        } else {
            if !source
                .read_at(self.u32(field).into(), &mut external[..size as usize])
                .await?
            {
                return Ok(None);
            }
            &external
        };
        let value = if size == 2 {
            u32::from(self.u16(bytes))
        } else {
            self.u32(bytes)
        };
        Ok(positive(value.into()))
    }
}

pub(super) async fn tiff(
    source: &mut impl Source,
    data: &[u8],
    info: &mut ImageInfo,
) -> io::Result<()> {
    let order = if data[0] == b'M' {
        ByteOrder::Big
    } else {
        ByteOrder::Little
    };
    // The reference zero-fills missing bytes in the first directory offset.
    let mut first_offset = [0; 4];
    let prefix = &data[4..data.len().min(8)];
    first_offset[..prefix.len()].copy_from_slice(prefix);

    let mut offset = order.u32(&first_offset);
    let mut visited = HashSet::new();
    let mut pages = 0;
    while offset != 0 && pages < MAX_IFDS && visited.insert(offset) {
        let pos = u64::from(offset);
        let Some(count) = source.field::<2>(pos).await? else {
            break;
        };
        let count = u64::from(order.u16(&count));
        if pages == 0 {
            for i in 0..count {
                let Some(entry) = source.field::<12>(pos + 2 + i * 12).await? else {
                    break;
                };
                let field = match order.u16(&entry) {
                    256 => &mut info.width,
                    257 => &mut info.height,
                    258 => &mut info.bit_depth,
                    _ => continue,
                };
                *field = order.first_value(source, &entry).await?;
            }
        }
        pages += 1;
        let Some(next) = source.field::<4>(pos + 2 + count * 12).await? else {
            break;
        };
        offset = order.u32(&next);
    }
    info.frame_count = positive(pages.into());
    Ok(())
}
