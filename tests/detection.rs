use aspose_imaging_foss::{detect_format, ImageFormat};
use ImageFormat::*;

fn bmp(size: u32) -> Vec<u8> {
    let mut data = vec![0; 18];
    data[..2].copy_from_slice(b"BM");
    data[14..].copy_from_slice(&size.to_le_bytes());
    data
}

fn brands(major: &[u8; 4], compatible: &[u8], size: u32) -> Vec<u8> {
    [
        size.to_be_bytes().as_slice(),
        b"ftyp",
        major,
        &[0; 4],
        compatible,
    ]
    .concat()
}

#[test]
fn all_signatures_and_every_shorter_prefix() {
    let mut emf = [0; 44];
    emf[0] = 1;
    emf[40..].copy_from_slice(b" EMF");
    let mut dicom = [0; 132];
    dicom[128..].copy_from_slice(b"DICM");
    let bitmap = bmp(40);
    let cases: &[(ImageFormat, &[u8])] = &[
        (Png, b"\x89PNG\r\n\x1a\n"),
        (Jpeg, b"\xff\xd8\xff"),
        (Gif, b"GIF87a"),
        (Gif, b"GIF89a"),
        (Bmp, &bitmap),
        (WebP, b"RIFF1234WEBP"),
        (Ico, b"\0\0\x01\0"),
        (Tiff, b"II*\0"),
        (Tiff, b"MM\0*"),
        (Psd, b"8BPS"),
        (Emf, &emf),
        (Wmf, b"\x9a\xc6\xcd\xd7\0\0"),
        (Wmf, b"\x02\0\x09\0\0\x03"),
        (Dicom, &dicom),
        (DjVu, b"AT&TFORM"),
        (Avif, b"\0\0\0\x10ftypavif"),
        (Heic, b"\0\0\0\x10ftypheic"),
    ];
    for &(format, header) in cases {
        assert_eq!(detect_format(header), format);
        for n in 0..header.len() {
            assert_eq!(
                detect_format(&header[..n]),
                Unknown,
                "{format:?} prefix {n}"
            );
        }
    }
}

#[test]
fn lookalikes_require_a_complete_matching_header() {
    for n in [12, 16, 17, 40, 64, 108, 124] {
        assert_eq!(detect_format(&bmp(n)), Bmp);
    }
    for n in [0, 13, 15, 65, 107, 125, 0x1000c] {
        assert_eq!(detect_format(&bmp(n)), Unknown);
    }
    for bytes in [
        b"\x03\0\x09\0\0\x01".as_slice(),
        b"\x01\0\x08\0\0\x01",
        b"\x01\0\x09\0\0\x02",
        b"RIFF1234WAVE",
    ] {
        assert_eq!(detect_format(bytes), Unknown);
    }
}

#[test]
fn ambiguous_inputs_follow_handler_order() {
    let mut data = [0; 132];
    data[128..].copy_from_slice(b"DICM");
    data[..8].copy_from_slice(b"AT&TFORM");
    assert_eq!(detect_format(&data), Dicom);
    data[..6].copy_from_slice(b"GIF89a");
    assert_eq!(detect_format(&data), Gif);
    assert_eq!(detect_format(&data[1..]), Unknown);
}

#[test]
fn codec_brands_and_generic_heif_brands() {
    for major in [
        b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"hevm", b"hevs",
    ] {
        assert_eq!(detect_format(&brands(major, b"avif", 20)), Heic);
    }
    for major in [b"mif1", b"mif2"] {
        assert_eq!(detect_format(&brands(major, b"heic", 20)), Heic);
        assert_eq!(detect_format(&brands(major, b"avis", 20)), Avif);
    }
    assert_eq!(detect_format(&brands(b"isom", b"heic", 20)), Unknown);
}

#[test]
fn compatible_brands_only_count_inside_the_box_and_signature_window() {
    for size in [0, 20, u32::MAX] {
        assert_eq!(detect_format(&brands(b"isom", b"avif", size)), Avif);
    }
    for size in [1, 12, 16, 19] {
        assert_eq!(detect_format(&brands(b"isom", b"avif", size)), Unknown);
    }
    assert_eq!(detect_format(&brands(b"isom", b"xavifxxx", 24)), Unknown);
    for (offset, expected) in [(128, Avif), (132, Unknown)] {
        let mut data = brands(b"isom", b"", 0);
        data.resize(offset, 0);
        data.extend_from_slice(b"avif");
        assert_eq!(detect_format(&data), expected);
    }
}
