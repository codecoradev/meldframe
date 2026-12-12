//! What the host reads of an image's own header before it hands the bytes to a decoder: the format (by its magic number, never by
//! a name or a type the server or the file claims) and the size it says it has. A header that says nothing of this host's formats,
//! or one that says a size no image of the workspace may have, is refused here, so a hostile file never reaches a decoder: the
//! checks cost a few bytes of reading and no allocation.
//!
//! The four formats are those the server stores (`crates/features/assets`: PNG, JPEG, WebP and GIF). An SVG, an AVIF, a BMP or an
//! ICO, which the toolkit's cache would also decode, is `unsupported`: the server never stores one, and a file that names such an id
//! is not an image of this workspace.
//!
//! The size read here is the header's claim. A decoder that finds the data does not match it fails, and a truncated file fails in
//! the decoder; the header is the cheap first line, not the only one ([`crate::ImageHost`] has the others).

/// The longest side an image may claim, in pixels: the toolkit's own limit (it refuses more).
pub const MAX_SIDE: u32 = 8192;
/// The most pixels an image may claim, width times height: 24 million, 96 MiB decoded at four bytes a pixel, which is the most one
/// decoder holds at once while it works.
pub const MAX_SOURCE_PIXELS: u64 = 24_000_000;

/// The code of a file that is not one of the four formats.
pub const UNSUPPORTED: &str = "unsupported";
/// The code of a file whose header is cut short, says a size of nothing, or cannot be read.
pub const CORRUPT: &str = "corrupt";
/// The code of an image that claims more than [`MAX_SIDE`] a side or [`MAX_SOURCE_PIXELS`] in all.
pub const TOO_BIG: &str = "image_too_big";

/// The formats the host decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

/// What a header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

impl Probe {
    /// The pixels the header claims.
    pub fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// The format and the size the header of `bytes` claims, or the code of why this file is not an image to decode.
pub fn probe(bytes: &[u8]) -> Result<Probe, &'static str> {
    let (format, size) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (Format::Png, png(bytes))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        (Format::Jpeg, jpeg(bytes))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (Format::Gif, gif(bytes))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        (Format::Webp, webp(bytes))
    } else {
        return Err(UNSUPPORTED);
    };
    let (width, height) = size.ok_or(CORRUPT)?;
    if width == 0 || height == 0 {
        return Err(CORRUPT);
    }
    let probe = Probe {
        format,
        width,
        height,
    };
    if width > MAX_SIDE || height > MAX_SIDE || probe.pixels() > MAX_SOURCE_PIXELS {
        return Err(TOO_BIG);
    }
    Ok(probe)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 3)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

/// The first chunk of a PNG is its header: 13 bytes, `IHDR`, width and height as big-endian words.
fn png(b: &[u8]) -> Option<(u32, u32)> {
    if be32(b, 8)? != 13 || b.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((be32(b, 16)?, be32(b, 20)?))
}

/// The logical screen of a GIF: two little-endian words after the signature.
fn gif(b: &[u8]) -> Option<(u32, u32)> {
    Some((le16(b, 6)?, le16(b, 8)?))
}

/// The first chunk of a WebP says which of its three forms the file is: lossy (`VP8 `), lossless (`VP8L`) or extended (`VP8X`, which
/// has the canvas).
fn webp(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        b"VP8 " => {
            // The frame tag is three bytes, then the start code, then 14-bit width and height with 2 bits of scale each.
            if b.get(23..26)? != [0x9D, 0x01, 0x2A] {
                return None;
            }
            Some((le16(b, 26)? & 0x3FFF, le16(b, 28)? & 0x3FFF))
        }
        b"VP8L" => {
            if *b.get(20)? != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8X" => Some((le24(b, 24)? + 1, le24(b, 27)? + 1)),
        _ => None,
    }
}

/// A JPEG is a run of marker segments; the first start-of-frame one has the size. A file that reaches the start of the scan, or the
/// end of the bytes, with none is not readable.
fn jpeg(b: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        // A marker is 0xFF and its code; any number of 0xFF fill bytes may come before the code.
        if *b.get(at)? != 0xFF {
            return None;
        }
        while *b.get(at + 1)? == 0xFF {
            at += 1;
        }
        let code = *b.get(at + 1)?;
        at += 2;
        match code {
            // Markers with no length: a restart, the start of the image and a temporary one.
            0x01 | 0xD0..=0xD8 => {}
            // The start of the scan or the end of the image before any frame header.
            0xD9 | 0xDA => return None,
            // The frame headers (baseline, extended, progressive, lossless, and their arithmetic forms), not the table markers
            // 0xC4 (huffman), 0xC8 (reserved) and 0xCC (arithmetic conditioning) between them.
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                // length, precision, height, width
                return Some((be16(b, at + 5)?, be16(b, at + 3)?));
            }
            _ => {
                let length = be16(b, at)? as usize;
                if length < 2 {
                    return None;
                }
                at += length;
            }
        }
    }
}
