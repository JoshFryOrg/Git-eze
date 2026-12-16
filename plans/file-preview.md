# File previews: images, video, archives, PDFs and more

status: planned (2026-12-16), nothing built. Decisions D1-D4 answered the same day; ready to build from P1.
branch: on the release branch in flight (`next/0.1.2` or later), one commit per phase.
supersedes: nothing.

## Why (the maintainer's direction)

> "Also plan to support previewing files including images, videos, zip archive internals, PDFs, and consider other
> options."

Today a binary file shows "No changes to show (binary file, or only a mode change)." (`s::NO_DIFF`) in the diff,
and "can't be edited here" in the editor (`s::EDIT_BINARY`). The reference client shows images side by side and
little else. Seeing what a binary change actually is (a new logo, a re-exported PDF, an archive that gained a file)
is the everyday question this answers, without leaving the app.

The positive case: every preview reads only blobs git already has (`git cat-file --batch`, through `Runner`) or
the working-tree file, renders locally, and sends nothing anywhere. The counter-weight, and how it is kept:

- **Untrusted input.** A repository is someone else's content. Every decoder gets a size cap before it runs
  (D4), runs in `cx.background_spawn`, and a failure is a plain "can't preview" line, never a crash. Archives
  are listed, never extracted, so there is no path to write outside the repo. SVG renders with no external
  references (resvg loads nothing over the network; checked when built).
- **New dependencies.** Images need none (gpui decodes them). Archives, PDFs and video each need a choice (D1-D3);
  anything new is vetted and gets its Dependabot coverage (`rulebook/dependencies.md`).
- **"No network of its own"** is untouched: nothing here fetches.
- **Git's pointers and the index** are untouched: previews only read.

## Goals

1. A changed image (PNG, JPEG, GIF, WebP, BMP, SVG, ICO, TIFF where gpui decodes it) shows old and new: side by
   side, with dimensions and size, and two ways to compare: swipe and onion skin. A new or deleted image shows one
   side.
2. A changed archive (`.zip` and the zip-based formats: `.jar`, `.apk`, `.nupkg`, `.docx`, `.xlsx`, `.pptx`,
   `.vsix`; plus `.tar`, `.tar.gz`, `.tgz`) shows its file list, with sizes, and what changed between the two
   versions: added, removed, resized. Entries are listed, never extracted or opened (v1).
3. A changed PDF shows its pages as pictures, old and new, with the page count, through a bundled PDFium (D2).
4. A changed video shows its length, size and resolution from its header (D3). Showing the video itself is
   researched below and built as an optional install if a sound way exists.
5. The same previews appear wherever a file is shown: the diff panel (working tree, index, any commit), file
   history, the Explore file tree, and the binary-conflict screen (so "pick a side" shows the sides).
6. Text that is better seen rendered gets a "Preview" toggle next to the diff: Markdown, CSV/TSV as a table, and
   JSON pretty-printed (v1). The diff stays the default.
7. Anything else binary shows a short summary instead of nothing: size old and new, the detected type, and for
   a Git LFS pointer, "stored in Git LFS" with the object's size (the pointer's text, which git already gives).

## Decisions (made)

- **Read through git, render in the app.** Blobs come from one `git cat-file --batch` process per view
  (`Mode::Background`), never by writing temp files into the repo. The working-tree side reads the file through
  `app::file_edit`'s reader (the only module that touches working-tree files).
- **One preview component** (`ui::preview_file`, name to be checked against `GLOSSARY.md`) used by every
  surface in goal 5. Each format is a pure "summarise" function (bytes in, a typed `Preview` out) with fixture
  tests, plus a small renderer.
- **Previews are lazy and capped.** Nothing decodes until the file is selected; one preview at a time per tab;
  a newer selection cancels the older task.
- **Out of the app's look: nothing.** It uses the existing diff panel frame, theme colours and strings.

## Orientation

- Binary detection today: git's own (`--numstat` shows `-`); the diff shows `s::NO_DIFF`.
  `ui::tab::diff_view` draws text diffs only.
- `gpui 0.3` decodes PNG, JPEG, WebP, GIF, SVG, BMP, TIFF and ICO (`gpui::ImageFormat`, `platform.rs`), through
  the `image` and `resvg` crates already in the tree (`image 0.25`, `resvg 0.49`). `gpui::img` takes an
  `ImageSource` from bytes, so no new dependency is needed for goal 1.
- `flate2` (gzip) is already in the tree; `tar` is unpacked today by the user's `tar` program for updates
  (`updates::unpack_program`). A `.tar` listing is simple enough to parse in pure Rust (512-byte headers).
- Zip's central directory is a documented fixed layout (PKWARE APPNOTE). Listing it needs no decompression.
- Git LFS pointers are short text files (`version https://git-lfs.github.com/spec/v1`, `oid`, `size`);
  `git::lfs` already knows them.

## In and out of scope

