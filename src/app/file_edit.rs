//! Reading and writing a working-tree file for the editor (N2l). Every write the editor makes
//! goes through [`save`]: a temporary file beside the target, then a rename over it, so a crash
//! or a full disk never leaves half a file. The file keeps its line endings, its byte order
//! mark and its encoding (UTF-8 only: anything else is refused before it is opened).
//!
//! A file can change on disk while it is open (another program, a checkout). The editor keeps
//! the [`Stamp`] of what it read or last wrote; [`save_checked`] refuses to write over a file
//! whose stamp moved, and [`disk_state`] tells a clean editor to reload (Nothing the user does
//! is lost, in either direction).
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

/// What a file on disk held when it was read or written: its length and a hash of its bytes.
/// Content, not the modified time: a time can stay the same across a quick rewrite (coarse
/// clocks) and moves on a touch that changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub hash: u64,
}

impl Stamp {
    pub fn of(bytes: &[u8]) -> Self {
        use std::hash::Hasher as _;
        // `DefaultHasher::new()` uses fixed keys, so the same bytes give the same hash.
        let mut h = std::hash::DefaultHasher::new();
        h.write(bytes);
        Self {
            len: bytes.len() as u64,
            hash: h.finish(),
        }
    }
}

/// A file read for editing: its text with `\n` line endings and no BOM, how to write it back,
/// and the stamp of the bytes it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub text: String,
    pub format: Format,
    pub stamp: Stamp,
}

/// The file on disk compared with the stamp the editor holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disk {
    Same,
    /// Changed by something else since it was read or saved.
    Changed,
    /// Deleted, or no longer readable.
    Gone,
}

/// Whether the file at `path` still holds what `stamp` describes.
pub fn disk_state(path: &Path, stamp: Stamp) -> Disk {
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => {}
        _ => return Disk::Gone,
    }
    match std::fs::read(path) {
        Ok(bytes) if Stamp::of(&bytes) == stamp => Disk::Same,
        Ok(_) => Disk::Changed,
        Err(_) => Disk::Gone,
    }
}

/// Why [`save_checked`] did not write.
#[derive(Debug)]
pub enum SaveError {
    /// The file changed on disk since `expected` was taken; nothing was written.
    Changed,
    Io(std::io::Error),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Changed => f.write_str("the file changed on disk"),
            SaveError::Io(e) => e.fmt(f),
        }
    }
}

