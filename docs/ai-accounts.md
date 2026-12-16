# Claude accounts by hand

Git-eze's AI assistance runs your own Claude Code (`claude`). It uses your normal sign-in unless you add another
account. Settings > General > AI assistance > More options > Add Claude account does all of this for you; these
are the same steps by hand, for a folder you keep yourself. Git-eze never sees your password or token: `claude`
keeps them.

The examples use account folder 2 under Git-eze's data folder. Any folder works.

## PowerShell

1. Create the account's folder:

   ```powershell
   New-Item -ItemType Directory -Force 'C:\Users\you\AppData\Local\Git-eze\ai-accounts\claude\2'
   ```

2. Point Claude at it, for this window only:

   ```powershell
   $env:CLAUDE_CONFIG_DIR = 'C:\Users\you\AppData\Local\Git-eze\ai-accounts\claude\2'
   ```

3. Sign in (a browser opens; use `--console` instead of `--claudeai` for API billing):

   ```powershell
   claude auth login --claudeai
   ```

4. Check it:

   ```powershell
   claude auth status
   ```

## Command Prompt

1. `mkdir "C:\Users\you\AppData\Local\Git-eze\ai-accounts\claude\2"`
2. `set "CLAUDE_CONFIG_DIR=C:\Users\you\AppData\Local\Git-eze\ai-accounts\claude\2"`
3. `claude auth login --claudeai`
4. `claude auth status`

## bash

1. `mkdir -p '/home/you/.local/share/Git-eze/ai-accounts/claude/2'`
2. `export CLAUDE_CONFIG_DIR='/home/you/.local/share/Git-eze/ai-accounts/claude/2'`
3. `claude auth login --claudeai`
4. `claude auth status`

## zsh

The same as bash: `mkdir -p '/home/you/.local/share/Git-eze/ai-accounts/claude/2'`, then
`export CLAUDE_CONFIG_DIR='/home/you/.local/share/Git-eze/ai-accounts/claude/2'`, `claude auth login --claudeai` and
`claude auth status`. On macOS the data folder is `~/Library/Application Support/Git-eze`.

## Use it in Git-eze

Settings > General > AI assistance > More options > Use an existing folder, and pick the folder. Then choose it as
the default, or for one repository under Settings > Repository > AI for this repository. Git-eze passes the folder
to each call itself, so you never need `CLAUDE_CONFIG_DIR` set for it; set it for good (`setx` on Windows, a line in
`~/.bashrc` or `~/.zshrc`) only if this account should also be your terminal's default.
