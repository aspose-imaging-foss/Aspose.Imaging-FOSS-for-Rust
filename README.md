# Aspose.Imaging FOSS for Rust

A staged Rust port of the Aspose.Imaging.Foss image header library. The reference is C# revision [0f8899ff](https://github.com/aspose-imaging-foss/Aspose.Imaging.Foss/tree/0f8899ff8372f6fd5b0d374a1c6b532b7c4cf92f).

## Current API

`detect_format(&[u8]) -> ImageFormat` identifies 14 formats using up to 132 bytes from the start of the slice. APNG is reported as PNG. Unrecognized input returns `ImageFormat::Unknown`. Detection uses the Rust standard library and allocates no memory on the heap.

```rust
use aspose_imaging_foss::{detect_format, ImageFormat};

assert_eq!(detect_format(b"GIF89a"), ImageFormat::Gif);
```

Run `cargo test --locked` to test detection, truncated headers, overlapping signatures and the documentation example.

`probe(&[u8]) -> ImageInfo` returns the detected format together with optional `width`, `height`, `bit_depth` and `frame_count` fields. The table lists the metadata available for each recognized format.

| Format | Metadata |
| --- | --- |
| JPEG | Dimensions and sample precision from the first start-of-frame marker, plus one frame. A deferred height is reported as `None`. |
| PNG/APNG | Dimensions and bit depth from IHDR. A complete acTL before the first IDAT supplies the declared frame count. Reaching IDAT first indicates one frame. |
| GIF | Logical screen dimensions and the count of complete image descriptors encountered. A descriptor counts even when its image data is truncated. |
| WebP | Dimensions from VP8, VP8L or VP8X. Static images report one frame. Animated WebP reports a count when the declared RIFF is complete and contains a valid animation header and frame chunks. |
| AVIF and HEIC | Dimensions from the primary item’s associated `ispe` property. If that association is unavailable, the largest `ispe` by pixel area supplies the dimensions. Bit depth and frame count are unknown. |
| DICOM | Columns, Rows and Bits Allocated from Part 10 data sets. Supports implicit VR little endian and explicit VR in both byte orders. Scanning stops at Pixel Data or an undefined-length element. Frame count is unknown. |
| TIFF | Dimensions and bits per sample from the first image directory in either byte order. The page count follows distinct directory offsets, up to 65,536. |
| DjVu | Page dimensions from an INFO chunk. Single-page files report one page. Complete bundled documents count embedded DJVU pages, excluding shared dictionaries and thumbnails. Indirect documents leave the count unknown. |
| BMP | Dimensions, bit count and one frame. Supports OS/2 core headers and top-down bitmaps. |
| ICO | First entry dimensions and bit depth, plus the declared image count. A zero dimension byte represents 256 pixels. |
| PSD | Dimensions, bits per channel and one frame. |
| EMF | Dimensions from inclusive device bounds and one frame. |
| WMF | Placeable headers give dimensions at 96 DPI and one frame when units per inch is nonzero. Standard headers report the format only. |

## Synchronous I/O

| Input | Detect format | Read metadata | Reader behavior |
| --- | --- | --- | --- |
| File path | `detect_format_file` | `probe_file` | Opens the file for reading and closes it on return. |
| `Read + Seek` | `detect_format_seekable` | `probe_seekable` | Starts at offset zero. Probing seeks over payloads and leaves the final position unspecified. |
| `Read` | `detect_format_reader` | `probe_reader` | Starts at the current position. Detection consumes up to 132 bytes. Probing buffers the remaining input to EOF in memory. |

Each function returns `std::io::Result`. An incomplete image can return partial metadata. Read, seek and file-open errors propagate to the caller. Reader functions borrow the reader.

```rust
use aspose_imaging_foss::{probe_file, ImageInfo};
use std::{io, path::Path};

fn metadata(path: &Path) -> io::Result<ImageInfo> {
    probe_file(path)
}
```

