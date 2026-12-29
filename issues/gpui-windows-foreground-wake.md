# GPUI on Windows: finished background work waits for the next window event

**Seen:** 2026-12-17, gpui 0.3.0 with `gpui_platform_windows` 0.3.0 (through gpui-kit 1.0), Windows 11.

After a fast burst of input, the results of background work (`cx.background_spawn(...).await` inside a
`cx.spawn` task) are not applied: the view stays on "Loading..." until the window gets any other event (a mouse
move is enough), and then every waiting result lands at once. Pressing Down 30 times at 10 ms intervals in the
graph of a large repository leaves the selected commit's "Changed files" on "Loading..." for as long as the mouse
is still; a log shows the background reads finished, and the main-thread continuation ran 1 time before a
mouse move and 31 times after it.

It is not our task handling: the same happens with the original detached tasks and with blocking git reads
(checked 2026-12-17 by switching each back). The code involved is `WindowsDispatcher::dispatch_on_main_thread`
(posts `WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD` only when its `wake_posted` flag was clear) and
`WindowsPlatform::run_foreground_task` (a 10 ms budget, then it pumps input messages and posts the wake again).
A wake appears to be lost under a flood of input. Earlier reports of the same kind: zed-industries/zed#23283
("foreground tasks sometimes weren't dispatched to the main thread until there was user input") and
zed-industries/gpui#157 (panes stop rendering until mouse or keyboard input).

**Reproduce:** `bash ci/bench.sh <scratch>` to build the 100k-commit repository, open it, click a commit, then
post 30 Down key presses 10 ms apart (`PostMessage` WM_KEYDOWN/WM_KEYUP); wait: "Loading..." stays; move the
mouse: the files appear.

**Checked again 2026-12-28** (0.1.9, 30,000 and 100,000 commits, 30 Down presses 10 ms apart, pictures before and
after a mouse move): none of 51 bursts needed the move. 0.1.4, on the same library version, needed it in at most 1 of
47, which may have been a slow read. Not seen often enough to work round; look again if it is reported.

**Workaround in place:** none (a workaround is the maintainer's call).

**Upstream report:** to file against gpui's Windows platform, with this reproduction.
**Drop when:** a gpui release no longer shows it with the reproduction above.