/// Saves like [`save`], but only when the file still holds what `expected` describes (a
/// deleted file is written back: nothing on disk is lost). `None` writes regardless (the user
/// chose Overwrite). Returns the stamp of what was written.
pub fn save_checked(
    path: &Path,
    text: &str,
    format: Format,
    expected: Option<Stamp>,
) -> Result<Stamp, SaveError> {
    if let Some(stamp) = expected
        && disk_state(path, stamp) == Disk::Changed
    {
        return Err(SaveError::Changed);
    }
    let bytes = encode(text, format);
    save(path, text, format).map_err(SaveError::Io)?;
    Ok(Stamp::of(&bytes))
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

/// Refuses a path that is absolute, climbs out with `..` or goes through a `.git` folder.
fn stays_inside(rel: &str) -> Result<(), Refusal> {
    let mut parts = 0;
    for c in Path::new(rel).components() {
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
    match parts {
        0 => Err(Refusal::Outside),
        _ => Ok(()),
    }
}

/// The file `rel` (a repository path, `/`-separated) under the work tree `root`, checked: it
/// stays inside the work tree once links are followed and is not under `.git`.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, Refusal> {
    stays_inside(rel)?;
    let root = root
        .canonicalize()
        .map_err(|e| Refusal::Io(e.to_string()))?;
    let full = root.join(rel);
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
        stamp: Stamp::of(bytes),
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

/// Reads the first `cap` bytes of the work-tree file `rel` under `root` for a preview, checked
/// like [`load`] (inside the work tree, not under `.git`). Read-only.
pub fn read_head(root: &Path, rel: &str, cap: u64) -> Result<crate::git::blob::Blob, Refusal> {
    use std::io::Read as _;
    let path = resolve(root, rel)?;
    let file = std::fs::File::open(&path).map_err(|e| Refusal::Io(e.to_string()))?;
    let size = file
        .metadata()
        .map_err(|e| Refusal::Io(e.to_string()))?
        .len();
    let mut bytes = Vec::new();
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|e| Refusal::Io(e.to_string()))?;
    Ok(crate::git::blob::Blob {
        complete: bytes.len() as u64 == size,
        size,
        bytes,
    })
}

/// Deletes the working-tree file `rel` under `root` (a right-click "Delete file", after the user
/// confirms). Refuses a path that leaves the repository, as every write here does.
pub fn delete(root: &Path, rel: &str) -> Result<(), Refusal> {
    let path = resolve(root, rel)?;
    std::fs::remove_file(&path).map_err(|e| Refusal::Io(e.to_string()))
}

/// Writes `text` to `path` in `format`: into a temporary file in the same folder, flushed to
/// disk, given the old file's permissions, then renamed over the file. On any error the old
/// file is left as it was and the temporary file is removed.
pub fn save(path: &Path, text: &str, format: Format) -> std::io::Result<()> {
    replace(path, &encode(text, format), |tmp| {
        match std::fs::metadata(path) {
            Ok(meta) => std::fs::set_permissions(tmp, meta.permissions()),
            Err(_) => Ok(()),
        }
    })
}

/// Puts `bytes` at `path` through a temporary file beside it, which `finish` may set up before
/// it is renamed into place. A link at `path` is replaced, never followed.
fn replace(
    path: &Path,
    bytes: &[u8],
    finish: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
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
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        finish(&tmp)?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Puts a discarded file back at `rel` under `root`, byte for byte, making its folders when they
/// are missing. Refuses, as git does, to go through a link or a file where a folder should be.
pub fn put_bytes(root: &Path, rel: &str, bytes: &[u8], executable: bool) -> Result<(), Refusal> {
    stays_inside(rel)?;
    let io = |e: std::io::Error| Refusal::Io(e.to_string());
    let path = root.join(rel);
    let folders = Path::new(rel).ancestors().skip(1);
    for folder in folders.filter(|f| !f.as_os_str().is_empty()) {
        // A link is not a folder here, wherever it points.
        if let Ok(meta) = root.join(folder).symlink_metadata()
            && !meta.is_dir()
        {
            return Err(Refusal::Outside);
        }
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(io)?;
    }
    replace(&path, bytes, |tmp| set_executable(tmp, executable)).map_err(io)
}

/// Lets whoever may read a new file run it too, as git does for mode 100755.
#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    if !executable {
        return Ok(());
    }
    let mode = std::fs::metadata(path)?.permissions().mode();
    let run = std::fs::Permissions::from_mode(mode | ((mode & 0o444) >> 2));
    std::fs::set_permissions(path, run)
}

#[cfg(not(unix))]
fn set_executable(_: &Path, _: bool) -> std::io::Result<()> {
    Ok(())
}

