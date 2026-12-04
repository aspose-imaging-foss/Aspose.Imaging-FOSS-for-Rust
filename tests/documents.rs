use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

#[test]
fn tiff_reads_inline_and_offset_values_in_both_byte_orders() {
    // LONG width, two inline SHORT heights, three out-of-line SHORT depths.
    let little = b"II*\0\x08\0\0\0\x03\0\
        \0\x01\x04\0\x01\0\0\0\x70\x11\x01\0\
        \x01\x01\x03\0\x02\0\0\0\x34\x12\xff\xff\
        \x02\x01\x03\0\x03\0\0\0\x32\0\0\0\
        \0\0\0\0\x10\0\x08\0\x08\0";
    let big = b"MM\0*\0\0\0\x08\0\x03\
        \x01\0\0\x04\0\0\0\x01\0\x01\x11\x70\
        \x01\x01\0\x03\0\0\0\x02\x12\x34\xff\xff\
        \x01\x02\0\x03\0\0\0\x03\0\0\0\x32\
        \0\0\0\0\0\x10\0\x08\0\x08";
    let expected = ImageInfo {
        format: ImageFormat::Tiff,
        width: Some(70000),
        height: Some(0x1234),
        bit_depth: Some(16),
        frame_count: Some(1),
    };
    for bytes in [little, big] {
        assert_eq!(probe(bytes), expected);
        assert_eq!(probe(&bytes[..52]), expected);
        assert_eq!(
            probe(&bytes[..51]),
            ImageInfo {
                bit_depth: None,
                ..expected
            }
        );
        assert_eq!(
            probe(&bytes[..33]),
            ImageInfo {
                height: None,
                bit_depth: None,
                ..expected
            }
        );
    }
}

#[test]
fn tiff_validates_value_types_counts_and_offsets() {
    let mut data =
        b"II*\0\x08\0\0\0\x01\0\0\x01\x04\0\x02\0\0\0\x1a\0\0\0\0\0\0\0\x40\xe2\x01\0".to_vec();
    assert_eq!(probe(&data).width, Some(123456)); // Out-of-line LONG.
    for (kind, count, field) in [
        (2u16, 1u32, 8u32),
        (4, 0, 1),
        (4, 1, 0x80000000),
        (3, u32::MAX, u32::MAX),
    ] {
        data[12..14].copy_from_slice(&kind.to_le_bytes());
        data[14..18].copy_from_slice(&count.to_le_bytes());
        data[18..22].copy_from_slice(&field.to_le_bytes());
        assert_eq!(probe(&data).width, None);
        assert_eq!(probe(&data).frame_count, Some(1));
    }
}

#[test]
fn tiff_follows_distinct_offsets_and_only_reads_tags_from_the_first_page() {
    // Empty first IFD at 8, a second at 14 with a width tag and a backlink to 8.
    let data = b"II*\0\x08\0\0\0\0\0\x0e\0\0\0\x01\0\0\x01\x04\0\x01\0\0\0\x40\0\0\0\x08\0\0\0";
    assert_eq!(probe(data).width, None);
    assert_eq!(probe(data).frame_count, Some(2));
    assert_eq!(probe(&data[..16]).frame_count, Some(2));
    assert_eq!(probe(&data[..15]).frame_count, Some(1));
    assert_eq!(probe(&data[..9]).frame_count, None);
    assert_eq!(probe(b"II*\0\x01").frame_count, Some(1)); // Partial initial offset.
}

#[test]
fn tiff_caps_long_chains() {
    let mut data = b"II*\0\x08\0\0\0".to_vec();
    for index in 1..=65_537u32 {
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&(8 + 6 * index).to_le_bytes());
    }
    assert_eq!(probe(&data).frame_count, Some(65_536));
}

fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_vec();
    bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    bytes.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

fn form(kind: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut payload = kind.to_vec();
    for chunk in chunks {
        payload.extend_from_slice(chunk);
    }
    chunk(b"FORM", &payload)
}

fn document(form: Vec<u8>) -> Vec<u8> {
    [b"AT&T".as_slice(), &form].concat()
}

#[test]
fn djvu_reads_single_page_dimensions_across_odd_chunks() {
    let info = chunk(b"INFO", &[1, 2, 3, 4]);
    let data = document(form(b"DJVU", &[chunk(b"JUNK", &[7]), info.clone()]));
    let expected = ImageInfo {
        format: ImageFormat::DjVu,
        width: Some(258),
        height: Some(772),
        bit_depth: None,
        frame_count: Some(1),
    };
    assert_eq!(probe(&data), expected);
    assert_eq!(
        probe(&data[..data.len() - 1]),
        ImageInfo {
            width: None,
            height: None,
            ..expected
        }
    );
    assert_eq!(probe(&data[..15]).frame_count, None);
    let stopped = document(form(b"DJVU", &[chunk(b"JUNK", &[]), info]));
    assert_eq!(probe(&stopped).width, None);
}

#[test]
fn djvu_counts_only_inline_pages_in_complete_bundles() {
    let components = |flag| {
        [
            chunk(b"DIRM", &[flag, 0, 9]),
            form(b"DJVI", &[]),
            form(b"DJVU", &[]),
            form(b"THUM", &[]),
            form(b"DJVU", &[chunk(b"INFO", &[0, 90, 0, 60])]),
            form(b"DJVU", &[chunk(b"INFO", &[0, 44, 0, 20])]),
        ]
    };
    let bundled = document(form(b"DJVM", &components(0x81)));
    let expected = ImageInfo {
        format: ImageFormat::DjVu,
        width: Some(90),
        height: Some(60),
        bit_depth: None,
        frame_count: Some(3),
    };
    assert_eq!(probe(&bundled), expected);
    let unknown_count = ImageInfo {
        frame_count: None,
        ..expected
    };
    assert_eq!(probe(&bundled[..bundled.len() - 1]), unknown_count);
    assert_eq!(
        probe(&document(form(b"DJVM", &components(1)))),
        unknown_count
    );
    let indirect = document(form(b"DJVM", &[chunk(b"DIRM", &[1, 0, 9])]));
    assert_eq!(
        probe(&indirect),
        ImageInfo {
            width: None,
            height: None,
            ..unknown_count
        }
    );
}
