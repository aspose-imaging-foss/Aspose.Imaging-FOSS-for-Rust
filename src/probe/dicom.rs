use super::{ByteOrder, ImageInfo};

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

    // Input begins immediately after the four-byte tag.
    fn value(self, bytes: &[u8]) -> Option<(&[u8], &[u8])> {
        let (header, mut rest) = bytes.split_at_checked(4)?;
        let length = if self.implicit_vr {
            self.order.u32(header)
        } else if matches!(
            &header[..2],
            b"OB" | b"OW" | b"OF" | b"OD" | b"OL" | b"SQ" | b"UC" | b"UR" | b"UT" | b"UN"
        ) {
            let (length, payload) = rest.split_at_checked(4)?;
            rest = payload;
            self.order.u32(length)
        } else {
            self.order.u16(&header[2..]).into()
        };
        if length == u32::MAX {
            return None;
        }
        rest.split_at_checked(usize::try_from(length).ok()?)
    }
}

fn data_set(mut bytes: &[u8]) -> Option<(TransferSyntax, &[u8])> {
    let mut syntax = EXPLICIT_LE;
    // File Meta Information always uses explicit VR little endian.
    while bytes.starts_with(&[2, 0]) {
        let (tag, body) = bytes.split_at_checked(4)?;
        let (value, rest) = EXPLICIT_LE.value(body)?;
        if tag[2..] == [0x10, 0] {
            if value.len() > 64 {
                return None;
            }
            syntax = TransferSyntax::from_uid(value);
        }
        bytes = rest;
    }
    Some((syntax, bytes))
}

pub(super) fn dicom(data: &[u8], info: &mut ImageInfo) {
    let Some((syntax, mut bytes)) = data_set(&data[132..]) else {
        return;
    };
    let mut rows = None;
    let mut columns = None;
    let mut bits = None;

    for _ in 0..MAX_DATA_ELEMENTS {
        let Some((tag, body)) = bytes.split_at_checked(4) else {
            break;
        };
        let group = syntax.order.u16(tag);
        let element = syntax.order.u16(&tag[2..]);
        if (group, element) == (0x7fe0, 0x0010) {
            break;
        }
        let Some((value, rest)) = syntax.value(body) else {
            break;
        };
        bytes = rest;
        if group == 0x0028 && value.len() == 2 {
            let field = match element {
                0x0010 => &mut rows,
                0x0011 => &mut columns,
                0x0100 => &mut bits,
                _ => continue,
            };
            *field = Some(u32::from(syntax.order.u16(value)));
            // Zero counts as a field encountered, but is reported as unknown.
            if rows.is_some() && columns.is_some() && bits.is_some() {
                break;
            }
        }
    }

    info.width = columns.filter(|&n| n > 0);
    info.height = rows.filter(|&n| n > 0);
    info.bit_depth = bits.filter(|&n| n > 0);
}
