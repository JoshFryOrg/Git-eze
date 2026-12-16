//! File previews (plan `file-preview`): what a binary (or rendered) file is, worked out from
//! its bytes by pure functions. The bytes come from `git::blob` (a stored copy) or
//! `app::file_edit::read_head` (the work-tree file); nothing here reads a file, runs a program
//! or touches the network. Every function takes bytes already capped by the reader
//! (`git::blob::PREVIEW_CAP`, or only the first `HEAD_BYTES` past it) and never trusts a size
//! or count written inside the file.

pub mod archive;
pub mod image;
pub mod kind;
pub mod load;
pub mod text;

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
}
