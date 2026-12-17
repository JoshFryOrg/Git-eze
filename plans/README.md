# Plans

Checked against the code on 2026-12-16. `forges`, `rename-git-eze`, `cli-and-plugin` and `next-features` were fully
built and are deleted (in the history; the last two's answers are in `decisions/`). `file-preview` and `ai-assist` closed on
2026-12-17 (answers in `decisions/file-preview.md` and `decisions/ai-assist.md`). Still owed for those two: the
screenshots (the Timeline panel, previews, the bell, the review diff and its comment markers and Reply, the bisect
banner and range shading, the conflict cards' boxes, the workspace overview), the CLI's not-verified items (install
from the pushed branch, `update install`, `pr create` against GitHub), and the new review comments against real
GitLab, Azure DevOps and Gitea servers (tested on fake CLIs only). What each plan below still owes, besides screenshots:

| Plan | State | Left to build | Open decisions |
| --- | --- | --- | --- |
| [git-eze](git-eze.md) | 0.1.0 released; 0.1.1 in review (`next/0.1.1`); `next/0.1.2` moves the deploy to native runners (four platforms, MSVC + WiX installer, a macOS asset) | The queued list in the plan; the first real deploy run (aarch64 Linux and macOS are proved only there) | `decisions/release-pipeline.md` D1, D2 |
| [simple-by-default](simple-by-default.md) | S0-S4c built | The S5 usability pass (D3, the grouped shortcut sheet and the four third-pass leftovers built on `next/0.1.2`, 2026-12-16) | none |
