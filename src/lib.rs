//! Identify image formats and read metadata from their binary headers.

#[cfg(feature = "async")]
mod async_input;
#[cfg(feature = "async")]
pub use async_input::{
    detect_format_file_async, detect_format_reader_async, detect_format_seekable_async,
    probe_file_async, probe_reader_async, probe_seekable_async,
};

mod input;
mod probe;
pub use input::{
    detect_format_file, detect_format_reader, detect_format_seekable, probe_file, probe_reader,
    probe_seekable,
};

const SIGNATURE_LEN: usize = 132;
pub use probe::{probe, ImageInfo};

/// A recognized image container. APNG uses the PNG signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Unknown,
    Png,
    Jpeg,
    Gif,
    Bmp,
    WebP,
    Ico,
    Tiff,
    Psd,
    Emf,
    Wmf,
    Dicom,
    DjVu,
    Avif,
    Heic,
}

/// Identify the container using at most the first 132 bytes of the supplied slice.
///
/// Returns [`ImageFormat::Unknown`] when no complete signature matches.
///
/// ```
/// use aspose_imaging_foss::{detect_format, ImageFormat};
/// assert_eq!(detect_format(b"GIF89a"), ImageFormat::Gif);
/// assert_eq!(detect_format(b"GIF89"), ImageFormat::Unknown);
/// ```
pub fn detect_format(data: &[u8]) -> ImageFormat {
    let header = &data[..data.len().min(SIGNATURE_LEN)];
    // The C# handlers are ordered: an earlier signature wins on ambiguous input.
    if header.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if header.starts_with(b"\xff\xd8\xff") {
        ImageFormat::Jpeg
    } else if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        ImageFormat::Gif
    } else if header.starts_with(b"BM")
        && matches!(
            header.get(14..18),
            Some([12 | 16..=64 | 108 | 124, 0, 0, 0])
        )
    {
        ImageFormat::Bmp
    } else if header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WEBP") {
        ImageFormat::WebP
    } else if header.starts_with(b"\0\0\x01\0") {
        ImageFormat::Ico
    } else if header.starts_with(b"II*\0") || header.starts_with(b"MM\0*") {
        ImageFormat::Tiff
    } else if header.starts_with(b"8BPS") {
        ImageFormat::Psd
    } else if header.starts_with(b"\x01\0\0\0") && header.get(40..44) == Some(b" EMF") {
        ImageFormat::Emf
    } else if matches!(
        header.get(..6),
        Some([0x9a, 0xc6, 0xcd, 0xd7, _, _] | [1 | 2, 0, 9, 0, 0, 1 | 3])
    ) {
        ImageFormat::Wmf
    } else if header.get(128..132) == Some(b"DICM") {
        ImageFormat::Dicom
    } else if header.starts_with(b"AT&TFORM") {
        ImageFormat::DjVu
    } else {
        file_type(header)
    }
}

fn file_type(header: &[u8]) -> ImageFormat {
    let [a, b, c, d, b'f', b't', b'y', b'p', rest @ ..] = header else {
        return ImageFormat::Unknown;
    };
    let Some(major) = rest.get(..4) else {
        return ImageFormat::Unknown;
    };
    match major {
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"hevm" | b"hevs" => {
            return ImageFormat::Heic
        }
        b"avif" | b"avis" => return ImageFormat::Avif,
        _ => {}
    }

    let size = u32::from_be_bytes([*a, *b, *c, *d]);
    let end = if size == 0 {
        header.len()
    } else {
        size.min(header.len() as u32) as usize
    };
    let mut brands = header.get(16..end).unwrap_or_default();
    while let Some((brand, rest)) = brands.split_first_chunk::<4>() {
        if matches!(brand, b"avif" | b"avis") {
            return ImageFormat::Avif;
        }
        brands = rest;
    }
    if matches!(major, b"mif1" | b"mif2") {
        ImageFormat::Heic
    } else {
        ImageFormat::Unknown
    }
}
