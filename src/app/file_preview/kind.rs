//! What kind of file a preview is looking at: by its first bytes (its "magic number") first,
//! then by its extension. Pure.

use super::font::{self, FontFormat};

/// The image formats gpui draws (`gpui::ImageFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Tiff,
    Ico,
    Svg,
}

/// A file's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image(ImageFormat),
    /// A zip archive, or a format built on one (`.docx`, `.jar`, `.apk`, ...).
    Zip,
    Tar,
    /// A gzip-compressed tar (`.tar.gz`, `.tgz`).
    TarGz,
    /// Gzip of something that is not a tar.
    Gzip,
    Pdf,
    Font(FontFormat),
    /// MP4, MOV and the other ISO base media files.
    Mp4,
    /// Matroska and WebM.
    Matroska,
    /// A Git LFS pointer: the text git keeps in place of a file stored in LFS.
    LfsPointer,
    /// A program or library (ELF, PE, Mach-O): only its size is shown.
    Executable,
    Text,
    Binary,
}

impl Kind {
    /// A stable machine name, for the command line's JSON.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Image(f) => match f {
                ImageFormat::Png => "png",
                ImageFormat::Jpeg => "jpeg",
                ImageFormat::Gif => "gif",
                ImageFormat::Webp => "webp",
                ImageFormat::Bmp => "bmp",
                ImageFormat::Tiff => "tiff",
                ImageFormat::Ico => "ico",
                ImageFormat::Svg => "svg",
            },
            Kind::Zip => "zip",
            Kind::Tar => "tar",
            Kind::TarGz => "tar.gz",
            Kind::Gzip => "gzip",
            Kind::Pdf => "pdf",
            Kind::Font(f) => match f {
                FontFormat::TrueType => "ttf",
                FontFormat::OpenType => "otf",
                FontFormat::Collection => "ttc",
                FontFormat::Woff => "woff",
                FontFormat::Woff2 => "woff2",
            },
            Kind::Mp4 => "mp4",
            Kind::Matroska => "matroska",
            Kind::LfsPointer => "lfs-pointer",
            Kind::Executable => "executable",
            Kind::Text => "text",
            Kind::Binary => "binary",
        }
    }

    pub fn is_image(self) -> bool {
        matches!(self, Kind::Image(_))
    }

    pub fn is_archive(self) -> bool {
        matches!(self, Kind::Zip | Kind::Tar | Kind::TarGz)
    }

    pub fn is_font(self) -> bool {
        matches!(self, Kind::Font(_))
    }

    pub fn is_video(self) -> bool {
        matches!(self, Kind::Mp4 | Kind::Matroska)
    }
}

/// The lower-case extension of `path`, `tar.gz` included.
fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    if name.ends_with(".tar.gz") {
        return "tar.gz".into();
    }
    name.rsplit_once('.')
        .map(|(_, e)| e.to_string())
        .unwrap_or_default()
}

/// The kind a file name suggests, when its bytes say nothing (or are not read yet).
pub fn by_extension(path: &str) -> Option<Kind> {
    use ImageFormat::*;
    Some(match extension(path).as_str() {
        "png" => Kind::Image(Png),
        "jpg" | "jpeg" => Kind::Image(Jpeg),
        "gif" => Kind::Image(Gif),
        "webp" => Kind::Image(Webp),
        "bmp" => Kind::Image(Bmp),
        "tif" | "tiff" => Kind::Image(Tiff),
        "ico" => Kind::Image(Ico),
        "svg" => Kind::Image(Svg),
        "zip" | "jar" | "war" | "apk" | "aab" | "nupkg" | "docx" | "xlsx" | "pptx" | "odt"
        | "ods" | "odp" | "vsix" | "epub" | "whl" | "ipa" => Kind::Zip,
        "tar" => Kind::Tar,
        "tar.gz" | "tgz" => Kind::TarGz,
        "gz" => Kind::Gzip,
        "pdf" => Kind::Pdf,
        "ttf" => Kind::Font(FontFormat::TrueType),
        "otf" => Kind::Font(FontFormat::OpenType),
        "ttc" | "otc" => Kind::Font(FontFormat::Collection),
        "woff" => Kind::Font(FontFormat::Woff),
        "woff2" => Kind::Font(FontFormat::Woff2),
        "mp4" | "m4v" | "mov" | "m4a" | "3gp" => Kind::Mp4,
        "mkv" | "webm" | "mka" => Kind::Matroska,
        "exe" | "dll" | "so" | "dylib" => Kind::Executable,
        _ => return None,
    })
}

