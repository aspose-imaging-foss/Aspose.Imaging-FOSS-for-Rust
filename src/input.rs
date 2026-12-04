//! Synchronous file and reader entry points.
use crate::{detect_format, probe, ImageFormat, ImageInfo, SIGNATURE_LEN};
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

fn fill(reader: &mut (impl Read + ?Sized), buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match reader.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(count) => n += count,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(n)
}

/// Identify a format using up to 132 bytes from the reader's current position.
pub fn detect_format_reader(reader: &mut (impl Read + ?Sized)) -> io::Result<ImageFormat> {
    let mut header = [0; SIGNATURE_LEN];
    let n = fill(reader, &mut header)?;
    Ok(detect_format(&header[..n]))
}

/// Identify a format from offset zero in a seekable reader.
pub fn detect_format_seekable<R: Read + Seek + ?Sized>(reader: &mut R) -> io::Result<ImageFormat> {
    reader.rewind()?;
    detect_format_reader(reader)
}

/// Identify the format of a file by path.
pub fn detect_format_file(path: impl AsRef<Path>) -> io::Result<ImageFormat> {
    detect_format_reader(&mut File::open(path)?)
}

/// Probe a forward-only reader. Buffers bytes from the current position to EOF.
pub fn probe_reader(reader: &mut (impl Read + ?Sized)) -> io::Result<ImageInfo> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(probe(&bytes))
}

/// Probe a file by path, seeking over image payloads.
pub fn probe_file(path: impl AsRef<Path>) -> io::Result<ImageInfo> {
    probe_seekable(&mut File::open(path)?)
}

/// Probe from offset zero using random access. The final reader position is unspecified.
pub fn probe_seekable<R: Read + Seek + ?Sized>(reader: &mut R) -> io::Result<ImageInfo> {
    reader.rewind()?;
    let mut header = [0; SIGNATURE_LEN];
    let n = fill(reader, &mut header)?;
    if n < header.len() {
        return Ok(probe(&header[..n]));
    }
    let len = reader.seek(SeekFrom::End(0))?;
    let mut source = SeekSource {
        reader,
        len,
        position: len,
        header: &header,
    };
    crate::probe::parse(&mut source, &header)
}

pub(crate) trait Source {
    fn length(&self) -> u64;
    /// Return false for a truncated field. Preserve errors reported by the underlying reader.
    fn read_at(&mut self, offset: u64, bytes: &mut [u8]) -> io::Result<bool>;

    fn field<const N: usize>(&mut self, offset: u64) -> io::Result<Option<[u8; N]>> {
        let mut bytes = [0; N];
        Ok(self.read_at(offset, &mut bytes)?.then_some(bytes))
    }
}

impl Source for &[u8] {
    fn length(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&mut self, offset: u64, bytes: &mut [u8]) -> io::Result<bool> {
        let Some(field) = usize::try_from(offset)
            .ok()
            .and_then(|n| self.get(n..))
            .and_then(|rest| rest.get(..bytes.len()))
        else {
            return Ok(false);
        };
        bytes.copy_from_slice(field);
        Ok(true)
    }
}

struct SeekSource<'a, R: ?Sized> {
    reader: &'a mut R,
    len: u64,
    position: u64,
    header: &'a [u8],
}

impl<R: Read + Seek + ?Sized> Source for SeekSource<'_, R> {
    fn length(&self) -> u64 {
        self.len
    }
    fn read_at(&mut self, offset: u64, bytes: &mut [u8]) -> io::Result<bool> {
        if offset > self.len || bytes.len() as u64 > self.len - offset {
            return Ok(false);
        }
        if offset <= self.header.len() as u64 {
            if let Some(field) = self.header[offset as usize..].get(..bytes.len()) {
                bytes.copy_from_slice(field);
                return Ok(true);
            }
        }
        if self.position != offset {
            self.position = self.reader.seek(SeekFrom::Start(offset))?;
        }
        let n = fill(self.reader, bytes)?;
        self.position += n as u64;
        Ok(n == bytes.len())
    }
}
