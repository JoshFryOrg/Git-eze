# Usability script

For the maintainer to run with someone new to Git-eze, after a release that changes how a main task is done
(the "Simple by default" rules, `rulebook/ui.md`). Their hesitations become fixes, ranked by how many people they
stop.

About 20 minutes. Use a person who uses git but has not seen Git-eze. Use a fresh profile (`GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` set to empty
folders) and a throwaway GitHub repository they may push to. Prepare a second clone that already pushed a change
to the same line of `README.md`, so task 5 has a conflict. Read each task aloud as written. Don't point, and
don't name buttons. Ask them to think aloud. If they are stuck for two minutes, help them, and count it as a
stop.

1. **Clone**: "Make a copy of this repository on your computer: <address>."
2. **Commit**: "Change one line of README.md in any editor, then save that change in the history with a
   message."
3. **Push**: "Send your change to GitHub."
4. **Open a PR**: "Make a new branch, commit something on it, and ask for it to be reviewed on GitHub."
5. **Resolve a conflict**: "Bring in the latest from GitHub. When the two versions disagree, keep both lines,
   and finish."

**What to watch for:** where the eyes go first; any pause over three seconds; a wrong click (and what was
expected there); words they read aloud twice or ask about; a trip to Settings or the terminal; a dialog closed
without finishing; a message they don't understand; anything that changes on screen without them noticing.

**Where to record:** one row per hesitation in the table below: the task, what they did or said, the screen
(and screenshot), and a guess at the cause (which of the eight "Simple by default" rules or the "Consistent by default"
rules in `rulebook/ui.md`). Then rank them by how many tasks they slowed; the fixes become a plan.

| Task | What happened (their words) | Screen / shot | Cause (rule) | Fix |
| --- | --- | --- | --- | --- |
| | | | | |
