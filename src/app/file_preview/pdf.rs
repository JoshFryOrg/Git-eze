//! A PDF's page count, title and version from its bytes, with no PDF engine. Pages are drawn
//! by the bundled PDFium once it ships (maintainer's answer D2, 2026-12-16; plan P6's next
//! step); this summary is what shows until then and wherever PDFium is missing.
//!
//! The page count is the largest `/Count` on a `/Type /Pages` node (the root of the page tree
//! counts every page). PDF 1.5 files may keep those nodes inside compressed object streams
//! (`/Type /ObjStm`, `/FlateDecode`): those are inflated, capped at [`MAX_INFLATED`] bytes in
//! all, and searched the same way. Pure.

use std::io::Read;

/// The most bytes inflated from object streams while looking for the page tree.
pub const MAX_INFLATED: u64 = 32 * 1024 * 1024;

/// What a PDF's bytes say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfInfo {
    /// The header's version, `1.7` or `2.0`.
    pub version: Option<String>,
    pub pages: Option<u64>,
    /// The document title from its Info dictionary (not read when the file is encrypted).
    pub title: Option<String>,
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn is_delim(b: u8) -> bool {
    b.is_ascii_whitespace() || b"/<>[]()%".contains(&b)
}

/// The largest `/Count n` in a dictionary that says `/Type /Pages`.
fn max_pages_count(b: &[u8]) -> Option<u64> {
    let mut best: Option<u64> = None;
    let mut at = 0;
    while let Some(p) = find(b, b"/Pages", at) {
        at = p + 6;
        // `/Type /Pages`, not `/Pages 3 0 R` (a reference) or `/PagesX`.
        if b.get(at).is_some_and(|&c| !is_delim(c)) {
            continue;
        }
        let before = &b[p.saturating_sub(16)..p];
        let typed = before
            .windows(5)
            .rposition(|w| w == b"/Type")
            .is_some_and(|i| before[i + 5..].iter().all(|c| c.is_ascii_whitespace()));
        if !typed {
            continue;
        }
        // The dictionary around it: from the nearest `<<` before to the next `>>` after.
        let start = b[..p].windows(2).rposition(|w| w == b"<<").unwrap_or(0);
        let end = find(b, b">>", p).unwrap_or(b.len());
        let dict = &b[start..end];
        if let Some(c) = find(dict, b"/Count", 0) {
            let digits: String = dict[c + 6..]
                .iter()
                .skip_while(|c| c.is_ascii_whitespace())
                .take_while(|c| c.is_ascii_digit())
                .map(|&c| c as char)
                .collect();
            if let Ok(n) = digits.parse::<u64>() {
                best = Some(best.map_or(n, |b| b.max(n)));
            }
        }
    }
    best
}

/// The inflated bodies of `/Type /ObjStm` streams, up to `budget` bytes in all.
fn object_streams(b: &[u8], budget: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = find(b, b"/ObjStm", at) {
        at = p + 7;
        let Some(s) = find(b, b"stream", at) else {
            break;
        };
        let mut body = s + 6;
        if b.get(body) == Some(&b'\r') {
            body += 1;
        }
        if b.get(body) == Some(&b'\n') {
            body += 1;
        }
        let end = find(b, b"endstream", body).unwrap_or(b.len());
        let left = budget.saturating_sub(out.len() as u64);
        if left == 0 {
            break;
        }
        let mut dec = flate2::read::ZlibDecoder::new(&b[body..end]).take(left);
        let _ = dec.read_to_end(&mut out);
        out.push(b'\n');
        at = end;
    }
    out
}

