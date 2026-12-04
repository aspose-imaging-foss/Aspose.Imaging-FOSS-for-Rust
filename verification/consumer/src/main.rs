use aspose_imaging_foss::*;
use std::collections::HashSet;
use std::io::{self, BufRead, Cursor};
use std::path::Path;

// Exercise every public entry point against the same input in the extracted package.
fn main() {
    #[cfg(feature = "async")]
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let path = Path::new("sample.bin");
    let mut formats = HashSet::new();
    let mut count = 0;
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let fields: Vec<_> = line.split('\t').collect();
        let [hex, detected, probed, width, height, depth, frames] = fields[..] else {
            panic!("Invalid C# record on line {}", count + 1);
        };
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let format = detect_format(&bytes);
        assert_eq!(format!("{format:?}"), detected, "detect_format on {hex}");
        let info = probe(&bytes);
        assert_eq!(format!("{:?}", info.format), probed, "probe on {hex}");
        let field = |value: &str| {
            if value == "null" {
                None
            } else {
                Some(value.parse::<u32>().unwrap())
            }
        };
        assert_eq!(
            [info.width, info.height, info.bit_depth, info.frame_count],
            [width, height, depth, frames].map(field),
            "metadata on {hex}"
        );

        std::fs::write(path, &bytes).unwrap();
        let mut cursor = Cursor::new(&bytes);
        assert_eq!(detect_format_file(path).unwrap(), format, "{hex}");
        assert_eq!(
            detect_format_reader(&mut bytes.as_slice()).unwrap(),
            format,
            "{hex}"
        );
        assert_eq!(
            detect_format_seekable(&mut cursor).unwrap(),
            format,
            "{hex}"
        );
        assert_eq!(probe_file(path).unwrap(), info, "{hex}");
        assert_eq!(probe_reader(&mut bytes.as_slice()).unwrap(), info, "{hex}");
        assert_eq!(probe_seekable(&mut cursor).unwrap(), info, "{hex}");

        #[cfg(feature = "async")]
        rt.block_on(async {
            assert_eq!(
                detect_format_file_async(path).await.unwrap(),
                format,
                "{hex}"
            );
            assert_eq!(
                detect_format_reader_async(&mut bytes.as_slice())
                    .await
                    .unwrap(),
                format,
                "{hex}"
            );
            assert_eq!(
                detect_format_seekable_async(&mut cursor).await.unwrap(),
                format,
                "{hex}"
            );
            assert_eq!(probe_file_async(path).await.unwrap(), info, "{hex}");
            assert_eq!(
                probe_reader_async(&mut bytes.as_slice()).await.unwrap(),
                info,
                "{hex}"
            );
            assert_eq!(
                probe_seekable_async(&mut cursor).await.unwrap(),
                info,
                "{hex}"
            );
        });
        count += 1;
        formats.insert(format);
    }
    assert_eq!(count, 7133, "incomplete reference corpus");
    assert_eq!(formats.len(), 15, "expected all 14 formats and Unknown");
    println!(
        "Packaged API matched C# for {count} inputs (async feature: {}).",
        cfg!(feature = "async")
    );
}