## Asynchronous I/O

Enable the optional Cargo feature `async` to use Tokio readers and files. The default build has no external dependencies. The async functions return futures with the same results and I/O errors as their synchronous counterparts.

| Input | Detect format | Read metadata |
| --- | --- | --- |
| File path on a Tokio runtime | `detect_format_file_async` | `probe_file_async` |
| `AsyncRead + AsyncSeek + Unpin` | `detect_format_seekable_async` | `probe_seekable_async` |
| `AsyncRead + Unpin` | `detect_format_reader_async` | `probe_reader_async` |

Seekable probes start at offset zero and skip image payloads. Forward-only probes buffer the remaining stream from its current position to EOF. Format detection reads up to 132 bytes.

```rust
use aspose_imaging_foss::{probe_file_async, ImageInfo};
use std::{io, path::Path};

async fn metadata(path: &Path) -> io::Result<ImageInfo> {
    probe_file_async(path).await
}
```

Dropping the future cancels the probe. Dropping it before the first poll leaves the reader untouched. After polling, the caller retains ownership of the reader and any bytes already consumed stay consumed. A filesystem operation already submitted to Tokio may finish after cancellation.

Run `cargo test --locked --features async` for the async and synchronous APIs, and `cargo test --locked --no-default-features` for the standalone synchronous build.

## Release verification

The GitHub Actions workflow tests the synchronous and async builds, checks formatting and runs Clippy. It then builds a Cargo package and compiles a separate consumer against the unpacked `.crate`. For 7,133 inputs covering all 14 formats and unrecognized data, the consumer compares format detection, dimensions, bit depth and frame count with the pinned C# implementation. It exercises byte slices, paths, seekable readers and forward-only streams.

To run the package check locally, use a clean Rust checkout, stable Rust, the .NET 10 SDK and a local clone of the C# repository containing revision `0f8899ff`.

```sh
bash verification/check-package.sh ../Aspose.Imaging.Foss
```

## Porting milestones

Each stage is reviewed separately. Metadata stages use the C# implementation as the reference for missing fields and partially readable headers.

| Stage | Deliverable | Acceptance check |
| --- | --- | --- |
| 1. Format detection (complete) | Cargo library, public format enum and byte-slice detector for all 14 formats | Match C# on signatures, prefixes, ambiguous inputs and ISO brand boundaries. |
| 2. Fixed-layout metadata (complete) | In-memory probe and image info for BMP, ICO, PSD, EMF and WMF | Match dimensions, bit depth, counts and unavailable fields across header variants. |
| 3. JPEG and PNG/APNG (complete) | JPEG frame headers and PNG chunks | Verify progressive JPEG, deferred height, static PNG and APNG frame counts. |
| 4. GIF and WebP (complete) | GIF block traversal and WebP bitstream and animation headers | Match static, animated and truncated inputs, including RIFF padding. |
| 5. TIFF and DjVu (complete) | TIFF image directories and DjVu document pages | Verify both TIFF byte orders, cyclic offsets, bundled and indirect documents. |
| 6. DICOM (complete) | Transfer syntax, Rows, Columns and Bits Allocated | Cover implicit and explicit VR, both supported byte orders and stopping at Pixel Data. |
| 7. AVIF and HEIC (complete) | Primary item selection and bounded ISO box traversal | Verify property associations, fallback dimensions and 64-bit box sizes. |
| 8. Synchronous I/O (complete) | Paths, seekable readers and forward-only streams | Handle short reads, propagate I/O errors and skip large payloads on seekable inputs. |
| 9. Asynchronous I/O (complete) | Optional async file and stream API | Verify cancellation, partial reads and ownership of borrowed resources. Test the synchronous crate with the async feature disabled. |
| 10. Release verification (complete) | CI and Cargo package validation | Install the packaged crate in a consumer project and compare detection and all metadata fields against C# on the shared corpus. |
