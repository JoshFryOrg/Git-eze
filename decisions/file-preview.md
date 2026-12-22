---
area: ui
---

# File previews: "see what changed in a picture, an archive, a PDF or a video, not just 'binary file changed'"

What the diff panel shows for files that are not plain text, and how they are read. The rules live in
`rulebook/ui.md`, `rulebook/network-and-privacy.md` and `rulebook/dependencies.md`; the patterns live in the
`git-eze-ui-and-layout` skill, "File previews". The plan `file-preview` was closed on 2026-12-17 when 0.1.3
shipped it.

## Decisions

### D1. How should Git-eze read zip archives?

status: answered

**Evidence:** No zip reader was in the tree (`cargo tree`: `flate2` and `zune-inflate` only). Listing needs only
the central directory, which has a fixed, documented layout (PKWARE APPNOTE).

- **A. Our own small reader for the file list (recommended).** Example: a `.docx` change shows
  `word/document.xml 18 KB -> 21 KB, word/media/image2.png added`. Drawback: there is no reading inside entries
  until decompression is added.
- **B. Add the `zip` crate.** Example: the same list, and opening entries comes cheaply later. Drawback: a new
  dependency to vet for a list we can read in about 150 lines.

**Recommendation:** A, because the list is all that is needed and it adds no dependency.

**Answer:** A, our own reader (maintainer, 2026-12-16).

### D2. How should PDFs be previewed?

status: answered

**Evidence:** No PDF renderer was in the tree. The options were PDFium (Chromium's C++ library), MuPDF (AGPL, so
off limits) or the user's own `pdftoppm`.

- **A. Page count and metadata only, from our own reader.** Example: "12 pages -> 14 pages". Drawback: you
  don't see the pages.
- **B. Pages through the user's `pdftoppm`, when installed.** Example: the first pages, old and new. Drawback:
  Windows users rarely have Poppler.
- **C. Bundle PDFium.** Example: pages always render. Drawback: a native library per platform in every download.

**Recommendation:** A then B, to keep the download small.

**Answer:** C, bundle PDFium (maintainer, 2026-12-16). The first page of each side is drawn; the pin and its
vetting are in `rulebook/dependencies.md`.

### D3. How should videos be previewed?

status: answered

**Evidence:** GPUI has no video support. Length and resolution need a container parser; frames need a decoder.

- **A. Length and resolution from our own MP4/WebM header reader; frames only through the user's `ffmpeg`.**
  Drawback: no frames for most users.
- **B. Always use the user's `ffprobe`/`ffmpeg`.** Drawback: nothing beyond size without it.
- **C. Summary only.** Drawback: you can't see what changed.

**Recommendation:** A.

**Answer:** The summary from our own header reader for everyone, and look into showing the video itself
(2026-12-16); then "full playback, with no bundled decoder that needs licensing" (2026-12-17). Built: playback
through each OS's own media framework (`app::file_preview::playback`), plus "Open in player".

### D4. How large a file should be previewed?

status: answered

**Evidence:** Decoding is in memory; `git cat-file --batch` reports the size before the body.

- **A. 50 MB for images and PDFs.** Drawback: one more button for big files.
- **B. 10 MB.** Drawback: more "too large".
- **C. No limit.** Drawback: a huge file can freeze the preview and use a lot of memory.

**Recommendation:** A.

**Answer:** 10 MB with a "Preview anyway" button (maintainer, 2026-12-16). Header-only summaries work at any size.

### D5. Which file kinds should get a preview next?

status: applied

**Answer:** A (maintainer, 2026-12-21): fonts and more PDF pages first. Landed in release 0.1.6 phase 10. A PDF draws
the first 5 pages of each version with a strip that says which pages changed, were added or removed, by what they
look like page by page (a page put in at the start moves every later one). A font shows its name, style and glyph
count, and its letters drawn as a picture of their outlines (`app::file_preview::font`), never loaded into gpui's or
the system's font engine: a font from a repository is untrusted, and one loaded into gpui stays for the session. WOFF
and WOFF2 are named but not drawn: unpacking them needs a Brotli decoder and a table rebuilder. Still open for later:
notebooks (B) and a file inside an archive (C).
