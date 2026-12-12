//! The four formats the host decodes, as real files: the header reader (`probe`) says what each is and how big, and the host decodes
//! each to the pixels it should. The files are made with an encoder of their own (`image`), so the readers are not checked against
//! bytes they were written from. The forms of a header an encoder does not make (a lossy WebP, an extended WebP, a progressive JPEG
//! with its frame header after other segments) are written by hand from the specifications.

use canvas_images_rune::probe::{CORRUPT, Format, TOO_BIG, UNSUPPORTED, probe};
use canvas_images_rune::{AssetState, Assets, ImageHost};
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;

mod wait;
use wait::wait_decoded;

fn encode(format: ImageFormat, w: u32, h: u32) -> Vec<u8> {
    let rgba = RgbaImage::from_fn(w, h, |x, y| {
        image::Rgba([(x * 40) as u8, (y * 60) as u8, 90, 255])
    });
    let img = match format {
        // The JPEG encoder takes no alpha.
        ImageFormat::Jpeg => DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(rgba).to_rgb8()),
        _ => DynamicImage::ImageRgba8(rgba),
    };
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).expect("encoded");
    out.into_inner()
}

const ID: &str = "7777777777777777777777777777777777777777777777777777777777777777";

/// Decode `bytes` through the host and give the state the asset settles in.
fn decode(bytes: Vec<u8>) -> AssetState {
    let host = ImageHost::new();
    let assets = host.assets();
    // The scene names the asset, so the host asks for it.
    let nodes: Vec<meldframe_protocol::Node> = serde_json::from_value(serde_json::json!([
        {"id": "page", "type": "frame", "x": 0, "y": 0, "w": 100, "h": 100},
        {"id": "r", "type": "rect", "parentId": "page", "x": 0, "y": 0, "w": 50, "h": 50,
         "image": {"assetId": ID, "fit": "cover"}}
    ]))
    .expect("nodes");
    let app = meldframe_app::App::new("user:test", "test", 1, nodes, 0).expect("a file");

    assert_eq!(host.pump(&app), [ID]);
    host.bytes(ID, bytes);
    wait_decoded(&host);
    assets.state(ID)
}

#[test]
fn each_format_is_read_by_its_magic_number_and_decodes_to_its_size() {
    for (format, kind) in [
        (ImageFormat::Png, Format::Png),
        (ImageFormat::Jpeg, Format::Jpeg),
        (ImageFormat::Gif, Format::Gif),
        (ImageFormat::WebP, Format::Webp),
    ] {
        let bytes = encode(format, 5, 3);
        let p = probe(&bytes).unwrap_or_else(|e| panic!("{format:?}: {e}"));
        assert_eq!((p.format, p.width, p.height), (kind, 5, 3), "{format:?}");
        let AssetState::Ready(pixels) = decode(bytes) else {
            panic!("{format:?} did not decode");
        };
        assert_eq!(pixels.size(), (5, 3), "{format:?}");
    }
}

#[test]
fn a_file_is_read_by_its_bytes_and_never_by_a_name_it_does_not_carry() {
    // A GIF is a GIF whatever it is called, and a PNG header on other bytes is a PNG header: the bytes decide.
    let gif = encode(ImageFormat::Gif, 2, 2);
    assert_eq!(probe(&gif).map(|p| p.format), Ok(Format::Gif));
    let mut not_png = encode(ImageFormat::Png, 2, 2);
    not_png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\x0b");
    assert_eq!(probe(&not_png), Err(UNSUPPORTED));
}

#[test]
fn an_animated_gif_shows_its_first_frame() {
    let mut out = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
        for shade in [10u8, 200] {
            let frame =
                image::Frame::new(RgbaImage::from_pixel(6, 4, image::Rgba([shade, 0, 0, 255])));
            enc.encode_frame(frame).expect("a frame");
        }
    }
    assert_eq!(probe(&out).map(|p| (p.width, p.height)), Ok((6, 4)));
    let AssetState::Ready(pixels) = decode(out) else {
        panic!("an animation did not decode");
    };
    assert_eq!(pixels.size(), (6, 4));
}

/// The chunks of a RIFF container around `body`, the way a WebP file starts.
fn riff(chunk: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend(((4 + 8 + body.len()) as u32).to_le_bytes());
    b.extend(b"WEBP");
    b.extend(chunk);
    b.extend((body.len() as u32).to_le_bytes());
    b.extend(body);
    b
}

#[test]
fn the_other_headers_of_webp_and_jpeg_are_read_from_the_specification() {
    // Lossy: a frame tag of three bytes, the start code, then 14 bits of width and height under two bits of scale each.
    let mut lossy = vec![0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A];
    lossy.extend((321u16 | 0xC000).to_le_bytes());
    lossy.extend(123u16.to_le_bytes());
    assert_eq!(
        probe(&riff(b"VP8 ", &lossy)).map(|p| (p.width, p.height)),
        Ok((321, 123))
    );
    // Extended: flags, three reserved bytes, then the canvas as 24-bit sizes less one.
    let mut extended = vec![0, 0, 0, 0];
    extended.extend(&2999u32.to_le_bytes()[..3]);
    extended.extend(&1999u32.to_le_bytes()[..3]);
    assert_eq!(
        probe(&riff(b"VP8X", &extended)).map(|p| (p.width, p.height)),
        Ok((3000, 2000))
    );
    // An extended header that claims the largest canvas the format has is refused for its size, not read as small.
    let mut huge = vec![0, 0, 0, 0];
    huge.extend(&0x00FF_FFFFu32.to_le_bytes()[..3]);
    huge.extend(&0x00FF_FFFFu32.to_le_bytes()[..3]);
    assert_eq!(probe(&riff(b"VP8X", &huge)), Err(TOO_BIG));
    // A lossy frame whose start code is wrong is no frame.
    let mut bad = lossy.clone();
    bad[3] = 0;
    assert_eq!(probe(&riff(b"VP8 ", &bad)), Err(CORRUPT));

    // JPEG: segments with a length, the frame header after an application segment and a table; fill bytes before a marker are skipped.
    let mut jpeg = vec![0xFF, 0xD8];
    jpeg.extend([0xFF, 0xE0, 0x00, 0x05, 1, 2, 3]);
    jpeg.extend([0xFF, 0xFF, 0xFF, 0xDB, 0x00, 0x03, 0]);
    // A progressive frame: length, precision, height (4000), width (3000), one component.
    jpeg.extend([0xFF, 0xC2, 0x00, 0x0B, 8]);
    jpeg.extend(4000u16.to_be_bytes());
    jpeg.extend(3000u16.to_be_bytes());
    jpeg.extend([1, 1, 0x11, 0]);
    assert_eq!(
        probe(&jpeg).map(|p| (p.format, p.width, p.height)),
        Ok((Format::Jpeg, 3000, 4000))
    );
    // A segment that says it is shorter than its own length field is no segment, so the file is not read on past it.
    let short = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x01, 0xFF, 0xC0];
    assert_eq!(probe(&short), Err(CORRUPT));
}
