//! A video's length and picture size from its container header, without decoding a frame
//! (maintainer's answer D3, 2026-12-16). MP4 and the ISO base media family (`moov/mvhd`,
//! `moov/trak/tkhd`, ISO/IEC 14496-12) and Matroska/WebM (EBML: `Segment/Info`,
//! `Segment/Tracks/TrackEntry/Video`). Pure and bounds-checked; it reads only the bytes it is
//! given, so an MP4 whose index sits after a large `mdat` past the read cap reports no length.

/// What a video's header says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoInfo {
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    let s = b.get(at..at.checked_add(n)?)?;
    Some(s.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x)))
}

/// The child boxes of an MP4 box body: `(type, body)`.
fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let size = be(b, at, 4)?;
        let kind = b.get(at + 4..at + 8)?;
        let (header, size) = match size {
            1 => (16, be(b, at + 8, 8)?),
            0 => (8, (b.len() - at) as u64),
            s => (8, s),
        };
        let size = usize::try_from(size).ok()?;
        if size < header {
            return None;
        }
        // A box running past what was read is cut to it (the read may stop inside `mdat`).
        let end = at.checked_add(size)?.min(b.len());
        let body = b.get(at + header..end)?;
        at = end;
        Some((kind, body))
    })
}

/// Length and size of an MP4 (or MOV, M4V, 3GP).
pub fn mp4(b: &[u8]) -> VideoInfo {
    let mut info = VideoInfo::default();
    let Some((_, moov)) = boxes(b).find(|(k, _)| *k == b"moov") else {
        return info;
    };
    for (kind, body) in boxes(moov) {
        match kind {
            b"mvhd" => {
                let v1 = body.first() == Some(&1);
                let (scale_at, dur_at, dur_len) = if v1 { (20, 24, 8) } else { (12, 16, 4) };
                if let (Some(scale), Some(dur)) = (be(body, scale_at, 4), be(body, dur_at, dur_len))
                    && scale > 0
                    && dur != u64::from(u32::MAX)
                    && dur != u64::MAX
                {
                    info.duration_ms = Some(dur.saturating_mul(1000) / scale);
                }
            }
            b"trak" if info.width.is_none() => {
                if let Some((_, tkhd)) = boxes(body).find(|(k, _)| *k == b"tkhd") {
                    let at = if tkhd.first() == Some(&1) { 88 } else { 76 };
                    let w = be(tkhd, at, 4).map(|v| (v >> 16) as u32);
                    let h = be(tkhd, at + 4, 4).map(|v| (v >> 16) as u32);
                    if let (Some(w), Some(h)) = (w, h)
                        && w > 0
                        && h > 0
                    {
                        info.width = Some(w);
                        info.height = Some(h);
                    }
                }
            }
            _ => {}
        }
    }
    info
}

/// An EBML variable-length integer at `at`: `(value, length)`. IDs keep their marker bit.
fn vint(b: &[u8], at: usize, keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.get(at)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return None;
    }
    let mut v = u64::from(if keep_marker {
        first
    } else {
        first & ((0xFFu16 >> len) as u8)
    });
    for i in 1..len {
        v = (v << 8) | u64::from(*b.get(at + i)?);
    }
    // All value bits set means "unknown size": the element runs to the end of its parent.
    let unknown = !keep_marker && v == (1u64 << (7 * len)) - 1;
    Some((if unknown { u64::MAX } else { v }, len))
}

/// The child elements of an EBML body: `(id, body)`.
fn elements(b: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let (id, il) = vint(b, at, true)?;
        let (size, sl) = vint(b, at + il, false)?;
        let start = at + il + sl;
        let end = if size == u64::MAX {
            b.len()
        } else {
            start.checked_add(usize::try_from(size).ok()?)?.min(b.len())
        };
        let body = b.get(start..end)?;
        at = end;
        Some((id, body))
    })
}

fn float(b: &[u8]) -> Option<f64> {
    match b.len() {
        4 => Some(f64::from(f32::from_bits(be(b, 0, 4)? as u32))),
        8 => Some(f64::from_bits(be(b, 0, 8)?)),
        _ => None,
    }
}

fn uint(b: &[u8]) -> Option<u64> {
    (!b.is_empty() && b.len() <= 8)
        .then(|| be(b, 0, b.len()))
        .flatten()
}

