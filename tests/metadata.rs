use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

fn empty(format: ImageFormat) -> ImageInfo {
    ImageInfo {
        format,
        width: None,
        height: None,
        bit_depth: None,
        frame_count: None,
    }
}

#[test]
fn bmp_core_and_top_down_headers() {
    let mut data = [0; 30];
    data[..2].copy_from_slice(b"BM");
    data[14] = 12;
    data[18..20].copy_from_slice(&65535u16.to_le_bytes());
    data[20..22].copy_from_slice(&513u16.to_le_bytes());
    data[24] = 8;
    assert_eq!(probe(&data[..25]), empty(ImageFormat::Bmp));
    assert_eq!(
        probe(&data[..26]),
        ImageInfo {
            format: ImageFormat::Bmp,
            width: Some(65535),
            height: Some(513),
            bit_depth: Some(8),
            frame_count: Some(1)
        }
    );
    for size in [16, 40, 52, 56, 64, 108, 124] {
        data[14] = size;
        data[18..22].copy_from_slice(&320i32.to_le_bytes());
        data[22..26].copy_from_slice(&(-240i32).to_le_bytes());
        data[28] = 24;
        assert_eq!(probe(&data[..29]), empty(ImageFormat::Bmp));
        assert_eq!(
            probe(&data),
            ImageInfo {
                format: ImageFormat::Bmp,
                width: Some(320),
                height: Some(240),
                bit_depth: Some(24),
                frame_count: Some(1)
            }
        );
    }
    data[18..22].copy_from_slice(&(-1i32).to_le_bytes());
    data[22..26].copy_from_slice(&i32::MIN.to_le_bytes());
    data[28] = 0;
    assert_eq!(
        probe(&data),
        ImageInfo {
            frame_count: Some(1),
            ..empty(ImageFormat::Bmp)
        }
    );
}

#[test]
fn ico_uses_the_first_entry_and_the_directory_count() {
    let mut data = [0, 0, 1, 0, 2, 1, 32, 0, 0, 0, 1, 0, 0, 0];
    assert_eq!(probe(&data[..13]), empty(ImageFormat::Ico));
    assert_eq!(
        probe(&data),
        ImageInfo {
            width: Some(32),
            height: Some(256),
            frame_count: Some(258),
            ..empty(ImageFormat::Ico)
        }
    );
    data[4..6].fill(0);
    assert_eq!(probe(&data), empty(ImageFormat::Ico));
}

#[test]
fn psd_reads_big_endian_fields_independently() {
    let mut data = [0; 24];
    data[..4].copy_from_slice(b"8BPS");
    data[14..18].copy_from_slice(&70000u32.to_be_bytes());
    data[18..22].copy_from_slice(&0x80000000u32.to_be_bytes());
    data[23] = 16;
    assert_eq!(probe(&data[..23]), empty(ImageFormat::Psd));
    assert_eq!(
        probe(&data),
        ImageInfo {
            height: Some(70000),
            bit_depth: Some(16),
            frame_count: Some(1),
            ..empty(ImageFormat::Psd)
        }
    );
}

#[test]
fn emf_inclusive_bounds_are_computed_without_signed_overflow() {
    let mut data = [0; 44];
    data[0] = 1;
    data[40..].copy_from_slice(b" EMF");
    data[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
    data[16..20].copy_from_slice(&i32::MAX.to_le_bytes());
    assert_eq!(probe(&data[..43]), empty(ImageFormat::Unknown));
    assert_eq!(
        probe(&data),
        ImageInfo {
            height: Some(1),
            frame_count: Some(1),
            ..empty(ImageFormat::Emf)
        }
    );
    data[8..12].copy_from_slice(&(-4i32).to_le_bytes());
    data[16..20].copy_from_slice(&6i32.to_le_bytes());
    assert_eq!(probe(&data).width, Some(11));
}

#[test]
fn wmf_scales_flipped_bounds_and_checks_units_per_inch() {
    let mut data = [0; 16];
    data[..4].copy_from_slice(b"\x9a\xc6\xcd\xd7");
    data[6..8].copy_from_slice(&100i16.to_le_bytes());
    data[10..12].copy_from_slice(&(-202i16).to_le_bytes());
    data[12..14].copy_from_slice(&14i16.to_le_bytes());
    assert_eq!(probe(&data), empty(ImageFormat::Wmf));
    data[14..16].copy_from_slice(&1440u16.to_le_bytes());
    assert_eq!(probe(&data[..15]), empty(ImageFormat::Wmf));
    assert_eq!(
        probe(&data),
        ImageInfo {
            width: Some(20),
            frame_count: Some(1),
            ..empty(ImageFormat::Wmf)
        }
    );
    data[..6].copy_from_slice(&[1, 0, 9, 0, 0, 3]);
    assert_eq!(probe(&data), empty(ImageFormat::Wmf));
}

#[test]
fn other_formats_keep_their_identity() {
    assert_eq!(probe(b"GIF89a"), empty(ImageFormat::Gif));
    assert_eq!(probe(&[]), empty(ImageFormat::Unknown));
}
