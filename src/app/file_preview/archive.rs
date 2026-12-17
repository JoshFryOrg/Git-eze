//! An archive's file list, read and never extracted (maintainer's answer D1, 2026-12-16: our own
//! reader). Zip from its central directory (PKWARE APPNOTE 4.3.12, 4.3.16, zip64 in 4.3.14 and
//! 4.5.3), tar from its 512-byte headers (POSIX ustar, with GNU long names and pax `path`).
//! Nothing is decompressed for a zip; a `.tar.gz` is decompressed as a stream with only its
//! headers kept, and stops at [`MAX_UNPACKED`] bytes. Sizes are what the archive claims (a zip
//! bomb lists its claimed sizes and nothing more). Pure.

use std::io::Read;

/// The most entries listed; the rest are counted as cut short.
pub const MAX_ENTRIES: usize = 20_000;

/// The most bytes a compressed tar is unpacked to while listing it (its contents are thrown
/// away as they stream past, so this bounds time, not memory).
pub const MAX_UNPACKED: u64 = 512 * 1024 * 1024;

/// One file in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    /// Its size unpacked, as the archive states it.
    pub size: u64,
    /// Its size packed (zip only).
    pub compressed: Option<u64>,
    /// Its content checksum (zip's CRC-32), so a same-size change is still seen.
    pub crc: Option<u32>,
}

/// An archive's list of files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// Stopped early ([`MAX_ENTRIES`], [`MAX_UNPACKED`]): the list is not complete.
    pub cut_short: bool,
}

/// Why an archive could not be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveError {
    /// The file ends before its directory or a header does.
    Truncated,
    /// The bytes are not an archive of that kind (or are damaged).
    Damaged,
}

fn le16(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    )))
}
fn le32(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    )))
}
fn le64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        b.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

/// Lists a zip archive from its central directory.
pub fn list_zip(b: &[u8]) -> Result<Listing, ArchiveError> {
    const EOCD: &[u8] = b"PK\x05\x06";
    // The end record is 22 bytes plus a comment of at most 65535.
    let from = b.len().saturating_sub(22 + 65_535);
    let eocd = (from..=b.len().saturating_sub(22))
        .rev()
        .find(|&i| b.get(i..i + 4) == Some(EOCD))
        .ok_or(ArchiveError::Truncated)?;
    let mut count = le16(b, eocd + 10).ok_or(ArchiveError::Truncated)?;
    let mut offset = le32(b, eocd + 16).ok_or(ArchiveError::Truncated)?;
    // Zip64: the locator sits just before the end record and points at the zip64 end record.
    if (count == 0xFFFF || offset == 0xFFFF_FFFF)
        && eocd >= 20
        && b.get(eocd - 20..eocd - 16) == Some(b"PK\x06\x07")
    {
        let at = le64(b, eocd - 20 + 8).ok_or(ArchiveError::Truncated)? as usize;
        if b.get(at..at.saturating_add(4)) != Some(b"PK\x06\x06") {
            return Err(ArchiveError::Damaged);
        }
        count = le64(b, at + 32).ok_or(ArchiveError::Truncated)?;
        offset = le64(b, at + 48).ok_or(ArchiveError::Truncated)?;
    }
    let mut at = usize::try_from(offset).map_err(|_| ArchiveError::Damaged)?;
    let mut out = Listing::default();
    for _ in 0..count {
        if out.entries.len() >= MAX_ENTRIES {
            out.cut_short = true;
            break;
        }
        if b.get(at..at.saturating_add(4)) != Some(b"PK\x01\x02") {
            return Err(if at >= b.len() {
                ArchiveError::Truncated
            } else {
                ArchiveError::Damaged
            });
        }
        let field = |o: usize, f: fn(&[u8], usize) -> Option<u64>| {
            f(b, at + o).ok_or(ArchiveError::Truncated)
        };
        let crc = field(16, le32)? as u32;
        let mut compressed = field(20, le32)?;
        let mut size = field(24, le32)?;
        let name_len = field(28, le16)? as usize;
        let extra_len = field(30, le16)? as usize;
        let comment_len = field(32, le16)? as usize;
        let name_at = at + 46;
        let name = b
            .get(name_at..name_at + name_len)
            .ok_or(ArchiveError::Truncated)?;
        let extra = b
            .get(name_at + name_len..name_at + name_len + extra_len)
            .ok_or(ArchiveError::Truncated)?;
        // Zip64 sizes live in the extra field, in this order, only for the fields set to all ones.
        let mut e = 0;
        while e + 4 <= extra.len() {
            let id = le16(extra, e).unwrap_or(0);
            let len = le16(extra, e + 2).unwrap_or(0) as usize;
            if id == 1 {
                let mut p = e + 4;
                if size == 0xFFFF_FFFF {
                    size = le64(extra, p).ok_or(ArchiveError::Truncated)?;
                    p += 8;
                }
                if compressed == 0xFFFF_FFFF {
                    compressed = le64(extra, p).ok_or(ArchiveError::Truncated)?;
                }
                break;
            }
            e += 4 + len;
        }
        let path = String::from_utf8_lossy(name).into_owned();
        if !path.ends_with('/') {
            out.entries.push(Entry {
                path,
                size,
                compressed: Some(compressed),
                crc: Some(crc),
            });
        }
        at = name_at + name_len + extra_len + comment_len;
    }
    Ok(out)
}