/// Writes `text` to the work-tree file `rel` under `root`, making it and its folders when they are
/// missing (a shared flow file). `expected` is what the file held when it was read, `None` when
/// it was not there: anything else on disk now is [`SaveError::Changed`]. Checked like every
/// write here, before and after the folders are made, so a link never leads the write outside.
pub fn write_in_tree(
    root: &Path,
    rel: &str,
    text: &str,
    format: Format,
    expected: Option<Stamp>,
) -> Result<Result<Stamp, SaveError>, Refusal> {
    let path = match resolve(root, rel) {
        Ok(path) => path,
        Err(Refusal::Missing) => {
            let io = |e: std::io::Error| Refusal::Io(e.to_string());
            let root = root.canonicalize().map_err(io)?;
            let mut dir = root.clone();
            let (folders, name) = rel.rsplit_once('/').unwrap_or(("", rel));
            for part in folders.split('/').filter(|p| !p.is_empty()) {
                dir.push(part);
                match std::fs::create_dir(&dir) {
                    Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(io(e)),
                    _ => {}
                }
                // An existing folder may be a link.
                dir = dir.canonicalize().map_err(io)?;
                let inside = dir.strip_prefix(&root).map_err(|_| Refusal::Outside)?;
                let git = |c: Component| c.as_os_str().eq_ignore_ascii_case(".git");
                if !dir.is_dir() || inside.components().any(git) {
                    return Err(Refusal::Outside);
                }
            }
            let path = dir.join(name);
            // Something there that is no readable file: a folder, or a link to nowhere.
            if path.symlink_metadata().is_ok() {
                return Err(Refusal::Missing);
            }
            path
        }
        Err(e) => return Err(e),
    };
    if expected.is_none() && path.exists() {
        return Ok(Err(SaveError::Changed));
    }
    Ok(save_checked(&path, text, format, expected))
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
    fn a_preview_reads_only_the_start_of_a_work_tree_file() {
        let dir = tree();
        let whole = read_head(dir.path(), "src/a.txt", 100).unwrap();
        assert!(whole.complete);
        assert_eq!(whole.bytes, b"hello\n");
        let head = read_head(dir.path(), "src/a.txt", 2).unwrap();
        assert_eq!(
            (head.size, head.bytes.as_slice(), head.complete),
            (6, &b"he"[..], false)
        );
        assert!(matches!(
            read_head(dir.path(), ".git/config", 10),
            Err(Refusal::GitDir)
        ));
        assert!(matches!(
            read_head(dir.path(), "../x", 10),
            Err(Refusal::Outside)
        ));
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
    fn a_save_over_an_outside_change_is_refused() {
        let dir = tree();
        let (real, loaded) = load(dir.path(), "src/a.txt").unwrap();
        assert_eq!(disk_state(&real, loaded.stamp), Disk::Same);
        // Another program writes the file while it is open.
        std::fs::write(&real, "theirs\n").unwrap();
        assert_eq!(disk_state(&real, loaded.stamp), Disk::Changed);
        let mine = "mine\n";
        assert!(matches!(
            save_checked(&real, mine, loaded.format, Some(loaded.stamp)),
            Err(SaveError::Changed)
        ));
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "theirs\n");
        // Overwrite (no expected stamp) writes, and the new stamp matches the disk.
        let stamp = save_checked(&real, mine, loaded.format, None).unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), mine);
        assert_eq!(disk_state(&real, stamp), Disk::Same);
        // A save with the fresh stamp goes through.
        let stamp = save_checked(&real, "again\n", loaded.format, Some(stamp)).unwrap();
        assert_eq!(disk_state(&real, stamp), Disk::Same);
    }

    #[test]
    fn a_rewrite_with_the_same_length_is_seen() {
        let dir = tree();
        let (real, loaded) = load(dir.path(), "src/a.txt").unwrap();
        std::fs::write(&real, "HELLO\n").unwrap();
        assert_eq!(disk_state(&real, loaded.stamp), Disk::Changed);
    }

    #[test]
    fn a_deleted_file_is_gone_and_saving_writes_it_back() {
        let dir = tree();
        let (real, loaded) = load(dir.path(), "src/a.txt").unwrap();
        std::fs::remove_file(&real).unwrap();
        assert_eq!(disk_state(&real, loaded.stamp), Disk::Gone);
        save_checked(&real, "back\n", loaded.format, Some(loaded.stamp)).unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "back\n");
    }

    #[test]
    fn bytes_are_put_back_only_inside_the_tree() {
        let dir = tree();
        let root = dir.path();
        let put = |rel: &str| put_bytes(root, rel, b"a\r\nb\n\0", true);
        put("new/deep/f").unwrap();
        assert_eq!(
            std::fs::read(root.join("new/deep/f")).unwrap(),
            b"a\r\nb\n\0"
        );
        assert_eq!(put("../f"), Err(Refusal::Outside));
        assert_eq!(put(".git/config"), Err(Refusal::GitDir));
        assert_eq!(put("src/a.txt/f"), Err(Refusal::Outside));
        assert!(matches!(put("src"), Err(Refusal::Io(_))));
        assert_eq!(std::fs::read(root.join("src/a.txt")).unwrap(), b"hello\n");
    }

    #[cfg(unix)]
    #[test]
    fn bytes_are_never_put_back_through_a_link() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let (dir, out) = (tree(), tempfile::tempdir().unwrap());
        let root = dir.path();
        std::fs::write(out.path().join("f"), "theirs").unwrap();
        symlink(out.path(), root.join("linked")).unwrap();
        assert_eq!(
            put_bytes(root, "linked/f", b"x", false),
            Err(Refusal::Outside)
        );
        symlink(out.path().join("f"), root.join("link")).unwrap();
        put_bytes(root, "link", b"mine", true).unwrap();
        let meta = root.join("link").symlink_metadata().unwrap();
        assert!(meta.is_file() && meta.permissions().mode() & 0o100 != 0);
        assert_eq!(std::fs::read(out.path().join("f")).unwrap(), b"theirs");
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

#[cfg(test)]
mod delete_tests {
    use super::{Refusal, delete};

    #[test]
    fn deletes_a_file_inside_and_refuses_one_outside() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("gone.txt"), "x").unwrap();
        delete(tmp.path(), "gone.txt").unwrap();
        assert!(!tmp.path().join("gone.txt").exists());
        assert_eq!(delete(tmp.path(), "../x"), Err(Refusal::Outside));
        assert_eq!(delete(tmp.path(), ".git/config"), Err(Refusal::GitDir));
    }
}
