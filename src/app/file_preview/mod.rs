//! File previews (plan `file-preview`): what a binary (or rendered) file is, worked out from
//! its bytes by pure functions. The bytes come from `git::blob` (a stored copy) or
//! `app::file_edit::read_head` (the work-tree file); nothing here reads a file, runs a program
//! or touches the network. Every function takes bytes already capped by the reader
//! (`git::blob::PREVIEW_CAP`, or only the first `HEAD_BYTES` past it) and never trusts a size
//! or count written inside the file.

pub mod archive;
pub mod font;
pub mod image;
pub mod kind;
pub mod load;
pub mod pdf;
pub mod pdf_render;
pub mod playback;
pub mod player;
pub mod text;
pub mod video;

pub use kind::{ImageFormat, Kind};

use crate::git::blob::Blob;

/// One side (old or new) of a previewed file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// The whole file's size in bytes.
    pub size: u64,
    pub kind: Kind,
    /// Whether the whole file was read (false past the cap: header-only summaries still work).
    pub complete: bool,
    pub detail: Detail,
}

/// What the preview learned from the bytes, by kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Nothing beyond the size and kind.
    None,
    /// A Git LFS pointer: the stored object's id and size (nothing is downloaded).
    Lfs { oid: String, size: u64 },
    /// An image's size in pixels, from its header.
    Image { width: u32, height: u32 },
    /// An archive's file list (read only when the whole file was).
    Archive(Result<archive::Listing, archive::ArchiveError>),
    /// A video's length and picture size, from its header.
    Video(video::VideoInfo),
    /// A PDF's page count, title and version (read only when the whole file was).
    Pdf(pdf::PdfInfo),
    /// A font's name, style and glyph count (read only when the whole file was).
    Font(font::FontInfo),
}

/// The summary of one side from its bytes. Pure.
pub fn summarize(path: &str, blob: &Blob) -> Side {
    let kind = kind::detect(path, &blob.bytes);
    let detail = match kind {
        Kind::LfsPointer => match crate::git::lfs::parse_pointer(&blob.bytes) {
            Some(p) => Detail::Lfs {
                oid: p.oid,
                size: p.size,
            },
            None => Detail::None,
        },
        Kind::Image(format) => match image::dimensions(format, &blob.bytes) {
            Some((width, height)) => Detail::Image { width, height },
            None => Detail::None,
        },
        Kind::Zip | Kind::Tar | Kind::TarGz if blob.complete => Detail::Archive(match kind {
            Kind::Zip => archive::list_zip(&blob.bytes),
            Kind::Tar => archive::list_tar(&blob.bytes),
            _ => archive::list_tar_gz(&blob.bytes),
        }),
        Kind::Pdf if blob.complete => Detail::Pdf(pdf::summarize(&blob.bytes)),
        Kind::Font(format) if blob.complete => Detail::Font(font::summarize(format, &blob.bytes)),
        Kind::Mp4 => Detail::Video(video::mp4(&blob.bytes)),
        Kind::Matroska => Detail::Video(video::matroska(&blob.bytes)),
        _ => Detail::None,
    };
    Side {
        size: blob.size,
        kind,
        complete: blob.complete,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(bytes: &[u8]) -> Blob {
        Blob {
            size: bytes.len() as u64,
            bytes: bytes.to_vec(),
            complete: true,
        }
    }

    #[test]
    fn a_pointer_summarises_as_its_stored_object() {
        let ptr = b"version https://git-lfs.github.com/spec/v1\noid sha256:abc\nsize 1200\n";
        let side = summarize("art.psd", &blob(ptr));
        assert_eq!(side.kind, Kind::LfsPointer);
        assert_eq!(
            side.detail,
            Detail::Lfs {
                oid: "abc".into(),
                size: 1200
            }
        );
        let other = summarize("a.bin", &blob(b"\0\0\0"));
        assert_eq!(
            (other.kind, other.detail, other.size),
            (Kind::Binary, Detail::None, 3)
        );
    }

    /// Hostile input: every summary runs on random bytes behind each magic number, and on every
    /// prefix of the real fixtures, without panicking.
    #[test]
    fn no_summary_panics_on_random_or_cut_short_bytes() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let magics: [(&str, &[u8]); 13] = [
            ("a.pdf", b"%PDF-1.5\n<< /Type /ObjStm >>stream\n"),
            ("a.png", b"\x89PNG\r\n\x1a\n"),
            ("a.jpg", b"\xFF\xD8\xFF"),
            ("a.webp", b"RIFF\0\0\0\0WEBPVP8X"),
            ("a.tif", b"II*\0"),
            ("a.zip", b"PK\x03\x04"),
            ("a.tgz", b"\x1f\x8b\x08\0"),
            ("a.mp4", b"\0\0\0\x18ftypisom"),
            ("a.mkv", b"\x1a\x45\xdf\xa3"),
            ("a.svg", b"<svg width=\""),
            ("a.gif", b"GIF89a"),
            ("a.ttf", b"\0\x01\0\0\0\x08\0\x80\0\x03\0\0"),
            ("a.ttc", b"ttcf\0\x01\0\0\0\0\0\x01\0\0\0\x10"),
        ];
        for _ in 0..300 {
            for (path, magic) in magics {
                let len = (next() % 2048) as usize;
                let mut bytes = magic.to_vec();
                bytes.extend((0..len).map(|_| next() as u8));
                let _ = summarize(path, &blob(&bytes));
            }
        }
        let zip = archive::fixtures::zip(&[("a/b.txt", b"hello"), ("c", b"")]);
        let tar = archive::fixtures::tar(&[("a", b"12345")]);
        for full in [&zip, &tar] {
            for n in 0..full.len() {
                let _ = summarize("x.zip", &blob(&full[..n]));
                let _ = summarize("x.tar", &blob(&full[..n]));
            }
        }
    }
}
