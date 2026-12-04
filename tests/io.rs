use aspose_imaging_foss::{
    detect_format_file, detect_format_reader, detect_format_seekable, probe, probe_file,
    probe_reader, probe_seekable, ImageFormat,
};
use std::io::{self, Cursor, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

const ANIMATION: &[u8] = include_bytes!("fixtures/animation.webp");

#[test]
fn file_paths_report_metadata_and_open_errors() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/animation.webp");
    assert_eq!(detect_format_file(&path).unwrap(), ImageFormat::WebP);
    assert_eq!(probe_file(&path).unwrap(), probe(ANIMATION));
    let missing = path.with_extension("missing");
    assert_eq!(
        probe_file(&missing).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        detect_format_file(missing).unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

// Returning short reads and Interrupted from both the signature and the metadata.
struct ShortReader<R> {
    inner: R,
    interrupt: bool,
}

impl<R: Read> Read for ShortReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.interrupt = !self.interrupt;
        if self.interrupt {
            return Err(ErrorKind::Interrupted.into());
        }
        let n = buf.len().min(3);
        self.inner.read(&mut buf[..n])
    }
}

impl<R: Seek> Seek for ShortReader<R> {
    fn seek(&mut self, whence: SeekFrom) -> io::Result<u64> {
        self.inner.seek(whence)
    }
}

#[test]
fn forward_only_detection_reads_one_signature_and_probe_starts_at_current_position() {
    let mut short = ShortReader {
        inner: ANIMATION,
        interrupt: false,
    };
    assert_eq!(detect_format_reader(&mut short).unwrap(), ImageFormat::WebP);
    assert_eq!(short.inner, &ANIMATION[132..]);
    let mut short = ShortReader {
        inner: ANIMATION,
        interrupt: false,
    };
    assert_eq!(probe_reader(&mut short).unwrap(), probe(ANIMATION));
    assert!(short.inner.is_empty());

    let mut stream = Cursor::new([b"prefix".as_slice(), ANIMATION].concat());
    stream.set_position(6);
    assert_eq!(probe_reader(&mut stream).unwrap(), probe(ANIMATION));
}

#[test]
fn seekable_readers_rewind_and_handle_short_reads() {
    let mut reader = ShortReader {
        inner: Cursor::new(ANIMATION),
        interrupt: false,
    };
    reader.inner.set_position(80);
    assert_eq!(
        detect_format_seekable(&mut reader).unwrap(),
        ImageFormat::WebP
    );
    assert_eq!(reader.inner.position(), 132);
    assert_eq!(probe_seekable(&mut reader).unwrap(), probe(ANIMATION));
    reader.rewind().unwrap();
    assert_eq!(reader.inner.position(), 0);
}

#[test]
fn truncated_headers_preserve_partial_metadata_through_both_readers() {
    for len in 0..ANIMATION.len() {
        let sample = &ANIMATION[..len];
        let expected = probe(sample);
        assert_eq!(probe_reader(&mut &sample[..]).unwrap(), expected);
        assert_eq!(probe_seekable(&mut Cursor::new(sample)).unwrap(), expected);
    }
}

// A PNG with a 4 GiB ancillary chunk. Only its signature window and the acTL
// after the chunk are readable. Any attempt to read the skipped region fails.
struct SparsePng {
    pos: u64,
    bytes_read: usize,
    tail_error: bool,
    seek_error: bool,
}

const TAIL: u64 = 33 + 8 + u32::MAX as u64 + 4;
const ACTL: &[u8; 20] = b"\0\0\0\x08acTL\0\0\0\x03\0\0\0\0\0\0\0\0";

impl SparsePng {
    fn new() -> Self {
        Self {
            pos: 0,
            bytes_read: 0,
            tail_error: false,
            seek_error: false,
        }
    }
}

impl Read for SparsePng {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut prefix = [0; 132];
        prefix[..25].copy_from_slice(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x0c\0\0\0\x07\x08");
        prefix[33..41].copy_from_slice(b"\xff\xff\xff\xffjunk");
        let mut segment = if self.pos < 132 {
            &prefix[self.pos as usize..]
        } else if self.pos < TAIL {
            return Err(io::Error::other("payload read"));
        } else if self.tail_error {
            return Err(io::Error::other("metadata read failed"));
        } else {
            ACTL.get((self.pos - TAIL) as usize..).unwrap_or_default()
        };
        let n = segment.read(buf)?;
        self.pos += n as u64;
        self.bytes_read += n;
        Ok(n)
    }
}

impl Seek for SparsePng {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        self.pos = match target {
            SeekFrom::Start(n) if n > 132 && self.seek_error => {
                return Err(io::Error::other("metadata seek failed"))
            }
            SeekFrom::Start(n) => n,
            SeekFrom::End(0) => TAIL + ACTL.len() as u64,
            _ => return Err(ErrorKind::Unsupported.into()),
        };
        Ok(self.pos)
    }
}

#[test]
fn seekable_png_skips_a_multi_gigabyte_payload() {
    let mut png = SparsePng::new();
    let info = probe_seekable(&mut png).unwrap();
    assert_eq!(
        (info.width, info.height, info.frame_count),
        (Some(12), Some(7), Some(3))
    );
    assert!(png.bytes_read <= 152, "read {} bytes", png.bytes_read);
}

#[test]
fn read_and_seek_errors_reach_the_caller() {
    let mut png = SparsePng::new();
    png.tail_error = true;
    assert_eq!(
        probe_seekable(&mut png).unwrap_err().to_string(),
        "metadata read failed"
    );
    png.seek_error = true;
    assert_eq!(
        probe_seekable(&mut png).unwrap_err().to_string(),
        "metadata seek failed"
    );
    png.pos = 0;
    assert_eq!(
        probe_reader(&mut png).unwrap_err().to_string(),
        "payload read"
    );
    assert_eq!(
        detect_format_reader(&mut png).unwrap_err().to_string(),
        "payload read"
    );
}