- **In:** read-only previews of both sides of a change; the summaries in goal 7.
- **Out (v1), with reasons:**
  - Opening a file inside an archive. It needs decompression of untrusted data (zip bombs) and a nested viewer.
    Listed as a later phase.
  - Video playback in the first video phase: the summary comes first; playback follows the research below (D3).
  - Editing images or PDFs. The editor is for text (`app::file_edit`).
  - Office documents rendered (docx/xlsx/pptx). Their file list (goal 2) shows what changed; rendering them is a
    document engine.
  - Fetching LFS objects to preview them. That is a network fetch the user did not ask for; when the object is
    already local (`git lfs` smudged it into the working tree), the working-tree side previews normally.

## Components

### `src/git/` (reading blobs)

A `BlobReader` over one long-lived `git cat-file --batch` (`Runner`, logged, `Mode::Background`): `read(oid,
limit)` returns the bytes or `TooLarge(size)` from the header without reading the body. Tests in `testutil` repos.

### `src/app/preview/` (pure summaries)

One module per format, each a pure function with fixtures under `fixtures/`:
`image.rs` (dimensions and format from the header, via `imagesize`, already in the tree), `archive.rs` (zip central
directory and tar headers to `Vec<Entry { path, size, compressed }>`, and `diff_entries(old, new)`), `pdf.rs`
(D2), `video.rs` (D3), `lfs.rs` (pointer to `{ oid, size }`), `kind.rs` (detect by magic bytes first, then
extension). Every function takes a byte cap and refuses past it.

### `src/ui/` (one component, four surfaces)

`preview_file` renders a `Preview`: images with Side by side / Swipe / Onion skin (a segmented control; swipe is a
draggable divider, onion skin a slider), archive lists as a table with change marks reusing the status colours
(`ui::status`), PDF pages and video frames as image strips, summaries as two lines. Words in `ui/strings.rs`.
Keyboard: the mode control and slider are focusable; Left/Right move the swipe divider.

### `src/cli/`

`git-eze-cli show <rev> -- <path> --json` gains a `preview` field with the summary (dimensions, entries, pages,
duration), so an agent can ask what a binary change is. No pictures on the command line.

## Phases

| Phase | Observable result | Edit points | Proof |
| --- | --- | --- | --- |
| P1 | Blob reader and type detection; binary diffs show the size/type summary (goal 7) | `git::blob`, `app::preview::kind`, `lfs` | unit + fixture tests |
| P2 | Images: old/new side by side, swipe, onion skin (goal 1) | `app::preview::image`, `ui::preview_file`, diff panel | fixtures; UI harness test; screenshots in both themes |
| P3 | Archives: zip-family and tar listing with changes (goal 2) | `app::preview::archive` | fixtures incl. a zip bomb header and a truncated file |
| P4 | Previews on every surface: history, Explore, binary conflicts (goal 5) | `ui::tab::{history,explore,conflicts}` | harness tests |
| P5 | Rendered toggle for Markdown, CSV, JSON (goal 6) | `app::preview::text`, gpui-kit's markdown view if it has one | unit tests; screenshots |
| P6 | PDFs through bundled PDFium (goal 3, D2): vet and pin the library, package it in `packaging/` for every target, render pages off the UI thread | `app::preview::pdf`, `packaging/` | fixtures; installer and archive contain the library |
| P7 | Video summary from MP4/WebM/MKV headers (goal 4) | `app::preview::video` | fixtures |
| P7b | Video playback as an optional install, by the research below | `app::preview::player` | fake program tests; a real run |
| P8 | CLI `show --json` preview field | `cli::groups` | CLI tests; plugin skill regenerated |
| Later | Open a file inside an archive; audio waveform; font specimen; 3D models | | |

## Other formats considered

| Format | Worth it? | How |
| --- | --- | --- |
| Fonts (`.ttf`, `.otf`, `.woff2`) | Yes, later | A specimen line ("The quick brown fox") in the font; gpui can load fonts from bytes. |
| Audio (`.mp3`, `.wav`, `.ogg`) | Later | Length and format through the same program as video (D3); a waveform is a nice-to-have. |
| SQLite databases | Later | Table names and row counts by the user's `sqlite3` if installed, like other tools. |
| Jupyter notebooks (`.ipynb`) | Yes, with P5 | JSON: show cells as text and their output images. |
| Office documents | List only (P3) | Their zip contents show what changed. |
| 3D models (`.glb`, `.stl`) | No for now | Needs a renderer. |
| Executables and libraries | Summary only | Size and type; nothing executes. |

## Playing video (research for D3)

The maintainer asked to look into showing videos, even as an optional install. Options, to settle before P7b:

- **The user's `ffmpeg`, offered as an optional install like `josh`** (downloaded through `gh` from a pinned,
  checksummed release, after the user confirms; `updates`). The app asks it for decoded frames (`ffmpeg -i <file>
  -f rawvideo -pix_fmt rgba -`) on a background thread and paints them into a `gpui::img` at the video's frame
  rate, with play, pause and a scrubber; no sound in the first cut. Fits the "run the user's programs through
  `Runner`" rule; cost: a large download when chosen, and frame copying limits it to modest resolutions.
- **libmpv** (a player library) embedded: smooth playback with sound. Cost: a native library and a window handle
  GPUI does not give out today; probably not possible without changes to gpui.
