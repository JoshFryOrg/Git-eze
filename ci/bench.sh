#!/usr/bin/env bash
# Measures Git-eze's reads on a large throwaway repository (plans/performance.md, P1).
#   bash ci/bench.sh <scratch-dir> [commits] [refs] [files]
# Builds the repository once (git fast-import), then times the CLI's reads, which call the same typed functions
# the app calls. Every command runs against the scratch repository only, with throwaway Git-eze folders.
set -euo pipefail

dir=${1:?usage: bench.sh <scratch-dir> [commits] [refs] [files]}
commits=${2:-100000}
refs=${3:-5000}
files=${4:-20000}
repo="$dir/bench-repo"
cli=${GIT_EZE_CLI:-target/release/git-eze-cli}
export GIT_EZE_CONFIG_DIR="$dir/config" GIT_EZE_CACHE_DIR="$dir/cache" GIT_EZE_DATA_DIR="$dir/data"

if [ ! -d "$repo/.git" ]; then
  git init -q -b main "$repo"
  # The first commit holds every file; each later commit changes one of them.
  # One awk process writes the whole stream: a shell loop spawns too many processes on Windows.
  awk -v commits="$commits" -v files="$files" 'BEGIN {
    print "commit refs/heads/main"
    print "committer Bench <bench@example.invalid> 1700000000 +0000"
    print "data 5"; print "init"
    for (f = 0; f < files; f++) {
      printf "M 100644 inline src/d%d/f%d.txt\ndata %d\n%d\n", f % 200, f, length(f ""), f
    }
    for (c = 1; c < commits; c++) {
      print "commit refs/heads/main"
      printf "committer Bench <bench@example.invalid> %d +0000\n", 1700000000 + c
      printf "data 8\nc%07d\n", c
      printf "M 100644 inline src/d%d/f%d.txt\ndata %d\n%d\n", c % 200, c % files, length(c ""), c
    }
  }' | git -C "$repo" fast-import --quiet
  git -C "$repo" log --format='create refs/heads/b%h %H' -n "$refs" main | git -C "$repo" update-ref --stdin
  # Packed, as git gc leaves a real repository: 5k loose ref files cost git itself over a second on Windows.
  git -C "$repo" pack-refs --all
  git -C "$repo" checkout -q main
  # 1k changed files for the status read.
  awk 'BEGIN { for (f = 0; f < 1000; f++) printf "src/d%d/f%d.txt\n", f % 200, f }' |
    (cd "$repo" && while read -r p; do echo x >>"$p"; done)
fi

measure() {
  local name=$1
  shift
  local best=999999 t0 t1 ms
  for _ in 1 2 3 4 5; do
    t0=$(date +%s%N)
    "$@" >/dev/null
    t1=$(date +%s%N)
    ms=$(((t1 - t0) / 1000000))
    ((ms < best)) && best=$ms
  done
  printf '%-28s %6d ms (best of 5)\n' "$name" "$best"
}

echo "repo: $commits commits, $refs refs, $files files, 1000 changed"
measure "git status (baseline)" git -C "$repo" status --porcelain=v2 -z
measure "cli status" "$cli" --repo "$repo" --json status
measure "cli log (200)" "$cli" --repo "$repo" --json log --limit 200
measure "cli branch list" "$cli" --repo "$repo" --json branch list
