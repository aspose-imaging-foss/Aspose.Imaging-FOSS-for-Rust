use super::{four_bytes, positive, ImageInfo};
use std::collections::HashSet;

const MAX_IFDS: u32 = 65_536;

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

impl ByteOrder {
    fn u16(self, bytes: &[u8]) -> u16 {
        let pair = [bytes[0], bytes[1]];
        match self {
            Self::Little => u16::from_le_bytes(pair),
            Self::Big => u16::from_be_bytes(pair),
        }
    }

    fn u32(self, bytes: &[u8]) -> u32 {
        match self {
            Self::Little => u32::from_le_bytes(four_bytes(bytes, 0)),
            Self::Big => u32::from_be_bytes(four_bytes(bytes, 0)),
        }
    }

    fn first_value(self, data: &[u8], entry: &[u8]) -> Option<u32> {
        let size = match self.u16(&entry[2..]) {
            3 => 2,
            4 => 4,
            _ => return None,
        };
        let count = self.u32(&entry[4..]);
        if count == 0 {
            return None;
        }
        let field = &entry[8..12];
        let bytes = if count <= 4 / size {
            field
        } else {
            data.get(self.u32(field) as usize..)?.get(..size as usize)?
        };
        let value = if size == 2 {
            u32::from(self.u16(bytes))
        } else {
            self.u32(bytes)
        };
        positive(value.into())
    }
}

pub(super) fn tiff(data: &[u8], info: &mut ImageInfo) {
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
        let Some(directory) = data.get(offset as usize..).filter(|d| d.len() >= 2) else {
            break;
        };
        let entries = &directory[2..];
        let table_len = usize::from(order.u16(directory)) * 12;
        if pages == 0 {
            for entry in entries[..table_len.min(entries.len())].chunks_exact(12) {
                let field = match order.u16(entry) {
                    256 => &mut info.width,
                    257 => &mut info.height,
                    258 => &mut info.bit_depth,
                    _ => continue,
                };
                *field = order.first_value(data, entry);
            }
        }
        pages += 1;
        let Some(next) = entries.get(table_len..table_len + 4) else {
            break;
        };
        offset = order.u32(next);
    }
    info.frame_count = positive(pages.into());
}
