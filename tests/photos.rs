use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

fn expected(
    format: ImageFormat,
    width: Option<u32>,
    height: Option<u32>,
    bit_depth: Option<u32>,
    frame_count: Option<u32>,
) -> ImageInfo {
    ImageInfo {
        format,
        width,
        height,
        bit_depth,
        frame_count,
    }
}

#[test]
fn jpeg_start_of_frame_variants_and_deferred_height() {
    for marker in [
        0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf,
    ] {
        let mut data = [0xff, 0xd8, 0xff, marker, 0, 11, 12, 0x01, 0x23, 0x04, 0x56];
        assert_eq!(
            probe(&data),
            expected(
                ImageFormat::Jpeg,
                Some(0x456),
                Some(0x123),
                Some(12),
                Some(1)
            )
        );
        data[7..9].fill(0);
        assert_eq!(probe(&data).height, None);
        assert_eq!(probe(&data).width, Some(0x456));
        assert_eq!(
            probe(&data[..10]),
            expected(ImageFormat::Jpeg, None, None, None, None)
        );
    }
}

#[test]
fn jpeg_skips_segment_payloads_fill_and_standalone_markers() {
    let mut data = vec![0xff, 0xd8, 0xff, 0xe1, 0, 202];
    data.extend_from_slice(&[0xff, 0xc0, 0, 7, 1, 0, 1, 0, 1]); // SOF-like bytes inside APP1.
    data.resize(206, 0xff);
    for marker in [0xc4, 0xc8, 0xcc] {
        data.extend_from_slice(&[0xff, marker, 0, 4, 0xff, 0xc0]);
    }
    data.extend_from_slice(&[
        0x33, 0xff, 0xff, 0xd0, 0xff, 0x01, 0xff, 0xc2, 0, 7, 8, 0, 16, 0, 32,
    ]);
    assert_eq!(
        probe(&data),
        expected(ImageFormat::Jpeg, Some(32), Some(16), Some(8), Some(1))
    );
}

#[test]
fn jpeg_stops_before_scan_data_or_broken_segments() {
    for segment in [[0xda, 0, 2], [0xe1, 0, 1], [0xe1, 0, 0], [0xe1, 0xff, 0xff]] {
        let data = [
            b"\xff\xd8\xff".as_slice(),
            &segment,
            b"\xff\xc0\0\x07\x08\0\x01\0\x01",
        ]
        .concat();
        assert_eq!(
            probe(&data),
            expected(ImageFormat::Jpeg, None, None, None, None)
        );
    }
    assert_eq!(
        probe(b"\xff\xd8\xff\xff\xff"),
        expected(ImageFormat::Jpeg, None, None, None, None)
    );
}

const APNG: &[u8] = include_bytes!("fixtures/animation.png");
fn png(frames: Option<u32>) -> ImageInfo {
    expected(ImageFormat::Png, Some(12), Some(7), Some(8), frames)
}

#[test]
fn apng_reads_frame_count_separately_from_play_count_and_requires_crc_bytes() {
    let control = APNG.windows(4).position(|b| b == b"acTL").unwrap();
    assert_eq!(probe(APNG), png(Some(2)));
    assert_eq!(probe(&APNG[..control + 15]), png(None));
    assert_eq!(probe(&APNG[..control + 16]), png(Some(2)));
    for (value, frames) in [
        (0u32, None),
        (0x7fff_ffff, Some(0x7fff_ffff)),
        (0x8000_0000, None),
    ] {
        let mut copy = APNG.to_vec();
        copy[control + 4..control + 8].copy_from_slice(&value.to_be_bytes());
        assert_eq!(probe(&copy), png(frames));
    }
}

#[test]
fn png_ihdr_fields_have_independent_ranges_and_require_a_valid_header() {
    let mut header = APNG[..25].to_vec();
    let no_fields = expected(ImageFormat::Png, None, None, None, None);
    assert_eq!(probe(&header[..24]), no_fields);
    assert_eq!(probe(&header), png(None));
    header[16..20].copy_from_slice(&0x8000_0000u32.to_be_bytes());
    header[24] = 0;
    assert_eq!(
        probe(&header),
        expected(ImageFormat::Png, None, Some(7), None, None)
    );
    header[11] = 12;
    assert_eq!(probe(&header), no_fields);
    header[11] = 13;
    header[12] = b'i';
    assert_eq!(probe(&header), no_fields);
}

#[test]
fn png_walk_stops_at_first_idat_iend_or_invalid_chunk() {
    let ihdr = &APNG[..33];
    let idat = b"\0\0\0\x10IDAT";
    assert_eq!(probe(&[ihdr, idat, b"acTL"].concat()), png(Some(1)));
    for invalid in [
        b"\xff\xff\xff\xfftEXt".as_slice(),
        b"\0\0\0\0IEND\0\0\0\0",
        b"\0\0\0\x01acTL\0\0\0\0\0",
    ] {
        assert_eq!(probe(&[ihdr, invalid, idat].concat()), png(None));
    }
}
