#!/usr/bin/env python3
"""Writes assets/licences.json (shown under Settings, About, one entry per component) and
assets/licences.txt (the same, as one notices file for release archives): every crate compiled
into Git-eze, and each one's licence text.

Run after any change to Cargo.lock (`python3 ci/licences.py`); a test fails while the file misses a crate.
Reads `cargo metadata` and the licence files each crate ships in its source folder. Crates that share an
identical licence text are listed together above one copy of it. Build-only and test-only crates are left
out: they are not in the program.
"""

import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "licences.txt")
OUT_JSON = os.path.join(ROOT, "assets", "licences.json")
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO
EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE
USE OR OTHER DEALINGS IN THE SOFTWARE."""
PREFIXES = ("licence", "license", "copying", "notice", "unlicense")


def licence_files(folder):
    found = []
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if os.path.isfile(path) and name.lower().startswith(PREFIXES):
            found.append(path)
    return found


def standard_for(expr):
    """The licence whose standard text applies to a component with no file: MIT when offered."""
    for name in ("MIT", "Apache-2.0", "MPL-2.0"):
        if name in expr:
            return name
    raise SystemExit(f"no standard text for {expr}; add one to ci/licences.py")


def compiled_crates():
    """Every package in the program: normal dependencies only, for every platform."""
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT
        )
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, stack = set(), [meta["resolve"]["root"]]
    while stack:
        pid = stack.pop()
        for dep in nodes[pid]["deps"]:
            normal = any(k["kind"] is None for k in dep["dep_kinds"])
            if normal and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])
    return sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))


class Collected:
    """Each crate's entry, the licence texts they share, and the lines of the notices file."""

    def __init__(self):
        self.groups = {}  # licence text -> crate lines
        self.missing = []
        self.texts, self.text_ids, self.components = [], {}, []

    def text_id(self, text):
        if text not in self.text_ids:
            self.text_ids[text] = len(self.texts)
            self.texts.append(text)
        return self.text_ids[text]

    def add(self, p):
        source = f"https://crates.io/crates/{p['name']}/{p['version']}"
        line = f"{p['name']} {p['version']} ({p.get('license') or 'see text'})"
        authors = ", ".join(p.get("authors") or []) or "its authors"
        entry = {
            "name": p["name"],
            "version": p["version"],
            "licence": p.get("license") or "see text",
            "authors": authors,
            "source": source,
            "texts": [],
        }
        self.components.append(entry)
        files = licence_files(os.path.dirname(p["manifest_path"]))
        if not files:
            standard = "STANDARD:" + standard_for(entry["licence"])
            entry["texts"].append(self.text_id(standard))
            self.missing.append(
                f"{line}\n    Copyright (c) {authors}\n    Source: {source}"
            )
        for f in files:
            with open(f, encoding="utf-8", errors="replace") as fh:
                text = fh.read().strip().replace("\r\n", "\n")
            self.groups.setdefault(text, []).append(line)
            entry["texts"].append(self.text_id(text))

    def fill_standard_texts(self):
        """The standard texts for crates that ship no file, taken from crates that do."""
        full = list(self.groups)
        apache = (
            t for t in full if "Version 2.0, January 2004" in t and "MIT" not in t[:200]
        )
        standard = {
            "MIT": "Copyright (c) the authors named above\n\n" + MIT,
            "Apache-2.0": max(apache, key=lambda t: len(self.groups[t])),
            "MPL-2.0": next(
                t for t in full if t.startswith("Mozilla Public License Version 2.0")
            ),
        }
        for key, i in self.text_ids.items():
            if key.startswith("STANDARD:"):
                name = key.split(":", 1)[1]
                self.texts[i] = (
                    f"This component ships no licence file. It is under {name}, with the "
                    f"copyright of its authors; the standard {name} text follows.\n\n"
                    + standard[name]
                )


def notices_text(c):
    out = [
        "Git-eze is MIT licensed. It is built with the open-source components below, each under its own",
        "licence. Components sharing an identical licence text are listed above one copy of it.",
        "",
        "PDFium, which draws PDF pages in file previews, is not compiled in: it ships beside the program",
        "as its own library, with its licence (BSD-3-Clause and others) in LICENSE-pdfium.",
        "",
    ]
    if c.missing:
        out += [
            "Components that ship no licence file. Each is under the SPDX licence named beside it, with the",
            "copyright of the authors shown; the standard texts are at the end of this file (Apache-2.0 and",
            "MPL-2.0 also appear in full below), and each one's source is at the address shown.",
            "",
            *c.missing,
            "",
        ]
    for text, crates in sorted(c.groups.items(), key=lambda g: g[1][0]):
        out += ["=" * 78, *sorted(set(crates)), "-" * 78, text, ""]
    out += [
        "=" * 78,
        "The standard MIT licence text (for the components above that ship no file)",
    ]
    out += ["-" * 78, MIT, ""]
    return "\n".join(out)


def main():
    c = Collected()
    crates = compiled_crates()
    for p in crates:
        c.add(p)
    c.fill_standard_texts()
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(notices_text(c))
    with open(OUT_JSON, "w", encoding="utf-8", newline="\n") as fh:
        doc = {"components": c.components, "texts": c.texts}
        json.dump(doc, fh, ensure_ascii=False, indent=0)
        fh.write("\n")
    print(
        f"wrote {OUT}: {len(crates)} crates, {len(c.groups)} licence texts, "
        f"{len(c.missing)} without a file"
    )


if __name__ == "__main__":
    sys.exit(main())
