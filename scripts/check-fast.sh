#!/usr/bin/env bash
# check-fast.sh: the checks that go stale when a feature, a page or a word changes, before a push. CI runs the same script as its
# job `stale files`, so what it finds is known in a few minutes and not at the end of the whole test run.
#
#   scripts/check-fast.sh [ARGS...]     ARGS go to cargo test before its `--` (--no-run)
#   scripts/check-fast.sh --files       only what needs no compiler: a second
#
#   the MCP exposure tables      mcp/testdata/exposure.json and tests/mcp_exposure.rs, against the tools and docs/beatscript/mcp.md
#   the generated files          tools-list.json and the ontology release, against what the tree generates
#                                (scripts/regenerate.sh rebuilds them)
#                                (--files: each release file and each source it was built from against release.lock, and
#                                djhost's header terms against the release)
#   the site's list of pages     the sitemap
#
# CI tests a pull request merged with main, not the branch: a branch behind main can pass here and fail there. It says so.
# It compiles, so run it where builds run.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
command -v cargo >/dev/null 2>&1 || PATH=$HOME/.cargo/bin:$PATH
export CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG:-0} CARGO_PROFILE_TEST_DEBUG=${CARGO_PROFILE_TEST_DEBUG:-0}

if [ -z "${CI:-}" ] && git fetch -q origin main 2>/dev/null; then
  behind=$(git rev-list --count HEAD..FETCH_HEAD)
  [ "$behind" = 0 ] || echo "check-fast: this branch is $behind commits behind main, and CI tests the merge: scripts/merge-main.sh first" >&2
fi

files() {
  local bad=0 tmp fetched name sum
  crates/beatscript-serve/ontology/sync.sh check || bad=1
  # release.lock's `inputs` line: the sources (ns/, generated/) the release was built from
  while read -r name sum; do
    [ "$(shasum -a 256 "crates/beatscript-serve/ontology/$name" | cut -d' ' -f1)" = "$sum" ] || { echo "STALE release/: $name has changed since it was built"; bad=1; }
  done < <(sed -n 's/^inputs //p' crates/beatscript-serve/ontology/release.lock | xargs -n 2)
  tmp=$(mktemp)
  fetched=$(python3 -I -c 'import json; print(json.load(open("crates/djhost/data/beatscript-ontology.json", encoding="utf-8"))["fetched"])')
  python3 -I tools/ontology/refresh.py --fetched "$fetched" --out "$tmp" >/dev/null || bad=1
  cmp -s "$tmp" crates/djhost/data/beatscript-ontology.json || { echo "STALE crates/djhost/data/beatscript-ontology.json: not what the release gives"; bad=1; }
  rm -f "$tmp"
  [ "$bad" = 0 ] || { echo "check-fast: FAILED: scripts/regenerate.sh, and commit what it changes" >&2; return 1; }
}
files
[ "${1:-}" != --files ] || { echo "check-fast: the files are ok"; exit 0; }

# every test here must run: one that is renamed would match nothing, and the check would pass without it
MUST="mcp::tools::exposure::every_shipped_feature_is_described_and_reachable_through_mcp
mcp::tools::tests::tools_list_matches_go_fixture
ontology::tests::fork_integrity
ontology::tests::mcp_tools_match_fixtures
ontology::vocab::tests::ontology_matches_beatscript_serve
opendata::tests::only_public_cc0_programs_are_listed
every_feature_is_reachable_and_described_through_mcp"

out=$(mktemp)
trap 'rm -f "$out"' EXIT
# shellcheck disable=SC2086
cargo test --locked --no-fail-fast -p beatscript-serve --lib --bin beatscript-serve --test mcp_exposure "$@" -- --exact $MUST 2>&1 | tee "$out" || {
  echo "check-fast: FAILED. A generated file that is stale: scripts/regenerate.sh. A row or a page: the message above names it." >&2
  exit 1
}
case " $* " in *" --no-run "*) exit 0 ;; esac
for t in $MUST; do grep -q "^test $t \.\.\. ok" "$out" || { echo "check-fast: $t did not run (renamed?)" >&2; exit 1; }; done
echo "check-fast: ok"
