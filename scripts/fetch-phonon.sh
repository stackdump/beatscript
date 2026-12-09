#!/usr/bin/env bash
# fetch-phonon.sh: the speech model for spoken samples (`sample NAME from say "..."`, docs/beatscript/ext-say.md), fetched on
# demand: Phonon 31M (gradium/phonon-31m-en) and its voices (gradium/phonon-voices), both Apache-2.0, each file at its pinned
# revision and checked against its pinned SHA-256 (crates/beatscript-speech/src/lib.rs, crates/djlive/src/say.rs). Nothing of
# it is in this repo, the wasm or an app bundle.
#
#   scripts/fetch-phonon.sh [DIR] [VOICE...]    DIR default $BEATSCRIPT_PHONON_DIR, else ~/.cache/beatscript/phonon-31m-en;
#                                               the voices default to all 37 English ones (256 KB each)
#
# Needs a beatscript built with the speech feature (for the file list): cargo build --release -p beatscript-cli --features speech
set -euo pipefail
cd "$(dirname "$0")/.."
dir=${1:-${BEATSCRIPT_PHONON_DIR:-$HOME/.cache/beatscript/phonon-31m-en}}
shift || true
bin=${BEATSCRIPT_BIN:-${CARGO_TARGET_DIR:-target}/release/beatscript}
[ -x "$bin" ] || { echo "fetch-phonon: no $bin (cargo build --release -p beatscript-cli --features speech, or set BEATSCRIPT_BIN)" >&2; exit 2; }
mkdir -p "$dir/voices"
sha() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
n=0
while read -r url want path; do
  out="$dir/$path"
  if [ -f "$out" ] && [ "$(sha "$out")" = "$want" ]; then continue; fi
  curl -fsSL --retry 3 -o "$out.part" "$url"
  got=$(sha "$out.part")
  if [ "$got" != "$want" ]; then rm -f "$out.part"; echo "fetch-phonon: $path is sha256 $got, want $want" >&2; exit 1; fi
  mv "$out.part" "$out"; n=$((n + 1))
done < <("$bin" speech files "$@")
echo "fetch-phonon: $dir ok ($n fetched; Apache-2.0, see $dir/LICENSE)"