/// A tar header's number: octal text, or GNU's base-256 for large values.
fn tar_number(field: &[u8]) -> Option<u64> {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        let mut v: u64 = u64::from(field[0] & 0x7F);
        for &b in &field[1..] {
            v = v.checked_mul(256)?.checked_add(u64::from(b))?;
        }
        return Some(v);
    }
    let text = std::str::from_utf8(field).ok()?;
    let text = text.trim_matches(|c: char| c == '\0' || c == ' ');
    if text.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(text, 8).ok()
}

fn tar_text(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// Lists a tar stream, reading its headers and skipping each file's content.
fn list_tar_stream(r: &mut dyn Read, out: &mut Listing) -> Result<(), ArchiveError> {
    let mut long_name: Option<String> = None;
    let mut header = [0u8; 512];
    loop {
        // A clean end (no end-of-archive blocks) is accepted.
        if !read_block(r, &mut header)? {
            return Ok(());
        }
        if header.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let size = tar_number(&header[124..136]).ok_or(ArchiveError::Damaged)?;
        let kind = header[156];
        let padded = size
            .div_ceil(512)
            .checked_mul(512)
            .ok_or(ArchiveError::Damaged)?;
        match kind {
            // GNU long name, and pax extended headers: their content names the next entry.
            b'L' | b'x' => {
                let take = padded.min(64 * 1024);
                let mut data = vec![0u8; take as usize];
                r.read_exact(&mut data)
                    .map_err(|_| ArchiveError::Truncated)?;
                skip(r, padded - take)?;
                let body = &data[..(size.min(take)) as usize];
                long_name = if kind == b'L' {
                    Some(tar_text(body))
                } else {
                    pax_path(body).or(long_name)
                };
                continue;
            }
            _ => {}
        }
        let name = long_name.take().unwrap_or_else(|| {
            let name = tar_text(&header[0..100]);
            let prefix = if &header[257..262] == b"ustar" {
                tar_text(&header[345..500])
            } else {
                String::new()
            };
            if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            }
        });
        // Regular files only (`0`, or NUL in old archives); folders and links are not listed.
        if matches!(kind, b'0' | 0 | b'7') {
            if out.entries.len() >= MAX_ENTRIES {
                out.cut_short = true;
                return Ok(());
            }
            out.entries.push(Entry {
                path: name,
                size,
                compressed: None,
                crc: None,
            });
        }
        skip(r, padded)?;
    }
}

/// The `path` record of a pax extended header (`<len> path=<value>\n`).
fn pax_path(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    text.lines()
        .filter_map(|l| l.split_once(' ').map(|(_, kv)| kv))
        .find_map(|kv| kv.strip_prefix("path=").map(str::to_string))
}

