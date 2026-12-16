//! Reading and writing a working-tree file for the editor (N2l). Every write the editor makes
//! goes through [`save`]: a temporary file beside the target, then a rename over it, so a crash
//! or a full disk never leaves half a file. The file keeps its line endings, its byte order
//! mark and its encoding (UTF-8 only: anything else is refused before it is opened).
//!
//! Only files inside the work tree can be opened, never anything under `.git`: git's own files
//! change only through the user's git (`rulebook/git-integration.md`).

use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

/// Files larger than this are refused (the editor holds the whole text in memory and lays out
/// every line; 2 MB is far past any hand-edited source file).
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// How a file ends its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    Crlf,
}

/// What is kept from the file on disk when it is written back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// It starts with a UTF-8 byte order mark.
    pub bom: bool,
    pub eol: Eol,
}

/// A file read for editing: its text with `\n` line endings and no BOM, and how to write it
/// back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub text: String,
    pub format: Format,
}

/// Why a file cannot be edited. The UI words for each are in `ui::strings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The path leaves the work tree (an absolute path, `..`, or a link pointing out).
    Outside,
    /// The path is inside a `.git` folder.
    GitDir,
    /// Not there, or not a regular file.
    Missing,
    TooLarge,
    Binary,
    NotUtf8,
    /// Any other read error, with the system's words.
    Io(String),
}

/// The file `rel` (a repository path, `/`-separated) under the work tree `root`, checked: it
/// stays inside the work tree once links are followed and is not under `.git`.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, Refusal> {
    let rel_path = Path::new(rel);
    let mut parts = 0;
    for c in rel_path.components() {
        match c {
            Component::Normal(name) => {
                if name.to_string_lossy().eq_ignore_ascii_case(".git") {
                    return Err(Refusal::GitDir);
                }
                parts += 1;
            }
            Component::CurDir => {}
            _ => return Err(Refusal::Outside),
        }
    }
    if parts == 0 {
        return Err(Refusal::Outside);
    }
    let root = root
        .canonicalize()
        .map_err(|e| Refusal::Io(e.to_string()))?;
    let full = root.join(rel_path);
    let real = full.canonicalize().map_err(|_| Refusal::Missing)?;
    if !real.starts_with(&root) {
        return Err(Refusal::Outside);
    }
    // A link inside the tree that points into `.git` is refused like the folder itself.
    let inside = real.strip_prefix(&root).unwrap_or(&real);
    if inside
        .components()
        .any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git"))
    {
        return Err(Refusal::GitDir);
    }
    if !real.is_file() {
        return Err(Refusal::Missing);
    }
    Ok(real)
}

/// The text of a file's bytes, or why it cannot be edited.
pub fn decode(bytes: &[u8]) -> Result<Loaded, Refusal> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    // UTF-16 and UTF-32 marks: text, but not an encoding the editor writes.
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        return Err(Refusal::NotUtf8);
    }
    // git's own test: a NUL in the first 8000 bytes means binary.
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return Err(Refusal::Binary);
    }
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let text = std::str::from_utf8(body).map_err(|_| Refusal::NotUtf8)?;
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    // A file with mixed endings is written back with the more common one.
    let eol = if crlf > lf { Eol::Crlf } else { Eol::Lf };
    Ok(Loaded {
        text: text.replace("\r\n", "\n"),
        format: Format { bom, eol },
    })
}

/// The bytes to write for `text` (with `\n` line endings) in `format`.
pub fn encode(text: &str, format: Format) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 8);
    if format.bom {
        out.extend_from_slice(BOM);
    }
    let text = text.replace("\r\n", "\n");
    match format.eol {
        Eol::Lf => out.extend_from_slice(text.as_bytes()),
        Eol::Crlf => out.extend_from_slice(text.replace('\n', "\r\n").as_bytes()),
    }
    out
}

/// Reads the file `rel` under `root` for editing.
pub fn load(root: &Path, rel: &str) -> Result<(PathBuf, Loaded), Refusal> {
    let path = resolve(root, rel)?;
    let len = std::fs::metadata(&path)
        .map_err(|e| Refusal::Io(e.to_string()))?
        .len();
    if len > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let bytes = std::fs::read(&path).map_err(|e| Refusal::Io(e.to_string()))?;
    Ok((path.clone(), decode(&bytes)?))
}