- **Open in the system player** ("Open video" hands the blob, written to the app's cache, to the OS default app).
  Cheapest and works everywhere; it leaves the app.

The likely order: system player first (one button), then ffmpeg frames as the optional install. The build phase
records which was chosen and why.

## Maintainer decisions

### D1. How should Git-eze read zip archives?

status: answered

**Evidence:** No zip reader is in the tree today (`Cargo.toml`; `cargo tree` shows `flate2` and `zune-inflate` only).
Listing needs only the central directory, a fixed documented layout (PKWARE APPNOTE).

- **A. Our own small reader for the file list (recommended).** Example: a `.docx` change shows
  `word/document.xml 18 KB -> 21 KB, word/media/image2.png added`. Drawback: no reading inside entries until a
  later phase adds decompression (with `flate2`, already present).
- **B. Add the `zip` crate.** Example: the same list, and opening entries comes cheaply later. Drawback: a new
  dependency with many features to vet, for a list we can read in about 150 lines.

**Recommendation:** A, because the list is all v1 needs and it adds no dependency.

**Answer:** A, our own reader (maintainer, 2026-12-16).

### D2. How should PDFs be previewed?

status: answered

**Evidence:** No PDF renderer is in the tree. Rendering pages needs a PDF engine: PDFium (a C++ library from the
Chromium project), MuPDF (AGPL, so code is off limits by our licence rule), or a user's own program
(`pdftoppm` from Poppler, `mutool`).

- **A. Page count and metadata only, from our own reader (recommended for v1).** Example: "12 pages -> 14 pages,
  title 'Q3 report'". Drawback: you don't see the pages.
- **B. Pages as pictures through the user's `pdftoppm`, when installed, like `josh` and `gh`.** Example: the first
  three pages old and new; without Poppler installed, the count only, with a hint. Drawback: Windows users rarely
  have Poppler; the app could offer to install it like josh, through `gh`.
- **C. Bundle PDFium.** Example: pages always render. Drawback: a large native library per platform (tens of MB) in
  every download, and a C++ dependency to keep patched.

**Recommendation:** A now, B as a follow-up, because it keeps the download small and matches how the app already
uses other programs.

**Answer:** C, bundle PDFium (maintainer, 2026-12-16). Pages render everywhere; the download grows by the
PDFium library per platform. Vet the binary source (prebuilt PDFium builds, pinned by version and checksum as a
hand pin in `rulebook/dependencies.md`) and the Rust binding before P6.

### D3. How should videos be previewed?

status: answered

**Evidence:** GPUI has no video support. Reading length and resolution needs a container parser; frames need a
decoder. `ffprobe`/`ffmpeg` (the user's program) do both; MP4's `moov` box gives length and size without decoding.

- **A. Length and resolution from our own MP4/WebM header reader; frames only through the user's `ffmpeg` if
  installed (recommended).** Example: "0:42, 1920x1080, 14 MB -> 0:45"; with ffmpeg, three stills old and new.
  Drawback: no stills for most users unless they have ffmpeg.
- **B. Always use the user's `ffprobe`/`ffmpeg`; without it, size only.** Example: as A when installed. Drawback:
  without ffmpeg nothing beyond size.
- **C. Summary only, no frames ever.** Example: "0:42, 1920x1080". Drawback: you can't see what changed.

**Recommendation:** A, because the summary works for everyone and frames come free where ffmpeg already exists.

**Answer:** The summary from our own header reader for everyone, and look into showing the video itself, even
as an optional install (maintainer, 2026-12-16). See "Playing video (research for D3)" below.

### D4. How large a file should be previewed?

status: answered

**Evidence:** Decoding is in memory. A 200 MB PSD or video read whole would stall a background thread and use
that much memory; `git cat-file --batch` reports the size before sending the body.

- **A. 50 MB for images and PDFs, any size for summaries that read only headers (recommended).** Example: a 120 MB
  video still shows its length (header only); a 60 MB PNG says "too large to preview (60 MB)" with a "Preview
  anyway" button. Drawback: one more button for big files.
- **B. 10 MB.** Example: most screenshots and icons preview; large art doesn't. Drawback: more "too large".
- **C. No limit.** Drawback: a huge file can freeze the preview for seconds and use a lot of memory.

**Recommendation:** A, because headers are cheap and the button keeps the choice with the user.

**Answer:** 10 MB with a "Preview anyway" button (maintainer, 2026-12-16). Header-only summaries still work at
any size.

## Test steps the maintainer can run

1. In a scratch repo, commit `logo.png`, change it, open the change: old and new side by side with sizes; switch
   to Swipe and drag; switch to Onion skin and slide.
2. Commit a `.docx`, edit it in Word, commit: the change lists the changed entries inside it.
3. Commit a PDF, replace it with a longer one: page counts old and new (and pages, if D2 B).
4. Commit a short `.mp4`: length and resolution (and stills, if ffmpeg is installed and D3 A).
5. A file tracked by Git LFS without its object fetched: "Stored in Git LFS", its size; nothing downloads.
6. Regression: text diffs, the editor, and conflicts on text files behave as before; a 500 MB binary in the repo
   does not slow the graph or the staging list.