/// Reads one 512-byte block: `false` at a clean end of input.
fn read_block(r: &mut dyn Read, buf: &mut [u8; 512]) -> Result<bool, ArchiveError> {
    let mut got = 0;
    while got < 512 {
        match r.read(&mut buf[got..]) {
            Ok(0) if got == 0 => return Ok(false),
            Ok(0) => return Err(ArchiveError::Truncated),
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(ArchiveError::Damaged),
        }
    }
    Ok(true)
}

fn skip(r: &mut dyn Read, n: u64) -> Result<(), ArchiveError> {
    let copied =
        std::io::copy(&mut r.take(n), &mut std::io::sink()).map_err(|_| ArchiveError::Damaged)?;
    if copied < n {
        return Err(ArchiveError::Truncated);
    }
    Ok(())
}

/// Lists a tar archive.
pub fn list_tar(b: &[u8]) -> Result<Listing, ArchiveError> {
    let mut out = Listing::default();
    list_tar_stream(&mut &b[..], &mut out)?;
    Ok(out)
}

/// Lists a gzip-compressed tar, unpacking at most [`MAX_UNPACKED`] bytes; past that the list
/// so far is kept and marked cut short.
pub fn list_tar_gz(b: &[u8]) -> Result<Listing, ArchiveError> {
    list_tar_gz_limited(b, MAX_UNPACKED)
}

fn list_tar_gz_limited(b: &[u8], limit: u64) -> Result<Listing, ArchiveError> {
    let mut dec = flate2::read::GzDecoder::new(b).take(limit);
    let mut out = Listing::default();
    let result = list_tar_stream(&mut dec, &mut out);
    if dec.limit() == 0 {
        out.cut_short = true;
        return Ok(out);
    }
    result.map(|()| out)
}

/// How an entry changed between two versions of an archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    /// Same path, different size or checksum.
    Modified,
}

/// One changed entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryChange {
    pub path: String,
    pub change: Change,
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
}