/// Writes `text` to `path` in `format`: into a temporary file in the same folder, flushed to
/// disk, given the old file's permissions, then renamed over the file. On any error the old
/// file is left as it was and the temporary file is removed.
pub fn save(path: &Path, text: &str, format: Format) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("no parent folder"))?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("no file name"))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.git-eze-{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&encode(text, format))?;
        f.sync_all()?;
        drop(f);
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, meta.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.txt"), "hello\n").unwrap();
        dir
    }

    #[test]
    fn line_endings_and_bom_round_trip() {
        for bytes in [
            &b"a\nb\n"[..],
            b"a\r\nb\r\n",
            b"\xEF\xBB\xBFa\r\nb",
            b"\xEF\xBB\xBFno newline",
            b"",
        ] {
            let loaded = decode(bytes).unwrap();
            assert!(!loaded.text.contains('\r'));
            assert_eq!(encode(&loaded.text, loaded.format), bytes, "{bytes:?}");
        }
        let crlf = decode(b"a\r\nb\r\n").unwrap();
        assert_eq!(crlf.text, "a\nb\n");
        assert_eq!(
            crlf.format,
            Format {
                bom: false,
                eol: Eol::Crlf
            }
        );
    }

    #[test]
    fn mixed_endings_take_the_more_common() {
        assert_eq!(decode(b"a\r\nb\r\nc\n").unwrap().format.eol, Eol::Crlf);
        assert_eq!(decode(b"a\nb\nc\r\n").unwrap().format.eol, Eol::Lf);
    }

    #[test]
    fn refuses_binary_large_and_other_encodings() {
        assert_eq!(decode(b"PK\x03\x04\0\0"), Err(Refusal::Binary));
        assert_eq!(decode(b"caf\xE9"), Err(Refusal::NotUtf8));
        assert_eq!(decode(b"\xFF\xFEa\0"), Err(Refusal::NotUtf8));
        let big = vec![b'a'; MAX_BYTES as usize + 1];
        assert_eq!(decode(&big), Err(Refusal::TooLarge));
    }

    #[test]
    fn only_files_inside_the_work_tree() {
        let dir = tree();
        let root = dir.path();
        assert!(resolve(root, "src/a.txt").is_ok());
        assert_eq!(resolve(root, ".git/config"), Err(Refusal::GitDir));
        assert_eq!(resolve(root, "src/../.GIT/config"), Err(Refusal::Outside));
        assert_eq!(resolve(root, "sub/.git"), Err(Refusal::GitDir));
        assert_eq!(resolve(root, "../outside.txt"), Err(Refusal::Outside));
        assert_eq!(resolve(root, ""), Err(Refusal::Outside));
        assert_eq!(resolve(root, "src"), Err(Refusal::Missing));
        assert_eq!(resolve(root, "src/none.txt"), Err(Refusal::Missing));
        let abs = root.join("src/a.txt").to_string_lossy().into_owned();
        assert_eq!(resolve(root, &abs), Err(Refusal::Outside));
    }

    #[test]
    fn load_refuses_a_large_file_before_reading_it() {
        let dir = tree();
        let f = std::fs::File::create(dir.path().join("big.txt")).unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(load(dir.path(), "big.txt"), Err(Refusal::TooLarge));
    }

    #[test]
    fn save_replaces_the_file_and_keeps_its_format() {
        let dir = tree();
        let path = dir.path().join("src/b.txt");
        std::fs::write(&path, b"\xEF\xBB\xBFone\r\ntwo\r\n").unwrap();
        let (real, loaded) = load(dir.path(), "src/b.txt").unwrap();
        let edited = format!("{}three\n", loaded.text);
        save(&real, &edited, loaded.format).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"\xEF\xBB\xBFone\r\ntwo\r\nthree\r\n"
        );
        // No temporary file is left behind.
        let left: Vec<_> = std::fs::read_dir(dir.path().join("src"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
    }

    #[test]
    fn a_failed_save_leaves_the_file_alone() {
        let dir = tree();
        let path = dir.path().join("src/a.txt");
        // The target is a folder: the rename fails and the temporary file goes.
        let folder = dir.path().join("src/folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("x"), "x").unwrap();
        let fmt = Format {
            bom: false,
            eol: Eol::Lf,
        };
        assert!(save(&folder, "new", fmt).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\n");
        assert_eq!(
            std::fs::read_dir(dir.path().join("src")).unwrap().count(),
            2
        );
    }
}
