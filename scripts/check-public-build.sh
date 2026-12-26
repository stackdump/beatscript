#!/usr/bin/env bash
# check-public-build.sh: what may be in a default build of this repo. Code is MIT, BeatScript programs and content
# are CC0 (LICENSE, REUSE.toml); nothing private, nothing under a licence that bars redistribution.
#
#   scripts/check-public-build.sh            all checks
#   scripts/check-public-build.sh --tree     only the dependency check (fast)
#
# 1. The dependency check: a default build of every shipped target (the wasm, the server, the CLIs, the language
#    crates) has none of
#      - djlexicon-booth   the booth's private pronouncing dictionary (CMUdict); it is not in this repo at all
#      - windwheel         the Wheel (public, MIT): behind djhost's off-by-default `windwheel` feature and beatscript-api's
#                          off-by-default `wheel` feature (src/wheel.rs), which only what plays a program's `wheel` lines turns
#                          on: the browser module (djweb) and the offline render (beatscript-cli's `beatscript render`, and
#                          beatscript-serve, which links that render): no other target
#      - djrust-wallet     the booth identity, behind djhost's off-by-default `wallet` feature
#      - ptts              the speech runtime of spoken samples (MIT OR Apache-2.0, vendored in crates/beatscript-speech): only
#                          beatscript-cli's off-by-default `speech` feature pulls it in; the model itself is never in a build
#                          (fetched on demand, scripts/fetch-phonon.sh)
#    in its tree. djhost itself may be there (beatscript-serve reads its ontology vocabulary, beatscript its render path).
# 2. The workspace has exactly the allowlisted members: a new crate is a decision, not an accident. (ptts is one because it is
#    a path dependency inside the repo, vendored in crates/beatscript-speech/vendor: cargo makes every such crate a member.)
# 3. No pronouncing-dictionary data: no file named like CMUdict, and no file of dictionary-shaped ARPAbet lines.
#    The lexicon (crates/djengine/data/lexicon.txt) is written by hand and CC0.
# 4. No Apple loop audio (.caf/.aif/.aiff): programs reference loops by hash only.
# 5. No speech model on the public site: nothing in deploy/ or the workflows fetches it, builds with the `speech` feature or starts
#    the server with -local-speech, and the page loads js/speech.js in one place, behind its check for a local site.
set -euo pipefail
cd "$(dirname "$0")/.."
targets=(djweb beatscript-serve beatscript-api beatscriptls djlive djengine beatscript-seal beatscript beatscript-round beatscript-blocks)
members=(beatscript-api beatscript-blocks beatscript-cli beatscriptls beatscript-round beatscript-seal beatscript-serve beatscript-speech djengine djhost djlive djweb ptts)
banned='^(djlexicon-booth|windwheel|djrust-wallet|ptts) '
fail=0

# the page and the render play the Wheel (beatscript-api src/wheel.rs, its `wheel` feature): windwheel is allowed in the browser
# module, the render (beatscript-cli) and the server that links it, and nowhere else
banned_in() { case $1 in djweb|beatscript-serve|beatscript|beatscript-cli) printf '%s' '^(djlexicon-booth|djrust-wallet|ptts) ' ;; *) printf '%s' "$banned" ;; esac; }

for p in "${targets[@]}"; do
  if hits=$(cargo tree -q -p "$p" -e normal,build --prefix none 2>/dev/null | grep -E "$(banned_in "$p")" | sort -u) && [ -n "$hits" ]; then
    echo "check-public-build: a default build of $p has $(printf '%s' "$hits" | awk '{print $1}' | tr '\n' ' ')in its tree" >&2
    for b in $(printf '%s\n' "$hits" | awk '{print $1}'); do cargo tree -q -p "$p" -e normal,build -i "$b" >&2 || true; done
    fail=1
  fi
done
if [ "${1:-}" = "--tree" ]; then
  [ $fail = 0 ] && echo "check-public-build: ok (no default build has djlexicon-booth, windwheel (but the page's and the render's) or djrust-wallet)"
  exit $fail
fi

have=$(cargo metadata -q --no-deps --format-version 1 | python3 -c 'import json,sys; print(" ".join(sorted(p["name"] for p in json.load(sys.stdin)["packages"])))')
want=$(printf '%s\n' "${members[@]}" | LC_ALL=C sort | tr '\n' ' ' | sed 's/ $//')
if [ "$have" != "$want" ]; then
  echo "check-public-build: workspace members are [$have], the allowlist is [$want] (scripts/check-public-build.sh)" >&2
  fail=1
fi

list() { if git rev-parse --git-dir >/dev/null 2>&1; then git ls-files -co --exclude-standard; else find . -type f -not -path './target*' | sed 's|^\./||'; fi; }
if n=$(list | grep -iE 'cmudict|cmu[-_]?dict|\.dict(\.z)?$') && [ -n "$n" ]; then
  echo "check-public-build: pronouncing-dictionary files: $n" >&2; fail=1
fi
# ARPAbet with stress digits, `WORD  W ER1 D`: a dictionary has thousands of such lines; allow a handful (docs)
arpa="^[A-Z][A-Z'.-]*(\([0-9]\))?  ?([A-Z]{1,2}[012]? )+[A-Z]{1,2}[012]?$"
if d=$(list | grep -vE '\.(png|ttf|wasm|gz|br)$' | xargs -d '\n' grep -cIE "$arpa" 2>/dev/null | awk -F: '$2 > 50') && [ -n "$d" ]; then
  echo "check-public-build: dictionary-shaped ARPAbet lines in: $d" >&2; fail=1
fi
if a=$(list | grep -iE '\.(caf|aif|aiff)$') && [ -n "$a" ]; then
  echo "check-public-build: Apple loop audio in the tree: $a" >&2; fail=1
fi

# spoken samples are local only (docs/beatscript/ext-say.md); comment lines may say so
if s=$(list | grep -E '^(deploy|\.github|crates/beatscript-serve/deploy|site/deploy)/' | xargs -d '\n' grep -nE 'fetch-speech-web|fetch-phonon|local-speech|LOCAL_SPEECH|features?[ =]+[^#]*speech' 2>/dev/null | grep -vE '^[^:]+:[0-9]+:[[:space:]]*#') && [ -n "$s" ]; then
  echo "check-public-build: the public deploy would carry the speech model: $s" >&2; fail=1
fi
if [ "$(grep -rlE "speech(-worker)?\.js['\"]" site/web --include=*.js --include=*.html | sort | tr '\n' ' ')" != "site/web/js/app.js site/web/js/speech.js " ] || [ "$(grep -c "import('./speech.js')" site/web/js/app.js)" != 1 ]; then
  echo "check-public-build: speech.js is loaded somewhere other than App.prepareSpeech (site/web/js/app.js)" >&2; fail=1
fi

[ $fail = 0 ] && echo "check-public-build: ok (no default build has djlexicon-booth, windwheel (but the page's and the render's) or djrust-wallet; no speech model in the deploy; members as allowlisted; no dictionary data; no loop audio)"
exit $fail
