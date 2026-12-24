#!/usr/bin/env bash
# fetch-speech-web.sh: what the page's spoken samples load (site/web/js/speech-worker.js, docs/beatscript/ext-say.md "In the
# browser"), into DIR (default site/web/speech), each file at its pinned version and checked against its pinned SHA-256:
#
#   phonon-tts-0.8.1/        the WebAssembly runtime: phonon-tts 0.8.1 from npm (MIT OR Apache-2.0), the single-threaded module
#                            without Relaxed SIMD (phonon_tts_simd_bg.wasm, the canonical one) and its glue, with the licences
#                            and THIRD_PARTY_LICENSES.md the package ships
#   phonon-31m-en/<rev>/     the model, gradium/phonon-31m-en (Apache-2.0): model.q8.gguf (64.5 MB), tokenizer.json, config.json,
#                            LICENSE
#   phonon-voices/<rev>/     the 37 English voices of gradium/phonon-voices (Apache-2.0, its README), 256 KB each, as
#                            crates/djlive/src/say.rs pins them, and the README that states the licence
#
#   scripts/fetch-speech-web.sh [DIR]      idempotent: a file already there with its pinned hash is kept
#
# For a site on your own machine only (docs/beatscript/ext-say.md, "On your own machine"): beatscript-serve streams DIR at /speech/ when it
# is started with -local-speech, and answers 404 there otherwise. Nothing of it is in the repo, and no deploy runs this
# (scripts/check-public-build.sh holds deploy/ to that).
set -euo pipefail
cd "$(dirname "$0")/.."
dir=${1:-site/web/speech}
NPM_TGZ=https://registry.npmjs.org/phonon-tts/-/phonon-tts-0.8.1.tgz
NPM_SHA=dcd1f2689b95172f7d6cff4bcc4bdcd5b43590ea23fe692e79bc88530ce90ad1
MODEL_REV=8f7a37c94a4c58b04c8287300c53f11d2e208eae
VOICES_REV=$(sed -n 's/^pub const VOICES_REVISION: &str = "\([0-9a-f]*\)";/\1/p' crates/djlive/src/say.rs)
[ -n "$VOICES_REV" ] || { echo "fetch-speech-web: no VOICES_REVISION in crates/djlive/src/say.rs" >&2; exit 1; }
sha() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
n=0
# get URL SHA OUT: fetched only when OUT is missing or not its pin
get() {
  local url=$1 want=$2 out=$3
  if [ -f "$out" ] && [ "$(sha "$out")" = "$want" ]; then return 0; fi
  mkdir -p "$(dirname "$out")"
  curl -fsSL --retry 3 -o "$out.part" "$url"
  local got; got=$(sha "$out.part")
  if [ "$got" != "$want" ]; then rm -f "$out.part"; echo "fetch-speech-web: $out is sha256 $got, want $want" >&2; exit 1; fi
  mv "$out.part" "$out"; n=$((n + 1))
}

# the runtime, out of the npm tarball (checked as a whole, then each file kept is checked again)
rt=$dir/phonon-tts-0.8.1
declare -A RT=(
  [wasm/phonon_tts.js]=7f41714ea9aa40573361755320c4e8d0a2a145e2e08570c7dc1e6bf8086527a3
  [wasm/phonon_tts_simd_bg.wasm]=bf2e107fb53bae918ff52548f9df98583cc58186ce1562b547182c4f73f23c4a
  [LICENSE-APACHE]=c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4
  [LICENSE-MIT]=23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3
  [THIRD_PARTY_LICENSES.md]=c30866e0643939fe87fbef7eb67f2b65196007a59770eec232746358e04fcb80
)
need=0
for f in "${!RT[@]}"; do o=$rt/$(basename "$f"); { [ -f "$o" ] && [ "$(sha "$o")" = "${RT[$f]}" ]; } || need=1; done
if [ $need = 1 ]; then
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  get "$NPM_TGZ" "$NPM_SHA" "$tmp/phonon-tts.tgz"
  tar -xzf "$tmp/phonon-tts.tgz" -C "$tmp"
  mkdir -p "$rt"
  for f in "${!RT[@]}"; do
    got=$(sha "$tmp/package/$f")
    [ "$got" = "${RT[$f]}" ] || { echo "fetch-speech-web: package/$f is sha256 $got, want ${RT[$f]}" >&2; exit 1; }
    cp "$tmp/package/$f" "$rt/$(basename "$f")"
  done
fi

# the model
md=$dir/phonon-31m-en/$MODEL_REV
hf=https://huggingface.co/gradium/phonon-31m-en/resolve/$MODEL_REV
get "$hf/model.q8.gguf" a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae "$md/model.q8.gguf"
get "$hf/tokenizer.json" 691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936 "$md/tokenizer.json" # gitleaks:allow (a public file's SHA-256)
get "$hf/config.json" b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85 "$md/config.json"
get "$hf/LICENSE" c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4 "$md/LICENSE"

# the voices: every one say.rs pins (name, id, sha256)
vd=$dir/phonon-voices/$VOICES_REV
hv=https://huggingface.co/gradium/phonon-voices/resolve/$VOICES_REV
count=0
while read -r id want; do
  get "$hv/voices/$id.safetensors" "$want" "$vd/voices/$id.safetensors"
  count=$((count + 1))
done < <(sed -n 's/^ *v("[a-z]*", "\([A-Za-z0-9_-]*\)", "\([0-9a-f]\{64\}\)".*/\1 \2/p' crates/djlive/src/say.rs)
[ "$count" -ge 37 ] || { echo "fetch-speech-web: read $count voices from say.rs, want 37" >&2; exit 1; }
[ -f "$vd/README.md" ] || { curl -fsSL --retry 3 -o "$vd/README.md.part" "$hv/README.md" && mv "$vd/README.md.part" "$vd/README.md"; n=$((n + 1)); }
grep -qi 'license: *apache-2.0' "$vd/README.md" || { echo "fetch-speech-web: the voices' README no longer says apache-2.0: stop and look" >&2; exit 1; }

cat > "$dir/NOTICE.md" <<EOF
# Spoken samples: third-party files served at /speech/

- phonon-tts-0.8.1/: phonon-tts 0.8.1 (npm; https://github.com/gradium-ai/xn-ptts), MIT OR Apache-2.0: LICENSE-MIT,
  LICENSE-APACHE; the crates compiled into the module: THIRD_PARTY_LICENSES.md.
- phonon-31m-en/$MODEL_REV/: gradium/phonon-31m-en (Hugging Face), Apache-2.0: LICENSE.
- phonon-voices/$VOICES_REV/: gradium/phonon-voices (Hugging Face), Apache-2.0 (README.md metadata).

Audio the page makes with them is the model's output: the program text keeps its own licence (CC0 by default); the clips are
not marked CC0. No voice is cloned: only these published voices are used.
EOF
echo "fetch-speech-web: $dir ok ($n fetched; $count voices)"