/// Length and size of a Matroska or WebM file.
pub fn matroska(b: &[u8]) -> VideoInfo {
    const SEGMENT: u64 = 0x1853_8067;
    const INFO: u64 = 0x1549_A966;
    const TRACKS: u64 = 0x1654_AE6B;
    const TIMESCALE: u64 = 0x2A_D7B1;
    const DURATION: u64 = 0x4489;
    const ENTRY: u64 = 0xAE;
    const VIDEO: u64 = 0xE0;
    const WIDTH: u64 = 0xB0;
    const HEIGHT: u64 = 0xBA;
    let mut info = VideoInfo::default();
    let Some((_, segment)) = elements(b).find(|(id, _)| *id == SEGMENT) else {
        return info;
    };
    for (id, body) in elements(segment) {
        match id {
            INFO => {
                let mut scale = 1_000_000u64;
                let mut duration = None;
                for (id, v) in elements(body) {
                    match id {
                        TIMESCALE => scale = uint(v).unwrap_or(scale),
                        DURATION => duration = float(v),
                        _ => {}
                    }
                }
                if let Some(d) = duration.filter(|d| d.is_finite() && *d >= 0.) {
                    info.duration_ms = Some((d * scale as f64 / 1_000_000.) as u64);
                }
            }
            TRACKS if info.width.is_none() => {
                for (_, entry) in elements(body).filter(|(id, _)| *id == ENTRY) {
                    if let Some((_, video)) = elements(entry).find(|(id, _)| *id == VIDEO) {
                        for (id, v) in elements(video) {
                            match id {
                                WIDTH => info.width = uint(v).map(|x| x as u32),
                                HEIGHT => info.height = uint(v).map(|x| x as u32),
                                _ => {}
                            }
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
        if info.duration_ms.is_some() && info.width.is_some() {
            break;
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(body);
        b
    }

    /// A minimal MP4: ftyp, moov (mvhd v0 at 1000 units/s for 42.5 s, a 1920x1080 track), mdat.
    pub(crate) fn sample_mp4() -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&42_500u32.to_be_bytes());
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
        let trak = mp4_box(b"trak", &mp4_box(b"tkhd", &tkhd));
        let mut moov_body = mp4_box(b"mvhd", &mvhd);
        moov_body.extend_from_slice(&trak);
        let mut out = mp4_box(b"ftyp", b"isom\0\0\0\0");
        out.extend_from_slice(&mp4_box(b"moov", &moov_body));
        out.extend_from_slice(&mp4_box(b"mdat", &[0u8; 64]));
        out
    }

    #[test]
    fn reads_an_mp4_header() {
        let info = mp4(&sample_mp4());
        assert_eq!(
            info,
            VideoInfo {
                duration_ms: Some(42_500),
                width: Some(1920),
                height: Some(1080)
            }
        );
        // Cut short before moov: nothing known, and no panic.
        assert_eq!(mp4(&sample_mp4()[..20]), VideoInfo::default());
        // A box claiming a size smaller than its header stops the walk.
        assert_eq!(mp4(b"\0\0\0\x04moov"), VideoInfo::default());
        assert_eq!(mp4(&[]), VideoInfo::default());
    }

    fn el(id: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b = id.to_vec();
        b.push(0x80 | body.len() as u8); // one-byte size, bodies under 127 bytes
        b.extend_from_slice(body);
        b
    }

    #[test]
    fn reads_a_webm_header() {
        let mut info = el(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]); // 1 ms units
        info.extend_from_slice(&el(&[0x44, 0x89], &12_345f64.to_be_bytes()));
        let video = el(
            &[0xE0],
            &[el(&[0xB0], &[0x02, 0x80]), el(&[0xBA], &[0x01, 0xE0])].concat(),
        );
        let tracks = el(&[0x16, 0x54, 0xAE, 0x6B], &el(&[0xAE], &video));
        let segment_body = [el(&[0x15, 0x49, 0xA9, 0x66], &info), tracks].concat();
        // A segment of unknown size (all ones), as live recordings write.
        let mut file = el(&[0x1A, 0x45, 0xDF, 0xA3], b"webm");
        file.extend_from_slice(&[
            0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ]);
        file.extend_from_slice(&segment_body);
        assert_eq!(
            matroska(&file),
            VideoInfo {
                duration_ms: Some(12_345),
                width: Some(640),
                height: Some(480)
            }
        );
        assert_eq!(matroska(&file[..10]), VideoInfo::default());
        assert_eq!(matroska(&[0x00, 0x00]), VideoInfo::default());
    }
}
