//! An image's width and height from its header, without decoding it. Pure; every read is
//! bounds-checked, so a cut-short or hostile header gives `None`, never a panic.

use super::ImageFormat;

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
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn le24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 3)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

/// `(width, height)` in pixels from the start of an image file.
pub fn dimensions(format: ImageFormat, b: &[u8]) -> Option<(u32, u32)> {
    let dims = match format {
        // IHDR is always the first chunk.
        ImageFormat::Png => (be32(b, 16)?, be32(b, 20)?),
        ImageFormat::Gif => (le16(b, 6)?, le16(b, 8)?),
        ImageFormat::Bmp => {
            let w = le32(b, 18)? as i32;
            let h = le32(b, 22)? as i32;
            (w.unsigned_abs(), h.unsigned_abs())
        }
        ImageFormat::Jpeg => jpeg(b)?,
        ImageFormat::Webp => webp(b)?,
        // The first image in the directory; 0 means 256.
        ImageFormat::Ico => {
            let w = u32::from(*b.get(6)?);
            let h = u32::from(*b.get(7)?);
            (if w == 0 { 256 } else { w }, if h == 0 { 256 } else { h })
        }
        ImageFormat::Svg => svg(b)?,
        ImageFormat::Tiff => tiff(b)?,
    };
    (dims.0 > 0 && dims.1 > 0).then_some(dims)
}

/// Walks the JPEG markers to the first start-of-frame.
fn jpeg(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let len = be16(b, i + 2)? as usize;
        let sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if sof {
            return Some((be16(b, i + 7)?, be16(b, i + 5)?));
        }
        i += 2 + len;
    }
    None
}

fn webp(b: &[u8]) -> Option<(u32, u32)> {
    match b.get(12..16)? {
        b"VP8 " => Some((le16(b, 26)? & 0x3FFF, le16(b, 28)? & 0x3FFF)),
        b"VP8L" => {
            let bits = le32(b, 21)?;
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8X" => Some((le24(b, 24)? + 1, le24(b, 27)? + 1)),
        _ => None,
    }
}

/// The first IFD's ImageWidth (256) and ImageLength (257) tags.
fn tiff(b: &[u8]) -> Option<(u32, u32)> {
    let little = b.get(0..2)? == b"II";
    let r16 = |at| if little { le16(b, at) } else { be16(b, at) };
    let r32 = |at| if little { le32(b, at) } else { be32(b, at) };
    let ifd = r32(4)? as usize;
    let count = r16(ifd)? as usize;
    let (mut w, mut h) = (None, None);
    for n in 0..count.min(512) {
        let e = ifd + 2 + n * 12;
        let tag = r16(e)?;
        let kind = r16(e + 2)?;
        let value = if kind == 3 { r16(e + 8)? } else { r32(e + 8)? };
        match tag {
            256 => w = Some(value),
            257 => h = Some(value),
            _ => {}
        }
    }
    Some((w?, h?))
}

/// `width` and `height` on the root `<svg>` element in plain numbers or `px`, else the
/// `viewBox` size.
fn svg(b: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(&b[..b.len().min(64 * 1024)]).ok()?;
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let attr = |name: &str| -> Option<&str> {
        let key = format!(" {name}=");
        let at = tag.find(&key)? + key.len();
        let quote = tag[at..].chars().next()?;
        let rest = &tag[at + 1..];
        Some(&rest[..rest.find(quote)?])
    };
    let num = |v: &str| -> Option<u32> {
        let v = v.trim().trim_end_matches("px");
        let f: f64 = v.parse().ok()?;
        (f.is_finite() && f > 0. && f < 1e6).then(|| f.round() as u32)
    };
    if let (Some(w), Some(h)) = (attr("width").and_then(num), attr("height").and_then(num)) {
        return Some((w, h));
    }
    let vb: Vec<&str> = attr("viewBox")?
        .split([' ', ','])
        .filter(|s| !s.is_empty())
        .collect();
    Some((num(vb.get(2)?)?, num(vb.get(3)?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_gif_bmp_ico_headers() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(dimensions(ImageFormat::Png, &png), Some((640, 480)));
        assert_eq!(dimensions(ImageFormat::Png, &png[..18]), None, "cut short");
        assert_eq!(
            dimensions(ImageFormat::Gif, b"GIF89a\x20\x00\x10\x00"),
            Some((32, 16))
        );
        let mut bmp = vec![0u8; 26];
        bmp[18..22].copy_from_slice(&10i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&(-20i32).to_le_bytes());
        assert_eq!(dimensions(ImageFormat::Bmp, &bmp), Some((10, 20)));
        assert_eq!(
            dimensions(ImageFormat::Ico, b"\0\0\x01\0\x01\0\0\x30"),
            Some((256, 48))
        );
    }

    #[test]
    fn jpeg_webp_tiff_and_svg_headers() {
        // SOI, an APP0 of 4 bytes, then SOF0 with height 100 and width 200.
        let jpeg = b"\xFF\xD8\xFF\xE0\x00\x04ab\xFF\xC0\x00\x11\x08\x00\x64\x00\xC8\x03";
        assert_eq!(dimensions(ImageFormat::Jpeg, jpeg), Some((200, 100)));
        assert_eq!(dimensions(ImageFormat::Jpeg, b"\xFF\xD8\x00"), None);
        let mut vp8x = b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0".to_vec();
        vp8x.extend_from_slice(&[99, 0, 0, 49, 0, 0]);
        assert_eq!(dimensions(ImageFormat::Webp, &vp8x), Some((100, 50)));
        // Little-endian TIFF, one IFD at 8 with width 7 (short) and height 9 (long).
        let mut tiff = b"II*\0\x08\0\0\0\x02\0".to_vec();
        tiff.extend_from_slice(&[0, 1, 3, 0, 1, 0, 0, 0, 7, 0, 0, 0]);
        tiff.extend_from_slice(&[1, 1, 4, 0, 1, 0, 0, 0, 9, 0, 0, 0]);
        assert_eq!(dimensions(ImageFormat::Tiff, &tiff), Some((7, 9)));
        let svg = br#"<?xml version="1.0"?><svg xmlns="x" width="24px" height='12'>"#;
        assert_eq!(dimensions(ImageFormat::Svg, svg), Some((24, 12)));
        let vb = br#"<svg viewBox="0 0 300 150" xmlns="x"></svg>"#;
        assert_eq!(dimensions(ImageFormat::Svg, vb), Some((300, 150)));
        assert_eq!(dimensions(ImageFormat::Svg, b"<svg width=\"100%\">"), None);
        // A hostile TIFF pointing past the end.
        assert_eq!(
            dimensions(ImageFormat::Tiff, b"II*\0\xff\xff\xff\x7f"),
            None
        );
    }
}
