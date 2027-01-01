#!/usr/bin/env bash
# merge-main.sh: merge main into this branch without conflicts in the generated files.
#
#   scripts/merge-main.sh [REF]      REF: what to merge, default origin/main (fetched first)
#
# Almost any two pull requests change the same generated files (scripts/regenerate.sh lists them), and a text merge of those
# means nothing: they are a function of the tree. So this keeps this branch's copies during the merge, and rebuilds them from the
# merged tree before the commit. A conflict in a file somebody wrote still stops it: settle it, then run scripts/regenerate.sh,
# `git add` and `git commit`. It compiles (regenerate.sh does), so run it where builds run.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[ -z "$(git status --porcelain -uno)" ] || { echo "merge-main: commit your changes first" >&2; exit 2; }
ref=${1:-origin/main}
[ $# -gt 0 ] || git fetch -q origin main

# the one list of generated paths is regenerate.sh's
generated=()
while read -r p; do generated+=("$p"); done < <(sed -n '/^GENERATED=(/,/^)/p' scripts/regenerate.sh | sed '1d;$d') # (no mapfile: a Mac's bash is 3.2)
[ "${#generated[@]}" -gt 0 ] || { echo "merge-main: no GENERATED list in scripts/regenerate.sh" >&2; exit 2; }
attrs=$(mktemp)
trap 'rm -f "$attrs"' EXIT
for p in "${generated[@]}"; do
  if [ -d "$p" ]; then echo "/$p/** merge=generated"; else echo "/$p merge=generated"; fi
done > "$attrs"
# both branches add an entry at the top of the changelog: both are kept (.gitattributes has it too, for a plain merge of newer branches)
echo "/CHANGELOG.md merge=union" >> "$attrs"

# the driver `true` leaves this branch's copy as it is and calls it merged
if ! git -c core.attributesFile="$attrs" -c merge.generated.driver=true merge --no-ff --no-commit "$ref"; then
  echo "merge-main: these are for you to settle; then scripts/regenerate.sh, git add, git commit:" >&2
  git diff --name-only --diff-filter=U >&2
  exit 1
fi
git rev-parse -q --verify MERGE_HEAD >/dev/null || exit 0 # already up to date
scripts/regenerate.sh
git add -- "${generated[@]}"
git commit --no-edit
