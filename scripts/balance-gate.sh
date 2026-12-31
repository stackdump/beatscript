#!/usr/bin/env bash
# balance-gate.sh: the generator's balance gate (crates/beatscript-cli/src/gate.rs) on a machine of one's own. It builds the CLI
# on the build host (scripts/build-host.sh: BUILD_HOST, else this machine, else BUILD_HOSTS) and runs `beatscript balance`:
# every genre at five fixed seeds on the latest generator, each song rendered whole and measured. Exit 0: every song is inside
# its genre's targets. Exit 1: some are not, each named. About a minute of rendering on 12 cores, after the build.
#
#   scripts/balance-gate.sh [ARGS...]            ARGS go to `beatscript balance` (--generator 7, --genres acid,trap, --json)
#   scripts/balance-gate.sh --since COMMIT       only when something the sound comes from moved since COMMIT
#
# deploy/deploy.sh runs it before the build, with --since the commit that is live. CI does not run it.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
# what a generated track's sound comes from: the generator, the language, the host's voices and the engine's pin
SOUND=(crates/beatscript-api/src crates/djlive/src crates/djhost/src crates/beatscript-cli/src Cargo.toml Cargo.lock)
if [ "${1:-}" = --since ]; then
  since=${2:-}
  shift; [ $# = 0 ] || shift
  if [ -n "$since" ] && git cat-file -e "$since^{commit}" 2>/dev/null; then
    if git diff --quiet "$since" HEAD -- "${SOUND[@]}"; then echo "balance gate: nothing a generated track's sound comes from moved since ${since:0:7}: skipped"; exit 0; fi
  else
    echo "balance gate: no commit to compare with: running it"
  fi
fi
. scripts/build-host.sh
pick_build_host cargo
dir=${BEATSCRIPT_BUILD_DIR:-beatscript-web-build}/balance
echo "== balance gate on $BH_NAME"
if [ "$BH" = local ]; then
  cargo build --release --locked -q -p beatscript-cli
  exec "${CARGO_TARGET_DIR:-target}/release/beatscript" balance "$@"
fi
# (printf with no arguments would print one empty one)
args=; [ $# = 0 ] || args=$(printf '%q ' "$@")
bh_sh "mkdir -p '$dir'"
$BH_RSYNC -az --delete --exclude /target --exclude '/target-*' --exclude /.git --exclude /dist --exclude node_modules "$root/" "$(bh_path "$dir/")"
bh_sh "$BH_ENV cd '$dir' && cargo build --release --locked -q -p beatscript-cli && target/release/beatscript balance $args"
