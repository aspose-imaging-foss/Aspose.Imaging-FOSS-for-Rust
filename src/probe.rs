mod animation;
mod dicom;
mod djvu;
mod heif;
mod photos;
mod tiff;

use crate::{detect_format, input::Source, ImageFormat, SIGNATURE_LEN};
use std::io;

/// Image header metadata. Each numeric field is independently optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: ImageFormat,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bit_depth: Option<u32>,
    pub frame_count: Option<u32>,
}

// Match the positive signed 32-bit range of the C# metadata fields.
fn positive(value: i64) -> Option<u32> {
    (1..=i64::from(i32::MAX))
        .contains(&value)
        .then_some(value as u32)
}

fn le_u16(data: &[u8], pos: usize) -> u16 {
    u16::from_le_bytes([data[pos], data[pos + 1]])
}

fn four_bytes(data: &[u8], pos: usize) -> [u8; 4] {
    [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]
}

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
}

/// Read dimensions, bit depth and frame count when available from a supported header.
///
/// ```
/// use aspose_imaging_foss::{probe, ImageFormat};
/// let icon = probe(&[0, 0, 1, 0, 3, 0, 0, 32, 0, 0, 1, 0, 32, 0]);
/// assert_eq!(icon.format, ImageFormat::Ico);
/// assert_eq!((icon.width, icon.height, icon.frame_count), (Some(256), Some(32), Some(3)));
/// ```
pub fn probe(mut data: &[u8]) -> ImageInfo {
    let header = &data[..data.len().min(SIGNATURE_LEN)];
    crate::input::complete_sync(parse(&mut data, header))
        .expect("reading a byte slice cannot produce an I/O error")
}

pub(crate) async fn parse(source: &mut impl Source, data: &[u8]) -> io::Result<ImageInfo> {
    let mut info = ImageInfo {
        format: detect_format(data),
        width: None,
        height: None,
        bit_depth: None,
        frame_count: None,
    };
    match info.format {
        ImageFormat::Avif | ImageFormat::Heic => heif::heif(source, &mut info).await?,
        ImageFormat::Dicom => dicom::dicom(source, &mut info).await?,
        ImageFormat::Tiff => tiff::tiff(source, data, &mut info).await?,
        ImageFormat::DjVu => djvu::djvu(source, data, &mut info).await?,
        ImageFormat::Gif => animation::gif(source, data, &mut info).await?,
        ImageFormat::WebP => animation::webp(source, data, &mut info).await?,
        ImageFormat::Jpeg => photos::jpeg(source, &mut info).await?,
        ImageFormat::Png => photos::png(source, data, &mut info).await?,
        // Detection already validated the complete little-endian DIB size at 14.
        ImageFormat::Bmp if data[14] == 12 && data.len() >= 26 => {
            info.width = positive(le_u16(data, 18).into());
            info.height = positive(le_u16(data, 20).into());
            info.bit_depth = positive(le_u16(data, 24).into());
            info.frame_count = Some(1);
        }
        ImageFormat::Bmp if data.len() >= 30 => {
            let width = i32::from_le_bytes(four_bytes(data, 18));
            let height = i32::from_le_bytes(four_bytes(data, 22));
            info.width = positive(width.into());
            info.height = positive(i64::from(height).abs());
            info.bit_depth = positive(le_u16(data, 28).into());
            info.frame_count = Some(1);
        }
        ImageFormat::Ico if data.len() >= 14 => {
            let count = le_u16(data, 4);
            if count > 0 {
                let dimension = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
                info.width = Some(dimension(data[6]));
                info.height = Some(dimension(data[7]));
                info.bit_depth = positive(le_u16(data, 12).into());
                info.frame_count = Some(count.into());
            }
        }
        ImageFormat::Psd if data.len() >= 24 => {
            info.width = positive(u32::from_be_bytes(four_bytes(data, 18)).into());
            info.height = positive(u32::from_be_bytes(four_bytes(data, 14)).into());
            info.bit_depth = positive(u16::from_be_bytes([data[22], data[23]]).into());
            info.frame_count = Some(1);
        }
        ImageFormat::Emf => {
            // Detection requires 44 bytes. Both endpoints of the bounds are inclusive.
            let coord = |pos| i64::from(i32::from_le_bytes(four_bytes(data, pos)));
            info.width = positive(coord(16) - coord(8) + 1);
            info.height = positive(coord(20) - coord(12) + 1);
            info.frame_count = Some(1);
        }
        ImageFormat::Wmf if data.len() >= 16 && data.starts_with(b"\x9a\xc6\xcd\xd7") => {
            let inch = i64::from(le_u16(data, 14));
            if inch > 0 {
                let coord = |pos: usize| i64::from(i16::from_le_bytes([data[pos], data[pos + 1]]));
                info.width = positive((coord(10) - coord(6)).abs() * 96 / inch);
                info.height = positive((coord(12) - coord(8)).abs() * 96 / inch);
                info.frame_count = Some(1);
            }
        }
        _ => {}
    }
    Ok(info)
}
