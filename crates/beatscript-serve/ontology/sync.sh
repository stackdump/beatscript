#!/usr/bin/env bash
# sync.sh: the BeatScript ontology release's checks.
#
#   sync.sh check           every release file against release.lock and manifest.json, and history/ (the bitwrap 0.2.0
#                           release and conventions module the ontology was forked from: test fixtures only) against
#                           history.lock (offline; `cargo test` checks the same and more: ontology::tests::fork_integrity)
#
# The release itself (release/, release.lock) is built by build.sh from ns/*.ttl and generated/, never copied from
# anywhere: since 0.5.0 the BeatScript ontology is the one source of the music terms, and nothing is fetched from
# bitwrap, at build or at serve time. bitwrap-map.tsv maps each bitwrap IRI to its IRI here.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

sums() { # LOCK DIR: every "<sha256>  <name>" line of LOCK against DIR/<name>
  local bad=0
  while read -r sum name; do
    case "$sum" in ''|\#*|source|inputs) continue ;; esac
    got=$(LC_ALL=C shasum -a 256 "$2/$name" | awk '{print $1}')
    [ "$got" = "$sum" ] || { echo "MISMATCH $2/$name: lock $sum, file $got"; bad=1; }
  done < "$1"
  return $bad
}

check() {
  local bad=0
  sums "$here/release.lock" "$here/release" || bad=1
  sums "$here/history.lock" "$here/history" || bad=1
  (cd "$here/release" && python3 -I - <<'PY') || bad=1
import hashlib, json, sys
m = json.load(open("manifest.json"))
bad = 0
for name, want in m["files"].items():
    got = hashlib.sha256(open(name, "rb").read()).hexdigest()
    if got != want:
        print(f"MISMATCH {name}: manifest {want}, file {got}"); bad = 1
sys.exit(bad)
PY
  [ $bad = 0 ] && (cd "$here/release" && python3 -I -c 'import json;m=json.load(open("manifest.json"));d=m["derived_from"];print("ok:", m["name"], m["version"], m["pack_content_sha256"][:16], "forked from", d["name"], d["version"], "carried through", d["carried_through"]["version"])')
  return $bad
}

case "${1:-}" in
check) check ;;
*) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
