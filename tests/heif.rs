use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = (8 + payload.len()) as u32;
    [&size.to_be_bytes()[..], kind, payload].concat()
}

fn ispe(width: u32, height: u32) -> Vec<u8> {
    atom(
        b"ispe",
        &[
            0u32.to_be_bytes(),
            width.to_be_bytes(),
            height.to_be_bytes(),
        ]
        .concat(),
    )
}

fn ftyp(brand: &[u8; 4]) -> Vec<u8> {
    atom(b"ftyp", &[brand.as_slice(), &[0; 4]].concat())
}

fn meta(properties: &[u8], pitm: &[u8], associations: &[u8]) -> Vec<u8> {
    let ipco = atom(b"ipco", properties);
    let iprp = atom(b"iprp", &[associations, &ipco].concat());
    atom(b"meta", &[&[0; 4][..], &iprp, pitm].concat())
}

fn expected(format: ImageFormat, width: Option<u32>, height: Option<u32>) -> ImageInfo {
    ImageInfo {
        format,
        width,
        height,
        bit_depth: None,
        frame_count: None,
    }
}

#[test]
fn primary_item_uses_its_first_associated_ispe_even_after_an_unusable_ipma() {
    let properties = [ispe(4000, 3000), atom(b"colr", b"nclx"), ispe(64, 32)].concat();
    let pitm = atom(b"pitm", &[0, 0, 0, 0, 0, 7]);
    let partial = atom(b"ipma", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 7, 2, 1]); // Missing second association.
    let ipma = atom(
        b"ipma",
        &[0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 1, 1, 0, 7, 4, 0, 2, 0x83, 1],
    );
    let metadata = meta(&properties, &pitm, &[partial, ipma].concat());
    for (brand, format) in [(b"avif", ImageFormat::Avif), (b"heic", ImageFormat::Heic)] {
        assert_eq!(
            probe(&[ftyp(brand), metadata.clone()].concat()),
            expected(format, Some(64), Some(32))
        );
    }
}

#[test]
fn extended_item_ids_and_property_indices_keep_their_high_bits() {
    let mut properties = atom(b"free", &[]).repeat(256);
    properties.extend_from_slice(&ispe(23, 17)); // Index 257.
    properties.extend_from_slice(&ispe(900, 800));
    let pitm = atom(b"pitm", &[1, 0, 0, 0, 0, 1, 0, 7]);
    let ipma = atom(
        b"ipma",
        &[
            1, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 7, 1, 0x81, 2, 0, 1, 0, 7, 1, 0x81, 1,
        ],
    );
    let data = [ftyp(b"heic"), meta(&properties, &pitm, &ipma)].concat();
    assert_eq!(
        probe(&data),
        expected(ImageFormat::Heic, Some(23), Some(17))
    );
}

#[test]
fn fallback_uses_full_area_and_the_last_property_on_a_tie() {
    let properties = [
        ispe(1, 1),
        ispe(2_000_000, 1_500_000),
        ispe(1_500_000, 2_000_000),
    ]
    .concat();
    let data = [ftyp(b"avif"), meta(&properties, &[], &[])].concat();
    assert_eq!(
        probe(&data),
        expected(ImageFormat::Avif, Some(1_500_000), Some(2_000_000))
    );
    let properties = [ispe(500, 400), ispe(u32::MAX, 600)].concat();
    let data = [ftyp(b"avif"), meta(&properties, &[], &[])].concat();
    assert_eq!(probe(&data), expected(ImageFormat::Avif, None, Some(600)));
}

#[test]
fn normal_extended_and_zero_sizes_stay_within_the_parent() {
    let metadata = meta(&ispe(640, 480), &[], &[]);
    let expected_info = expected(ImageFormat::Avif, Some(640), Some(480));
    let format_only = expected(ImageFormat::Avif, None, None);
    for declared in [metadata.len() as u64 + 8, u64::MAX] {
        let mut data = ftyp(b"avif");
        data.extend_from_slice(b"\0\0\0\x01meta");
        data.extend_from_slice(&declared.to_be_bytes());
        data.extend_from_slice(&metadata[8..]);
        assert_eq!(probe(&data), expected_info);
        assert_eq!(probe(&data[..data.len() - 1]), format_only);
    }

    let mut data = ftyp(b"avif");
    data.extend_from_slice(b"\0\0\0\0meta");
    data.extend_from_slice(&metadata[8..]);
    assert_eq!(probe(&data), expected_info);

    // The last height byte is physically present but outside the declared meta.
    data[16..20].copy_from_slice(&((metadata.len() - 1) as u32).to_be_bytes());
    assert_eq!(probe(&data), format_only);

    for invalid in [
        b"\0\0\0\x07free".as_slice(),
        b"\0\0\0\x01free\0\0\0\0\0\0\0\x0f",
        b"\0\0\0\0free",
    ] {
        let data = [ftyp(b"avif").as_slice(), invalid, &metadata].concat();
        assert_eq!(probe(&data), format_only);
    }
}

#[test]
fn out_of_range_properties_and_oversized_payloads_are_ignored() {
    let mut properties = ispe(90, 80);
    properties.extend_from_slice(&atom(b"free", &[]).repeat(32766));
    properties.extend_from_slice(&ispe(999, 999));
    let data = [ftyp(b"heic"), meta(&properties, &[], &[])].concat();
    let fallback = expected(ImageFormat::Heic, Some(90), Some(80));
    assert_eq!(probe(&data), fallback);

    let mut padded_ispe = [
        0u32.to_be_bytes(),
        999u32.to_be_bytes(),
        999u32.to_be_bytes(),
    ]
    .concat();
    padded_ispe.resize(65, 0);
    let properties = [ispe(90, 80), atom(b"ispe", &padded_ispe), ispe(5, 4)].concat();
    let mut pitm = vec![0, 0, 0, 0, 0, 1];
    let mut ipma = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 3];
    let probe_meta = |p: &[u8], a: &[u8]| {
        probe(
            &[
                ftyp(b"heic"),
                meta(&properties, &atom(b"pitm", p), &atom(b"ipma", a)),
            ]
            .concat(),
        )
    };
    ipma.resize(1024 * 1024, 0);
    assert_eq!(
        probe_meta(&pitm, &ipma),
        expected(ImageFormat::Heic, Some(5), Some(4))
    );
    ipma.push(0);
    assert_eq!(probe_meta(&pitm, &ipma), fallback);
    pitm.resize(65, 0);
    assert_eq!(probe_meta(&pitm, &ipma[..12]), fallback);
}
