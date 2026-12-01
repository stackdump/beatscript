#!/usr/bin/env bash
# build-blocks-wasm.sh: build the Blocks module (crates/beatscript-blocks, docs/blocks.md) into one output directory, ready
# to be served as site/web/blocks/pkg/.
#
#   scripts/build-blocks-wasm.sh <outdir>
#
# writes  beatscript_blocks.js  beatscript_blocks_bg.wasm  beatscript_blocks.d.ts  beatscript_blocks_bg.wasm.d.ts
#
# - cargo, release, wasm32-unknown-unknown, into target-blocks/ (its own target dir; target-* is git-ignored), or
#   $BEATSCRIPT_BLOCKS_TARGET_DIR
# - wasm-bindgen CLI, --target web, --out-name beatscript_blocks: exactly the version the lockfile pins (as
#   build-web-wasm.sh checks it), on PATH or in ~/.local/opt/wasm-bindgen-X.Y.Z/bin
# - wasm-opt when installed (on PATH or ~/.local/opt/binaryen-*/bin), else skipped with a note
# - where: as build-web-wasm.sh, through scripts/build-host.sh (BUILD_HOST=local builds here, in place; BUILD_HOST=<ssh
#   host> rsyncs the tree there, builds, and copies the output back). Do not build on valoper: it runs out of memory.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd -P)
out=${1:?usage: scripts/build-blocks-wasm.sh <outdir>}
mkdir -p "$out"
out=$(cd "$out" && pwd -P)
want=$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/[^0-9.]/,"",$0); print; exit}' Cargo.lock)

if [ "${BUILD_HOST:-}" != local ]; then
  . scripts/build-host.sh
  pick_build_host cargo "wasm-bindgen=$want" || exit 2
fi
if [ "${BH:-local}" != local ]; then
  scratch=${BEATSCRIPT_BLOCKS_BUILD_DIR:-beatscript-blocks-build}
  echo "== build-blocks-wasm on $BH_NAME, scratch ~/$scratch"
  bh_sh "mkdir -p '$scratch' && rm -rf '$scratch/out'"
  RS="$BH_RSYNC -a --delete --delete-excluded --exclude=target/ --exclude=/target-*/ --exclude=.git/ --exclude=/dist/ --exclude=*.wav --exclude=*.sf2"
  $RS "$root/" "$(bh_path "$scratch/src/")"
  bh_sh "$BH_ENV cd '$scratch/src' && BUILD_HOST=local BEATSCRIPT_BLOCKS_TARGET_DIR=\"\$HOME/$scratch/target-blocks\" scripts/build-blocks-wasm.sh \"\$HOME/$scratch/out\""
  $BH_RSYNC -a "$(bh_path "$scratch/out/")" "$out/"
  echo "build-blocks-wasm: built on $BH_NAME, copied to $out"
  ls -l "$out"
  exit 0
fi

bindgen=wasm-bindgen
if ! command -v wasm-bindgen >/dev/null || [ "$(wasm-bindgen --version | awk '{print $2}')" != "$want" ]; then
  bindgen="$HOME/.local/opt/wasm-bindgen-$want/bin/wasm-bindgen"
  [ -x "$bindgen" ] || { echo "build-blocks-wasm: needs wasm-bindgen $want (cargo install wasm-bindgen-cli --version $want)" >&2; exit 2; }
fi
target=${BEATSCRIPT_BLOCKS_TARGET_DIR:-$root/target-blocks}
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$root=/beatscript --remap-path-prefix=$HOME/.cargo=/cargo" \
  cargo build --release --target wasm32-unknown-unknown -p beatscript-blocks --lib --target-dir "$target"
"$bindgen" --target web --out-name beatscript_blocks --out-dir "$out" "$target/wasm32-unknown-unknown/release/beatscript_blocks.wasm"
wasmopt=${WASM_OPT:-$(command -v wasm-opt || ls -d /opt/homebrew/bin/wasm-opt "$HOME"/.local/opt/binaryen-*/bin/wasm-opt "$HOME"/.local/opt/binaryen-*/*/bin/wasm-opt 2>/dev/null | tail -1 || true)}
if [ -n "$wasmopt" ] && [ -x "$wasmopt" ]; then
  "$wasmopt" -O2 --enable-bulk-memory --enable-nontrapping-float-to-int "$out/beatscript_blocks_bg.wasm" -o "$out/beatscript_blocks_bg.wasm.opt" && mv "$out/beatscript_blocks_bg.wasm.opt" "$out/beatscript_blocks_bg.wasm"
else
  echo "build-blocks-wasm: wasm-opt not installed, the .wasm is unoptimised"
fi
ls -l "$out"