/// The kind of a file from its first bytes, then its name. `head` is the start of the file
/// (a few kilobytes are enough).
pub fn detect(path: &str, head: &[u8]) -> Kind {
    use ImageFormat::*;
    let at = |offset: usize, magic: &[u8]| head.get(offset..offset + magic.len()) == Some(magic);
    if crate::git::lfs::parse_pointer(head).is_some() {
        return Kind::LfsPointer;
    }
    if at(0, b"\x89PNG\r\n\x1a\n") {
        return Kind::Image(Png);
    }
    if at(0, b"\xFF\xD8\xFF") {
        return Kind::Image(Jpeg);
    }
    if at(0, b"GIF87a") || at(0, b"GIF89a") {
        return Kind::Image(Gif);
    }
    if at(0, b"RIFF") && at(8, b"WEBP") {
        return Kind::Image(Webp);
    }
    if at(0, b"BM") && head.len() > 26 && by_extension(path) == Some(Kind::Image(Bmp)) {
        return Kind::Image(Bmp);
    }
    if at(0, b"II*\0") || at(0, b"MM\0*") {
        return Kind::Image(Tiff);
    }
    if at(0, b"\0\0\x01\0") && by_extension(path) == Some(Kind::Image(Ico)) {
        return Kind::Image(Ico);
    }
    if at(0, b"%PDF-") {
        return Kind::Pdf;
    }
    if let Some(format) = font::sniff(head) {
        return Kind::Font(format);
    }
    if at(0, b"PK\x03\x04") || at(0, b"PK\x05\x06") {
        return Kind::Zip;
    }
    if at(257, b"ustar") {
        return Kind::Tar;
    }
    if at(0, b"\x1f\x8b") {
        return if matches!(by_extension(path), Some(Kind::TarGz)) {
            Kind::TarGz
        } else {
            Kind::Gzip
        };
    }
    if at(4, b"ftyp") {
        return Kind::Mp4;
    }
    if at(0, b"\x1a\x45\xdf\xa3") {
        return Kind::Matroska;
    }
    if at(0, b"\x7fELF")
        || at(0, b"MZ")
        || at(0, b"\xcf\xfa\xed\xfe")
        || at(0, b"\xce\xfa\xed\xfe")
        || at(0, b"\xca\xfe\xba\xbe")
    {
        return Kind::Executable;
    }
    let binary = head.iter().take(8000).any(|&b| b == 0);
    if !binary && by_extension(path) == Some(Kind::Image(Svg)) {
        return Kind::Image(Svg);
    }
    if binary {
        return match by_extension(path) {
            Some(k) if k != Kind::Image(Svg) => k,
            _ => Kind::Binary,
        };
    }
    Kind::Text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_magic_bytes_before_the_name() {
        assert_eq!(
            detect("a.jpg", b"\x89PNG\r\n\x1a\n...."),
            Kind::Image(ImageFormat::Png)
        );
        assert_eq!(
            detect("x", b"\xFF\xD8\xFF\xE0"),
            Kind::Image(ImageFormat::Jpeg)
        );
        assert_eq!(detect("x", b"GIF89a.."), Kind::Image(ImageFormat::Gif));
        assert_eq!(
            detect("x", b"RIFF\0\0\0\0WEBPVP8 "),
            Kind::Image(ImageFormat::Webp)
        );
        assert_eq!(detect("report.docx", b"PK\x03\x04rest"), Kind::Zip);
        assert_eq!(detect("x", b"%PDF-1.7\n"), Kind::Pdf);
        assert_eq!(detect("clip.mov", b"\0\0\0\x20ftypqt  "), Kind::Mp4);
        assert_eq!(detect("x", b"OTTO\0\x0c"), Kind::Font(FontFormat::OpenType));
        assert_eq!(detect("Inter.ttf", b"wOF2").name(), "woff2");
        assert_eq!(detect("a.ttf", b"\0\x01\x02").name(), "ttf");
        assert_eq!(detect("x.webm", b"\x1a\x45\xdf\xa3\x01"), Kind::Matroska);
        assert_eq!(detect("pkg.tgz", b"\x1f\x8b\x08\0"), Kind::TarGz);
        assert_eq!(detect("notes.gz", b"\x1f\x8b\x08\0"), Kind::Gzip);
        assert_eq!(detect("app", b"\x7fELF\x02"), Kind::Executable);
        let mut tar = vec![0u8; 512];
        tar[257..262].copy_from_slice(b"ustar");
        tar[0] = b'a';
        assert_eq!(detect("x.tar", &tar), Kind::Tar);
    }

    #[test]
    fn text_svg_lfs_and_unknown_binaries() {
        assert_eq!(
            detect("logo.svg", b"<svg xmlns=\"\"/>"),
            Kind::Image(ImageFormat::Svg)
        );
        assert_eq!(detect("a.rs", b"fn main() {}"), Kind::Text);
        assert_eq!(detect("a.dat", b"\0\x01\x02"), Kind::Binary);
        // A binary file named like a known kind, with no magic we know, takes the name's kind.
        assert_eq!(detect("a.mkv", b"\0\x01\x02"), Kind::Matroska);
        let ptr = b"version https://git-lfs.github.com/spec/v1\noid sha256:abc\nsize 12\n";
        assert_eq!(detect("big.psd", ptr), Kind::LfsPointer);
        assert_eq!(by_extension("A/B.TAR.GZ"), Some(Kind::TarGz));
        assert_eq!(by_extension("Makefile"), None);
        assert_eq!(Kind::TarGz.name(), "tar.gz");
    }
}
