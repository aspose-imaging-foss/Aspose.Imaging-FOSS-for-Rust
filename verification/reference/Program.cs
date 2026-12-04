using System;
using System.Collections.Generic;
using System.IO;
using System.Globalization;
using Aspose.Imaging.Foss;
using static Aspose.Imaging.Foss.Tests.SampleImages;

var seeds = new[] {
    Png(80, 60), Jpeg(81, 61), Gif(82, 62), Bmp(83, -63), BmpCore(24, 32),
    WebPLossless(84, 64), Ico(32, 32), TiffWithPages(85, 65, 8, 2), Psd(86, 66),
    Emf(87, 67), Wmf(88, 68), DicomWithPixelInfo(89, 69, 16), DjVu(90, 70),
    Avif(91, 71), Heic(92, 72), Heif("mif1", new[] { "avif" }, new[] { (12u, 9u) }),
    Heif("heic", Array.Empty<string>(), new[] { (4032u, 3024u), (512u, 300u) }, 7,
        new[] { (4u, new[] { 1, 2 }), (7u, new[] { 1, 3 }) }),
    Heif("mif1", new[] { "avis" }, new[] { (4000u, 3000u), (640u, 480u) }, 0x10001,
        new[] { (0x10001u, new[] { 3 }) }, pitmVersion: 1, ipmaVersion: 1, wideIpmaIndices: true),
    Heif("heic", Array.Empty<string>(), new[] { (2000000000u, 2000000000u), (1999999999u, 2000000001u) }),
    // Extended-size meta extends beyond the file and is clamped to its end.
    [.. Avif(21, 13)[..16], .. Convert.FromHexString("000000016D657461FFFFFFFFFFFFFFFF"), .. Avif(21, 13)[24..]],
    BmpWithHeaderSize(16, 320, 240), BmpWithHeaderSize(64, 320, -240, 32),
    BmpWithHeaderSize(108, 50, 1), BmpWithHeaderSize(124, 20, -30),
    Bmp(-10, int.MinValue, 0), BmpCore(65535, 1, 0), Ico(0, 16, 32, 4),
    Ico(32, 0, 0), Ico(24, 24, imageCount: 0), Psd(-1, 1024, 16),
    EmfWithBounds(int.MinValue, 0, int.MaxValue, 9), EmfWithBounds(10, 11, 10, 11),
    EmfWithBounds(0, 0, -1, -1), WmfWithBounds(3000, 1500, 0, 0, 1440),
    WmfWithBounds(0, 0, 1, 2, 0), WmfWithBounds(-1, -4, 10, 20, 100),
    Convert.FromHexString("01000900000300000000000000000000"),
    Jpeg(512, 0, 12), JpegEndingAfterMarker(), JpegWithZeroSegmentLength(),
    GifWithFrames(39, 21, 3), GifWithoutFrames(39, 21),
    WebPLossy(100, 25), WebPExtended(250, 30),
    TiffWithSelfReferencingIfd(513, 600, 16),
    TiffWithEntries(new[] { (256, 4, 1u, 90000u), (257, 3, 2u, 0x12345678u),
        (258, 3, 3u, TiffTrailerOffset(3)) }, new byte[] { 12, 0, 8, 0, 8, 0 }),
    Convert.FromHexString("4D4D002A00000008000301000004000000010001117001010003000000020200012301020003000000030000003200000008001000080008"),
    Convert.FromHexString("49492A0001"),
    Dicom(), DicomWithOversizedTransferSyntaxLength(),
    DicomWithPixelInfo(512, 257, 16, ImplicitVrLittleEndian),
    DicomWithPixelInfo(512, 257, 16, ExplicitVrBigEndian),
    DicomWithPixelInfo(512, 257, 16, "1.2.840.10008.1.2.4.50"),
    // A row followed by Pixel Data, with a column-like byte pattern in its payload.
    [.. Dicom(), .. Convert.FromHexString("28001000555302000002E07F10004F5700000A00000028001100555302000101")],
    // An undefined-length sequence before the column element.
    [.. Dicom(), .. Convert.FromHexString("280010005553020000020800111153510000FFFFFFFF28001100555302000101")],
    DjVuMultiPage(320, 240, 3), DjVuMultiPage(12, 8, 2, bundled: false),
    File.ReadAllBytes(Path.Combine(args[0], "animation.png")),
    File.ReadAllBytes(Path.Combine(args[0], "animation.webp"))
};
var seen = new HashSet<string>();
static string Field(int? value) => value?.ToString(CultureInfo.InvariantCulture) ?? "null";

void Emit(byte[] bytes)
{
    var hex = Convert.ToHexString(bytes);
    if (!seen.Add(hex)) return;
    var detected = ImageProbe.DetectFormat(bytes);
    var info = ImageProbe.Probe(bytes);
    Console.WriteLine(string.Join('\t', hex, detected.ToString(), info.Format.ToString(),
        Field(info.Width), Field(info.Height), Field(info.BitDepth), Field(info.FrameCount)));
}

foreach (var sample in seeds)
{
    for (int n = 0; n <= sample.Length; n++) Emit(sample[..n]);
    for (int i = 0; i < sample.Length; i++)
    {
        var changed = (byte[])sample.Clone();
        changed[i] ^= 0xff;
        Emit(changed);
    }
    // An overlapping DICOM marker tests handler priority.
    var overlap = new byte[132];
    Array.Copy(sample, overlap, Math.Min(sample.Length, 128));
    "DICM"u8.CopyTo(overlap.AsSpan(128));
    Emit(overlap);
}
