//! Asynchronous I/O with Tokio readers and files.
use crate::input::{probe_from_seekable, SeekInput};
use crate::{detect_format, ImageFormat, ImageInfo, SIGNATURE_LEN};
use std::io::{self, Cursor, ErrorKind, SeekFrom};
use std::path::Path;
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeek, AsyncSeekExt};

async fn read(reader: &mut (impl AsyncRead + Unpin + ?Sized), buf: &mut [u8]) -> io::Result<usize> {
    loop {
        tokio::task::consume_budget().await;
        match reader.read(buf).await {
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            result => return result,
        }
    }
}

async fn fill(reader: &mut (impl AsyncRead + Unpin + ?Sized), buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let count = read(reader, &mut buf[n..]).await?;
        if count == 0 {
            break;
        }
        n += count;
    }
    Ok(n)
}

/// Identify a format from up to 132 bytes at the reader's current position.
pub async fn detect_format_reader_async(
    reader: &mut (impl AsyncRead + Unpin + ?Sized),
) -> io::Result<ImageFormat> {
    let mut header = [0; SIGNATURE_LEN];
    let n = fill(reader, &mut header).await?;
    Ok(detect_format(&header[..n]))
}

/// Identify a format from offset zero in an asynchronous seekable reader.
pub async fn detect_format_seekable_async<R: AsyncRead + AsyncSeek + Unpin + ?Sized>(
    reader: &mut R,
) -> io::Result<ImageFormat> {
    reader.seek(SeekFrom::Start(0)).await?;
    detect_format_reader_async(reader).await
}

/// Identify the format of a file on a Tokio runtime.
pub async fn detect_format_file_async(path: impl AsRef<Path>) -> io::Result<ImageFormat> {
    detect_format_reader_async(&mut File::open(path).await?).await
}

/// Buffer a forward-only reader from its current position to EOF, then probe it.
pub async fn probe_reader_async(
    reader: &mut (impl AsyncRead + Unpin + ?Sized),
) -> io::Result<ImageInfo> {
    let mut bytes = Vec::new();
    let mut buf = [0; 8192];
    loop {
        let n = read(reader, &mut buf).await?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    probe_seekable_async(&mut Cursor::new(bytes)).await
}

/// Probe a file on a Tokio runtime, seeking over image payloads.
pub async fn probe_file_async(path: impl AsRef<Path>) -> io::Result<ImageInfo> {
    probe_seekable_async(&mut File::open(path).await?).await
}

/// Probe from offset zero with asynchronous reads and seeks. The final position is unspecified.
pub async fn probe_seekable_async<R: AsyncRead + AsyncSeek + Unpin + ?Sized>(
    reader: &mut R,
) -> io::Result<ImageInfo> {
    probe_from_seekable(&mut TokioReader(reader)).await
}

struct TokioReader<'a, R: ?Sized>(&'a mut R);

impl<R: AsyncRead + AsyncSeek + Unpin + ?Sized> SeekInput for TokioReader<'_, R> {
    async fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to).await
    }
    async fn fill(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        fill(self.0, bytes).await
    }
}