/// A PDF literal string `( ... )` starting at `at` (just after the `(`): escapes and nested
/// parentheses handled, UTF-16BE (with its byte order mark) decoded.
fn literal(b: &[u8], mut at: usize) -> Option<String> {
    let mut depth = 1;
    let mut out = Vec::new();
    while let Some(&c) = b.get(at) {
        at += 1;
        match c {
            b'\\' => {
                let e = *b.get(at)?;
                at += 1;
                out.push(match e {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'(' | b')' | b'\\' => e,
                    b'0'..=b'7' => {
                        let mut v = u32::from(e - b'0');
                        for _ in 0..2 {
                            match b.get(at) {
                                Some(&d @ b'0'..=b'7') => {
                                    v = v * 8 + u32::from(d - b'0');
                                    at += 1;
                                }
                                _ => break,
                            }
                        }
                        v as u8
                    }
                    _ => e,
                });
            }
            b'(' => {
                depth += 1;
                out.push(c);
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        if out.len() > 4096 {
            break;
        }
    }
    let text = if out.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = out[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes([p[0], p[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        // PDFDocEncoding matches Latin-1 for the printable range.
        out.iter().map(|&c| c as char).collect()
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The summary of a PDF from its bytes.
pub fn summarize(b: &[u8]) -> PdfInfo {
    let version = b
        .strip_prefix(b"%PDF-")
        .map(|r| {
            r.iter()
                .take_while(|c| c.is_ascii_digit() || **c == b'.')
                .map(|&c| c as char)
                .collect::<String>()
        })
        .filter(|v| !v.is_empty());
    let pages = max_pages_count(b).or_else(|| max_pages_count(&object_streams(b, MAX_INFLATED)));
    let title = if find(b, b"/Encrypt", 0).is_some() {
        None
    } else {
        find(b, b"/Title", 0).and_then(|t| {
            let rest = &b[t + 6..];
            let open = rest.iter().position(|c| !c.is_ascii_whitespace())?;
            (rest[open] == b'(')
                .then(|| literal(b, t + 6 + open + 1))
                .flatten()
        })
    };
    PdfInfo {
        version,
        pages,
        title,
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    /// A small PDF of `pages` pages and a title, laid out as a real writer would (the cross
    /// reference table is not needed by the summary, so its offsets are not exact).
    pub fn pdf(pages: usize, title: &str) -> Vec<u8> {
        let mut s = String::from("%PDF-1.7\n%\u{e2}\u{e3}\n");
        s.push_str("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 3 + i)).collect();
        s.push_str(&format!(
            "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {pages} >>\nendobj\n",
            kids.join(" ")
        ));
        for i in 0..pages {
            s.push_str(&format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n",
                3 + i
            ));
        }
        let info = 3 + pages;
        s.push_str(&format!("{info} 0 obj\n<< /Title ({title}) >>\nendobj\n"));
        s.push_str(&format!(
            "trailer\n<< /Root 1 0 R /Info {info} 0 R >>\n%%EOF\n"
        ));
        s.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_count_title_and_version() {
        let info = summarize(&fixtures::pdf(12, "Q3 report \\(draft\\)"));
        assert_eq!(info.version.as_deref(), Some("1.7"));
        assert_eq!(info.pages, Some(12));
        assert_eq!(info.title.as_deref(), Some("Q3 report (draft)"));
        // A nested page tree: the root's count wins.
        let nested = b"%PDF-1.4\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 7 >>\n<< /Type/Pages /Parent 2 0 R /Count 3 >>";
        assert_eq!(summarize(nested).pages, Some(7));
        // `/Pages 2 0 R` in the catalog is a reference, not a node.
        assert_eq!(
            summarize(b"%PDF-1.4 << /Type /Catalog /Pages 2 0 R >>").pages,
            None
        );
    }

    #[test]
    fn titles_in_utf16_and_encrypted_files() {
        let utf16 = b"%PDF-1.7 << /Title (\xFE\xFF\x00H\x00i) >>";
        assert_eq!(summarize(utf16).title.as_deref(), Some("Hi"));
        let octal = b"%PDF-1.7 << /Title (caf\\351) >>";
        assert_eq!(summarize(octal).title.as_deref(), Some("caf\u{e9}"));
        let enc = b"%PDF-1.7 << /Title (x) >> trailer << /Encrypt 5 0 R >>";
        assert_eq!(summarize(enc).title, None);
    }

    #[test]
    fn a_page_tree_inside_a_compressed_object_stream() {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(b"2 0 << /Type /Pages /Kids [3 0 R] /Count 5 >>")
            .unwrap();
        let body = z.finish().unwrap();
        let mut pdf =
            b"%PDF-1.5\n4 0 obj\n<< /Type /ObjStm /N 1 /First 4 /Filter /FlateDecode >>\nstream\n"
                .to_vec();
        pdf.extend_from_slice(&body);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        assert_eq!(summarize(&pdf).pages, Some(5));
        // Damaged: cut inside the stream, nothing found and no panic.
        assert_eq!(summarize(&pdf[..60]).pages, None);
        assert_eq!(summarize(b"%PDF-").version, None);
    }
}
