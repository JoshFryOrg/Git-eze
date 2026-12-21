# Syntax colours in diffs and file views: decisions

From `plans/syntax-colours.md`, built and shipped in 0.1.4 (2026-12-18). Lasting rules are in
`rulebook/ui.md` and the UI skill; the plan itself is in the history.


### D1. Which highlighter should the diffs use?

status: applied

**Evidence:** `syntect` 5.3 and `two-face` 0.4 are already compiled in, because the file editor uses them
(`Cargo.lock`; `gpui-kit`'s `syntect` feature). `gpui-kit` 1.0 can switch to tree-sitter instead, with 36 grammars
(Rust, TypeScript/TSX, JavaScript, Python, Go, C, C++, C#, Java, Kotlin, Swift, Ruby, PHP, HTML, CSS, JSON, YAML,
TOML, Markdown, SQL, Bash, Lua, Zig, and more), each a C library compiled into the program. Turning tree-sitter on
switches the editor's highlighter too (`gpui-component` `highlighter/mod.rs`: syntect is used only when
tree-sitter is off).

- **A. syntect, as the editor (recommended).** Example: a `.rs`, `.vue`, `.ps1` or `Dockerfile` diff is coloured,
  with the same colours as the editor; no new crate. Drawback: grammars are regular expressions, so a few odd
  constructs (a nested template string) can be coloured slightly wrong.
- **B. tree-sitter, through gpui-kit.** Example: Rust or TypeScript colours follow the real parse, so every
  bracket and nested string is exact; the editor gets the same. Drawback: only 36 languages (a `.ps1`, `.vue` or
  `Dockerfile` would lose its colours, in the editor too); about 36 C grammars added to every build, a larger
  program and slower CI.
- **C. Both: tree-sitter where it has the language, syntect for the rest.** Example: Rust exact, PowerShell
  still coloured. Drawback: two engines, colours can differ slightly between languages; all of B's build cost.

**Recommendation:** A, because it costs no new dependency and covers every language the editor already colours;
tree-sitter can come later if a language looks wrong.

**Answer:** A, syntect, as the editor (maintainer, 2026-12-18).

### D2. Should a diff colour each line by itself, or read the whole file to colour it?

status: applied

**Evidence:** a diff shows pieces of a file. A line inside a multi-line comment or string looks like code when
coloured on its own (`app::diff_rows` has only the patch).

- **A. Read both sides of the file and colour them whole (recommended).** Example: a changed line in the middle
  of a `/* ... */` block is grey like a comment. Drawback: two extra reads (`git show`) when a diff opens; skipped
  for large files, which fall back to B.
- **B. Colour only the lines in the patch.** Example: fast, no extra read; the line in the middle of the comment
  block is coloured like code. Drawback: wrong inside multi-line comments and strings.

**Recommendation:** A, because wrong colours inside comments are what people notice first, and the reads are
small and off the UI thread.

**Answer:** A, read both sides of the file (maintainer, 2026-12-18).

### D3. Where should syntax colours appear?

status: applied

**Evidence:** file text is shown in the diff, blame, file history, a file at a revision and compare
(`ui::tab::explore`, `ui::tab::file_preview`).

- **A. Diffs first, the other read-only views in phase 3 (recommended).** Example: 0.1.4 colours every diff;
  blame and "file at a revision" follow in the same plan. Drawback: for a while blame is plain while diffs are
  coloured.
- **B. Diffs only.** Example: blame and the others stay plain. Drawback: the app looks inconsistent.
- **C. Every view at once.** Example: one release where all file text is coloured. Drawback: a larger change
  before anything ships.

**Recommendation:** A, because the diff is where people read code most.

**Answer:** C, every view at once (maintainer, 2026-12-18): phases 2 and 3 ship together.
