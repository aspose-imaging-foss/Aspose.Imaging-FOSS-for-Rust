#![cfg(feature = "async")]

use aspose_imaging_foss::{
    detect_format_file_async, detect_format_reader_async, detect_format_seekable_async, probe,
    probe_file_async, probe_reader_async, probe_seekable_async, ImageFormat,
};
use std::future::Future;
use std::io::{self, Cursor, ErrorKind, SeekFrom};
use std::path::Path;
use std::pin::{pin, Pin};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncSeek, AsyncWriteExt, ReadBuf};
use tokio::runtime::Builder;

const ANIMATION: &[u8] = include_bytes!("fixtures/animation.webp");

fn run(future: impl Future<Output = ()>) {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

#[derive(PartialEq)]
enum MetadataRead {
    Ready,
    Pending,
    Fail,
}

// Exposes only asynchronous I/O. Polls return at most three bytes and the
// first read is interrupted. The gate can suspend a read after the signature.
struct Reader<'a> {
    inner: Cursor<&'a [u8]>,
    gate: MetadataRead,
    interrupted: bool,
    total: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            inner: Cursor::new(data),
            gate: MetadataRead::Ready,
            interrupted: false,
            total: 0,
        }
    }
}

impl AsyncRead for Reader<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if !self.interrupted {
            self.interrupted = true;
            return Poll::Ready(Err(ErrorKind::Interrupted.into()));
        }
        let pos = self.inner.position() as usize;
        if pos >= 132 {
            match self.gate {
                MetadataRead::Pending => return Poll::Pending,
                MetadataRead::Fail => {
                    return Poll::Ready(Err(io::Error::other("metadata read failed")))
                }
                MetadataRead::Ready => {}
            }
        }
        let data = self.inner.get_ref().get(pos..).unwrap_or_default();
        let len = data.len().min(3).min(buf.remaining());
        buf.put_slice(&data[..len]);
        self.inner.set_position((pos + len) as u64);
        self.total += len;
        Poll::Ready(Ok(()))
    }
}

impl AsyncSeek for Reader<'_> {
    fn start_seek(mut self: Pin<&mut Self>, pos: SeekFrom) -> io::Result<()> {
        Pin::new(&mut self.inner).start_seek(pos)
    }
    fn poll_complete(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<u64>> {
        Pin::new(&mut self.inner).poll_complete(cx)
    }
}

#[test]
fn paths_and_readers_handle_short_reads_and_preserve_metadata() {
    run(async {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/animation.webp");
        let expected = probe(ANIMATION);
        assert_eq!(
            detect_format_file_async(&path).await.unwrap(),
            expected.format
        );
        assert_eq!(probe_file_async(&path).await.unwrap(), expected);
        assert_eq!(
            probe_file_async(path.with_extension("missing"))
                .await
                .unwrap_err()
                .kind(),
            ErrorKind::NotFound
        );

        let mut reader = Reader::new(ANIMATION);
        reader.inner.set_position(80);
        assert_eq!(
            detect_format_seekable_async(&mut reader).await.unwrap(),
            expected.format
        );
        assert_eq!(reader.inner.position(), 132);
        assert_eq!(probe_seekable_async(&mut reader).await.unwrap(), expected);

        for len in 0..=ANIMATION.len() {
            let sample = &ANIMATION[..len];
            assert_eq!(
                probe_reader_async(&mut Reader::new(sample)).await.unwrap(),
                probe(sample)
            );
            assert_eq!(
                probe_seekable_async(&mut Reader::new(sample))
                    .await
                    .unwrap(),
                probe(sample)
            );
        }
    })
}

#[test]
fn cancellation_before_poll_and_during_metadata_releases_the_reader() {
    run(async {
        let mut reader = Reader::new(ANIMATION);
        reader.inner.set_position(5);
        drop(probe_seekable_async(&mut reader));
        assert_eq!(reader.inner.position(), 5);
        assert_eq!(reader.total, 0);

        reader.gate = MetadataRead::Pending;
        {
            let mut future = pin!(probe_seekable_async(&mut reader));
            // Poll outside the task's cooperative budget so Pending comes from the gate.
            let poll = tokio::task::unconstrained(std::future::poll_fn(|cx| {
                Poll::Ready(future.as_mut().poll(cx))
            }))
            .await;
            assert!(poll.is_pending());
        }
        assert_eq!(reader.total, 132);
        assert!(reader.inner.position() >= 132);
        reader.gate = MetadataRead::Ready;
        assert_eq!(
            probe_seekable_async(&mut reader).await.unwrap(),
            probe(ANIMATION)
        );
    })
}

#[test]
fn forward_only_stream_can_be_reused_after_a_cancelled_read() {
    run(async {
        let (mut writer, mut stream) = tokio::io::duplex(512);
        writer.write_all(b"prefix").await.unwrap();
        {
            let mut future = pin!(probe_reader_async(&mut stream));
            assert!(future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending());
        }
        writer.write_all(ANIMATION).await.unwrap();
        writer.shutdown().await.unwrap();
        assert_eq!(
            probe_reader_async(&mut stream).await.unwrap(),
            probe(ANIMATION)
        );

        let mut reader = Reader::new(ANIMATION);
        assert_eq!(
            detect_format_reader_async(&mut reader).await.unwrap(),
            ImageFormat::WebP
        );
        assert_eq!(reader.total, 132);
    })
}

#[test]
fn seekable_probe_skips_payload_and_propagates_metadata_read_errors() {
    run(async {
        let mut jpeg = b"\xff\xd8\xff\xe1\xff\xff".to_vec();
        jpeg.resize(jpeg.len() + 65533, 0);
        jpeg.extend_from_slice(b"\xff\xc0\x00\x07\x08\x00\x30\x00\x40");
        let mut reader = Reader::new(&jpeg);
        let result = probe_seekable_async(&mut reader).await.unwrap();
        assert_eq!((result.width, result.height), (Some(64), Some(48)));
        assert!(reader.total <= 145);
        reader.gate = MetadataRead::Fail;
        assert_eq!(
            probe_seekable_async(&mut reader)
                .await
                .unwrap_err()
                .to_string(),
            "metadata read failed"
        );
    })
}

#[test]
fn async_probe_future_can_be_spawned_on_tokio() {
    run(async {
        let task = tokio::spawn(async { probe_seekable_async(&mut Cursor::new(ANIMATION)).await });
        assert_eq!(task.await.unwrap().unwrap(), probe(ANIMATION));
    })
}
