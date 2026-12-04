use aspose_imaging_foss::{probe, ImageFormat, ImageInfo};

const IMPLICIT: &[u8] = b"1.2.840.10008.1.2";
const BIG_ENDIAN: &[u8] = b"1.2.840.10008.1.2.2";
const ROW: &[u8] = b"\x28\0\x10\0US\x02\0\x01\x02";
const COLUMN: &[u8] = b"\x28\0\x11\0US\x02\0\x02\x03";
const BITS: &[u8] = b"\x28\0\0\x01US\x02\0\x10\0";

fn file(uid: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes.extend_from_slice(b"DICM");
    if let Some(uid) = uid {
        bytes.extend_from_slice(b"\x02\0\x10\0UI");
        bytes.extend_from_slice(&(uid.len() as u16).to_le_bytes());
        bytes.extend_from_slice(uid);
    }
    bytes
}

fn info(width: Option<u32>, height: Option<u32>, bit_depth: Option<u32>) -> ImageInfo {
    ImageInfo {
        format: ImageFormat::Dicom,
        width,
        height,
        bit_depth,
        frame_count: None,
    }
}

#[test]
fn explicit_little_endian_also_applies_to_absent_and_unrecognized_uids() {
    for uid in [
        None,
        Some(b"1.2.840.10008.1.2.1\0".as_slice()),
        Some(b"1.2.840.10008.1.2.4.50"),
        Some(b"unknown"),
    ] {
        let mut data = file(uid);
        data.extend_from_slice(COLUMN);
        data.extend_from_slice(BITS);
        data.extend_from_slice(ROW);
        assert_eq!(probe(&data), info(Some(770), Some(513), Some(16)));
    }
}

#[test]
fn file_meta_stays_little_endian_when_the_data_set_changes_encoding() {
    for (uid, body) in [
        (IMPLICIT, b"\x28\0\x10\0\x02\0\0\0\x01\x02\x28\0\x11\0\x02\0\0\0\x02\x03\x28\0\0\x01\x02\0\0\0\x10\0".as_slice()),
        (BIG_ENDIAN, b"\0\x28\0\x10US\0\x02\x02\x01\0\x28\0\x11US\0\x02\x03\x02\0\x28\x01\0US\0\x02\0\x10"),
    ] {
        let mut data = file(Some(&[uid, b" \0 "].concat()));
        data.extend_from_slice(b"\x02\0\x12\0OB\0\0\x04\0\0\0data");
        data.extend_from_slice(body);
        assert_eq!(probe(&data), info(Some(770), Some(513), Some(16)));
        assert_eq!(probe(&data[..data.len()-1]), info(Some(770), Some(513), None));
    }
}

#[test]
fn explicit_long_form_elements_skip_the_full_declared_payload() {
    for vr in [
        b"OB", b"OW", b"OF", b"OD", b"OL", b"SQ", b"UC", b"UR", b"UT", b"UN",
    ] {
        let mut data = file(Some(BIG_ENDIAN));
        data.extend_from_slice(b"\0\x08\x11\x11");
        data.extend_from_slice(vr);
        data.extend_from_slice(b"\0\0\0\0\0\x0a\0\x28\0\x11US\0\x02\0\x78");
        data.extend_from_slice(b"\0\x28\0\x10US\0\x02\0\x7b");
        assert_eq!(probe(&data), info(None, Some(123), None));
    }
}

#[test]
fn pixel_data_and_undefined_lengths_stop_the_walk() {
    for stop in [
        b"\xe0\x7f\x10\0OW\0\0\0\0\0\0".as_slice(),
        b"\x08\0\x11\x11SQ\0\0\xff\xff\xff\xff",
        b"\x08\0\x11\x11OB\0\0\xfe\xff\xff\xff",
    ] {
        let mut data = file(None);
        data.extend_from_slice(ROW);
        data.extend_from_slice(stop);
        data.extend_from_slice(COLUMN);
        assert_eq!(probe(&data), info(None, Some(513), None));
    }
}

#[test]
fn invalid_meta_lengths_leave_only_the_format() {
    let mut data = file(Some(&[b' '; 65]));
    data.extend_from_slice(ROW);
    assert_eq!(probe(&data), info(None, None, None));
    for meta in [
        b"\x02\0\x10\0OB\0\0\0\0\xff\x7f".as_slice(),
        b"\x02\0\x12\0UN\0\0\xff\xff\xff\xff",
        b"\x02\0\x10\0UI\x20\0incomplete",
    ] {
        let mut data = file(None);
        data.extend_from_slice(meta);
        data.extend_from_slice(ROW);
        assert_eq!(probe(&data), info(None, None, None));
    }
}

#[test]
fn only_two_byte_values_count_and_zero_is_reported_as_unknown() {
    let mut data = file(None);
    data.extend_from_slice(b"\x28\0\x10\0US\x04\0\x12\0\x08\0");
    assert_eq!(probe(&data), info(None, None, None));
    data.extend_from_slice(ROW);
    data.extend_from_slice(b"\x28\0\x10\0US\x02\0\0\0");
    data.extend_from_slice(COLUMN);
    data.extend_from_slice(BITS);
    data.extend_from_slice(ROW);
    assert_eq!(probe(&data), info(Some(770), None, Some(16)));
}

#[test]
fn data_set_scan_stops_after_one_hundred_thousand_elements() {
    let mut data = file(None);
    let empty = b"\x08\0\x05\0CS\0\0";
    data.extend_from_slice(&empty.repeat(99_999));
    data.extend_from_slice(ROW);
    data.extend_from_slice(COLUMN);
    assert_eq!(probe(&data), info(None, Some(513), None));
}
