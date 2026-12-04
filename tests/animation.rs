use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

fn expected(
    format: ImageFormat,
    width: Option<u32>,
    height: Option<u32>,
    frames: Option<u32>,
) -> ImageInfo {
    ImageInfo {
        format,
        width,
        height,
        bit_depth: None,
        frame_count: frames,
    }
}

#[test]
fn gif_reads_the_logical_screen_before_the_palette() {
    for signature in [b"GIF87a", b"GIF89a"] {
        let screen = [signature.as_slice(), &[0, 0, 0x23, 0x01, 0x87, 0, 0]].concat();
        assert_eq!(
            probe(&screen[..12]),
            expected(ImageFormat::Gif, None, None, None)
        );
        assert_eq!(
            probe(&screen),
            expected(ImageFormat::Gif, None, Some(291), None)
        );
    }
}

#[test]
fn gif_counts_descriptors_and_skips_palettes_extensions_and_compressed_data() {
    let mut data = b"GIF89a\x28\0\x14\0\x81\0\0".to_vec();
    data.extend_from_slice(&[0x2c; 12]); // Four global color entries
    data.extend_from_slice(&[0x21, 0xfe, 255]);
    data.extend_from_slice(&[0x2c; 255]);
    data.extend_from_slice(&[2, 0x3b, 0x21, 0]);
    let descriptor = [0x2c, 0, 0, 0, 0, 3, 0, 3, 0, 0x80];
    let result = |frames| expected(ImageFormat::Gif, Some(40), Some(20), frames);
    assert_eq!(probe(&data), result(None));
    data.extend_from_slice(&descriptor);
    assert_eq!(probe(&data[..data.len() - 1]), result(None));
    assert_eq!(probe(&data), result(Some(1)));
    data.extend_from_slice(&[0x2c; 6]); // Local palette
    data.extend_from_slice(&[2, 3, 0x21, 0x2c, 0x3b, 0]);
    for stop in [0x3b, 0x55] {
        assert_eq!(
            probe(&[data.as_slice(), &[stop], &descriptor].concat()),
            result(Some(1))
        );
    }
    data.extend_from_slice(&descriptor);
    assert_eq!(probe(&data), result(Some(2)));
}

fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = (payload.len() as u32).to_le_bytes();
    let mut out = [tag.as_slice(), &size, payload].concat();
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let payload = [b"WEBP".as_slice(), &chunks.concat()].concat();
    [
        b"RIFF",
        (payload.len() as u32).to_le_bytes().as_slice(),
        &payload,
    ]
    .concat()
}

#[test]
fn webp_lossy_and_lossless_packed_dimensions() {
    let lossy = riff(&[chunk(
        b"VP8 ",
        &[0, 0, 0, 0x9d, 1, 0x2a, 1, 0xc0, 0x34, 0x82],
    )]);
    assert_eq!(
        probe(&lossy),
        expected(ImageFormat::WebP, Some(1), Some(0x234), Some(1))
    );
    let empty = expected(ImageFormat::WebP, None, None, None);
    assert_eq!(probe(&lossy[..29]), empty);
    let mut bad = lossy;
    bad[23] = 0;
    assert_eq!(probe(&bad), empty);

    let packed = 0xf0000000u32 | (345 << 14) | 920;
    let lossless = riff(&[chunk(
        b"VP8L",
        &[&[0x2f][..], &packed.to_le_bytes()].concat(),
    )]);
    assert_eq!(
        probe(&lossless[..25]),
        expected(ImageFormat::WebP, Some(921), Some(346), Some(1))
    );
    assert_eq!(probe(&lossless[..24]), empty);
    let mut bad = lossless;
    bad[20] = 0;
    assert_eq!(probe(&bad), empty);
}

#[test]
fn webp_extended_dimensions_use_all_three_bytes() {
    let static_image = riff(&[chunk(b"VP8X", &[0, 0, 0, 0, 0, 0, 1, 0xff, 0xff, 0xff])]);
    assert_eq!(
        probe(&static_image),
        expected(ImageFormat::WebP, Some(65537), Some(16777216), Some(1))
    );
}

#[test]
fn webp_counts_only_complete_padded_chunks_inside_riff() {
    let file = include_bytes!("fixtures/animation.webp");
    let image = |frames| expected(ImageFormat::WebP, Some(12), Some(7), frames);
    assert_eq!(probe(file), image(Some(3)));
    assert_eq!(
        probe(&[file.as_slice(), &chunk(b"ANMF", &[0; 24])].concat()),
        image(Some(3))
    );
    assert_eq!(probe(&file[..file.len() - 1]), image(None));
    let mut missing_pad = file[..file.len() - 1].to_vec();
    let size = (missing_pad.len() - 8) as u32;
    missing_pad[4..8].copy_from_slice(&size.to_le_bytes());
    assert_eq!(probe(&missing_pad), image(None));
}

#[test]
fn webp_validates_animation_header_order_and_lengths() {
    let extended = chunk(b"VP8X", &[2, 0, 0, 0, 11, 0, 0, 6, 0, 0]);
    let anim = chunk(b"ANIM", &[0; 6]);
    let frame = chunk(b"ANMF", &[0; 24]);
    let image = |frames| expected(ImageFormat::WebP, Some(12), Some(7), frames);
    for tail in [
        vec![frame.clone()],
        vec![anim.clone()],
        vec![anim.clone(), anim.clone(), frame.clone()],
        vec![chunk(b"ANIM", &[0; 7]), frame.clone()],
        vec![anim.clone(), chunk(b"ANMF", &[0; 23])],
        vec![anim.clone(), frame.clone(), vec![0; 7]],
    ] {
        let mut chunks = vec![extended.clone()];
        chunks.extend(tail);
        assert_eq!(probe(&riff(&chunks)), image(None));
    }
    let mut valid = riff(&[extended, anim, chunk(b"XMP ", &[3]), frame]);
    assert_eq!(probe(&valid), image(Some(1)));
    for bad_size in [9u32, u32::MAX] {
        valid[16..20].copy_from_slice(&bad_size.to_le_bytes());
        assert_eq!(probe(&valid), image(None));
    }
}
