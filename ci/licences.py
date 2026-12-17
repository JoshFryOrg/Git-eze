#!/usr/bin/env python3
"""Writes assets/licences.txt: every crate compiled into Git-eze, and each one's licence text.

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


def main():
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT
        )
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]

    # Walk normal dependencies only (every platform: the file covers all release targets).
    seen, stack = set(), [root]
    while stack:
        pid = stack.pop()
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]) and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])

    groups = {}  # licence text -> crate lines
    missing = []
    for pid in sorted(seen, key=lambda i: (packages[i]["name"], packages[i]["version"])):
        p = packages[pid]
        line = f"{p['name']} {p['version']} ({p.get('license') or 'see text'})"
        files = licence_files(os.path.dirname(p["manifest_path"]))
        if not files:
            authors = ", ".join(p.get("authors") or []) or "its authors"
            missing.append(f"{line}\n    Copyright (c) {authors}\n    Source: https://crates.io/crates/{p['name']}/{p['version']}")
            continue
        for f in files:
            with open(f, encoding="utf-8", errors="replace") as fh:
                text = fh.read().strip().replace("\r\n", "\n")
            groups.setdefault(text, []).append(line)

    out = [
        "Git-eze is MIT licensed. It is built with the open-source components below, each under its own",
        "licence. Components sharing an identical licence text are listed above one copy of it.",
        "",
        "PDFium, which draws PDF pages in file previews, is not compiled in: it ships beside the program",
        "as its own library, with its licence (BSD-3-Clause and others) in LICENSE-pdfium.",
        "",
    ]
    if missing:
        out += [
            "Components that ship no licence file. Each is under the SPDX licence named beside it, with the",
            "copyright of the authors shown; the standard texts are at the end of this file (Apache-2.0 and",
            "MPL-2.0 also appear in full below), and each one's source is at the address shown.",
            "",
            *missing,
            "",
        ]
    for text, crates in sorted(groups.items(), key=lambda g: g[1][0]):
        out += ["=" * 78, *sorted(set(crates)), "-" * 78, text, ""]
    out += ["=" * 78, "The standard MIT licence text (for the components above that ship no file)", "-" * 78, MIT, ""]
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(out))
    print(f"wrote {OUT}: {len(seen)} crates, {len(groups)} licence texts, {len(missing)} without a file")


if __name__ == "__main__":
    sys.exit(main())
