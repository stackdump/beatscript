#!/usr/bin/env bash
# ci-test.sh: the Rust tests, in parts that CI runs side by side (.github/workflows/ci.yml, job `test`).
#
#   scripts/ci-test.sh PART [ARGS...]   one part: render, render-more, api, serve, serve-routes, language (ARGS go to cargo test: --no-run)
#   scripts/ci-test.sh all              every part, one after another: the same tests as CI
#   scripts/ci-test.sh --list           each part's cargo arguments
#
# Nothing is left out by a new crate or test file: `render-more` is every test file of beatscript-cli that `render` does not
# name, and `language` is every workspace crate that no other part names and OUTSIDE does not give a reason for.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# crates whose tests CI does not run, and why
OUTSIDE="djhost beatscript-speech"
# djhost            the booth's host: its tests want audio and MIDI devices. CI checks that it builds with its optional features.
# beatscript-speech the speech runtime, off in every default build: its test needs the model (scripts/fetch-phonon.sh)

# `api` names the `wheel` feature: beatscript-cli and -serve turn it on, so in one build of everything beatscript-api was tested with
# it, and alone it would not be (three tests are only there with it).

RENDER="every_feature_is_heard export render_moves"

members() { sed -n 's/^  "crates\/\(.*\)",$/\1/p' Cargo.toml; }
args() {
  case $1 in
    render) echo "-p beatscript-cli $(printf -- '--test %s ' $RENDER)" ;;
    render-more)
      printf -- '-p beatscript-cli --bins --examples'
      for f in crates/beatscript-cli/tests/*.rs; do
        t=$(basename "$f" .rs)
        case " $RENDER " in *" $t "*) ;; *) printf -- ' --test %s' "$t" ;; esac
      done; echo ;;
    api) echo "-p beatscript-api -p beatscript-round --features beatscript-api/wheel" ;;
    serve) echo "-p beatscript-serve --lib --bins --examples" ;;
    serve-routes) echo "-p beatscript-serve --test *" ;;
    language)
      for m in $(members); do
        case " beatscript-cli beatscript-api beatscript-round beatscript-serve $OUTSIDE " in *" $m "*) ;; *) printf -- '-p %s ' "$m" ;; esac
      done; echo ;;
    *) echo "ci-test: no part $1" >&2; return 2 ;;
  esac
}
PARTS="render render-more api serve serve-routes language"

part() {
  local p=$1 a
  shift
  a=$(args "$p") || return 2
  echo "ci-test: $p: cargo test --locked $a $*"
  set -f # `--test *` is for cargo
  # shellcheck disable=SC2086
  cargo test --locked $a "$@"
  # (--lib --bins leaves the doc tests out, and cargo takes --doc only alone)
  [ "$p" != serve ] || cargo test --locked -p beatscript-serve --doc "$@"
}

case "${1:-}" in
  --list) for p in $PARTS; do echo "$p: $(args "$p")"; done ;;
  all) shift; for p in $PARTS; do part "$p" "$@"; done ;;
  ""|-h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d;s/^# \{0,1\}//'; [ -n "${1:-}" ] || exit 2 ;;
  *) part "$@" ;;
esac