/// The entries that differ between `old` and `new`, sorted by path. Pure.
pub fn diff_entries(old: &[Entry], new: &[Entry]) -> Vec<EntryChange> {
    use std::collections::BTreeMap;
    let o: BTreeMap<&str, &Entry> = old.iter().map(|e| (e.path.as_str(), e)).collect();
    let n: BTreeMap<&str, &Entry> = new.iter().map(|e| (e.path.as_str(), e)).collect();
    let mut out = Vec::new();
    for (path, e) in &o {
        match n.get(path) {
            None => out.push(EntryChange {
                path: path.to_string(),
                change: Change::Removed,
                old_size: Some(e.size),
                new_size: None,
            }),
            Some(f) if f.size != e.size || f.crc != e.crc => out.push(EntryChange {
                path: path.to_string(),
                change: Change::Modified,
                old_size: Some(e.size),
                new_size: Some(f.size),
            }),
            Some(_) => {}
        }
    }
    for (path, f) in &n {
        if !o.contains_key(path) {
            out.push(EntryChange {
                path: path.to_string(),
                change: Change::Added,
                old_size: None,
                new_size: Some(f.size),
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(test)]
pub(crate) mod fixtures {
    /// A stored (uncompressed) zip with these files, built by hand to the APPNOTE layout.
    pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let offset = out.len() as u32;
            let crc = crc32(data);
            let mut local = b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0".to_vec();
            local.extend_from_slice(&crc.to_le_bytes());
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(name.as_bytes());
            local.extend_from_slice(data);
            out.extend_from_slice(&local);
            let mut c = b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0".to_vec();
            c.extend_from_slice(&crc.to_le_bytes());
            c.extend_from_slice(&(data.len() as u32).to_le_bytes());
            c.extend_from_slice(&(data.len() as u32).to_le_bytes());
            c.extend_from_slice(&(name.len() as u16).to_le_bytes());
            c.extend_from_slice(&[0; 12]);
            c.extend_from_slice(&offset.to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            central.extend_from_slice(&c);
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A ustar archive with these files.
    pub fn tar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in files {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[100..107].copy_from_slice(b"0000644");
            h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            h[156] = b'0';
            h[257..262].copy_from_slice(b"ustar");
            out.extend_from_slice(&h);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.extend_from_slice(&[0u8; 1024]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{tar, zip};
    use super::*;

    #[test]
    fn lists_a_zip_and_its_changes() {
        let old = zip(&[("word/document.xml", b"hello"), ("a.txt", b"same")]);
        let new = zip(&[
            ("word/document.xml", b"hello world"),
            ("a.txt", b"same"),
            ("word/media/image2.png", b"\x89PNG"),
        ]);
        let o = list_zip(&old).unwrap();
        assert_eq!(o.entries.len(), 2);
        assert_eq!(o.entries[0].path, "word/document.xml");
        assert_eq!((o.entries[0].size, o.entries[0].compressed), (5, Some(5)));
        let n = list_zip(&new).unwrap();
        let d = diff_entries(&o.entries, &n.entries);
        assert_eq!(
            d.iter()
                .map(|c| (c.path.as_str(), c.change))
                .collect::<Vec<_>>(),
            [
                ("word/document.xml", Change::Modified),
                ("word/media/image2.png", Change::Added)
            ]
        );
        // Same size, different bytes: the checksum still shows it.
        let a = list_zip(&zip(&[("x", b"abc")])).unwrap();
        let b = list_zip(&zip(&[("x", b"abd")])).unwrap();
        assert_eq!(
            diff_entries(&a.entries, &b.entries)[0].change,
            Change::Modified
        );
        assert_eq!(diff_entries(&b.entries, &[])[0].change, Change::Removed);
    }

    #[test]
    fn a_zip_bomb_lists_its_claimed_sizes_and_a_damaged_zip_is_refused() {
        // A central entry claiming 4 GB unpacked from 10 bytes: listed, never unpacked.
        let mut bomb = zip(&[("big.bin", b"0123456789")]);
        let cd = bomb.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        bomb[cd + 24..cd + 28].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        let l = list_zip(&bomb).unwrap();
        assert_eq!(l.entries[0].size, 0xFFFF_FFFE);
        // Cut short: no end record.
        let full = zip(&[("a", b"1")]);
        assert_eq!(
            list_zip(&full[..full.len() - 10]),
            Err(ArchiveError::Truncated)
        );
        // A directory offset pointing past the end.
        let mut bad = full.clone();
        let n = bad.len();
        bad[n - 6..n - 2].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
        assert_eq!(list_zip(&bad), Err(ArchiveError::Truncated));
        // A count larger than the directory holds.
        let mut many = full.clone();
        many[n - 12..n - 10].copy_from_slice(&500u16.to_le_bytes());
        assert!(list_zip(&many).is_err());
        assert!(list_zip(b"PK\x03\x04 not really").is_err());
    }

    #[test]
    fn lists_tar_and_tar_gz() {
        let t = tar(&[("src/main.rs", b"fn main() {}"), ("README", b"")]);
        let l = list_tar(&t).unwrap();
        assert_eq!(
            l.entries
                .iter()
                .map(|e| (e.path.as_str(), e.size))
                .collect::<Vec<_>>(),
            [("src/main.rs", 12), ("README", 0)]
        );
        assert_eq!(list_tar(&t[..600]), Err(ArchiveError::Truncated));
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&t).unwrap();
        let gz = gz.finish().unwrap();
        assert_eq!(list_tar_gz(&gz).unwrap().entries.len(), 2);
        assert!(list_tar_gz(&gz[..gz.len() / 2]).is_err());
        // Past the unpack limit: what was listed so far, marked cut short.
        let capped = list_tar_gz_limited(&gz, 600).unwrap();
        assert!(capped.cut_short);
        assert_eq!(capped.entries.len(), 1);
        assert_eq!(tar_number(&[0x80, 0, 0, 0, 0, 0, 0, 1, 0]), Some(256));
    }
}
