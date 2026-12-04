use super::{ByteOrder, ImageInfo, Source};

use std::io;
use std::ops::Range;

const MAX_DATA_ELEMENTS: usize = 100_000;

#[derive(Clone, Copy)]
struct TransferSyntax {
    order: ByteOrder,
    implicit_vr: bool,
}

const EXPLICIT_LE: TransferSyntax = TransferSyntax {
    order: ByteOrder::Little,
    implicit_vr: false,
};

impl TransferSyntax {
    fn from_uid(uid: &[u8]) -> Self {
        let end = uid
            .iter()
            .rposition(|b| !matches!(b, 0 | b' '))
            .map_or(0, |i| i + 1);
        match &uid[..end] {
            b"1.2.840.10008.1.2" => Self {
                implicit_vr: true,
                ..EXPLICIT_LE
            },
            b"1.2.840.10008.1.2.2" => Self {
                order: ByteOrder::Big,
                ..EXPLICIT_LE
            },
            _ => EXPLICIT_LE,
        }
    }

    // Offset immediately follows the four-byte tag.
    async fn value(self, source: &mut impl Source, pos: u64) -> io::Result<Option<Range<u64>>> {
        let Some(header) = source.field::<4>(pos).await? else {
            return Ok(None);
        };
        let mut start = pos + 4;
        let length = if self.implicit_vr {
            self.order.u32(&header)
        } else if matches!(
            &header[..2],
            b"OB" | b"OW" | b"OF" | b"OD" | b"OL" | b"SQ" | b"UC" | b"UR" | b"UT" | b"UN"
        ) {
            let Some(length) = source.field::<4>(start).await? else {
                return Ok(None);
            };
            start += 4;
            self.order.u32(&length)
        } else {
            self.order.u16(&header[2..]).into()
        };
        if length == u32::MAX || u64::from(length) > source.length() - start {
            return Ok(None);
        }
        Ok(Some(start..start + u64::from(length)))
    }
}

async fn data_set(source: &mut impl Source) -> io::Result<Option<(TransferSyntax, u64)>> {
    let mut syntax = EXPLICIT_LE;
    let mut pos = 132;
    while let Some(tag) = source.field::<4>(pos).await? {
        if tag[..2] != [2, 0] {
            return Ok(Some((syntax, pos)));
        }
        let Some(value) = EXPLICIT_LE.value(source, pos + 4).await? else {
            break;
        };
        if tag[2..] == [0x10, 0] {
            let mut uid = [0; 64];
            let length = value.end - value.start;
            if length > 64
                || !source
                    .read_at(value.start, &mut uid[..length as usize])
                    .await?
            {
                break;
            }
            syntax = TransferSyntax::from_uid(&uid[..length as usize]);
        }
        pos = value.end;
    }
    Ok(None)
}

pub(super) async fn dicom(source: &mut impl Source, info: &mut ImageInfo) -> io::Result<()> {
    let Some((syntax, mut pos)) = data_set(source).await? else {
        return Ok(());
    };
    let mut rows = None;
    let mut columns = None;
    let mut bits = None;

    for _ in 0..MAX_DATA_ELEMENTS {
        let Some(tag) = source.field::<4>(pos).await? else {
            break;
        };
        let group = syntax.order.u16(&tag);
        let element = syntax.order.u16(&tag[2..]);
        if (group, element) == (0x7fe0, 0x0010) {
            break;
        }
        let Some(value) = syntax.value(source, pos + 4).await? else {
            break;
        };
        pos = value.end;
        if group == 0x0028 && value.end - value.start == 2 {
            let field = match element {
                0x0010 => &mut rows,
                0x0011 => &mut columns,
                0x0100 => &mut bits,
                _ => continue,
            };
            let Some(bytes) = source.field::<2>(value.start).await? else {
                break;
            };
            *field = Some(u32::from(syntax.order.u16(&bytes)));
            // Zero counts as a field encountered, but is reported as unknown.
            if rows.is_some() && columns.is_some() && bits.is_some() {
                break;
            }
        }
    }

    info.width = columns.filter(|&n| n > 0);
    info.height = rows.filter(|&n| n > 0);
    info.bit_depth = bits.filter(|&n| n > 0);
    Ok(())
}
