#!/usr/bin/env bash
# build.sh: build the BeatScript ontology release (release/ and release.lock) from its sources, then check it.
#
#   ns/*.ttl                    the hand-written modules, the one source of the music terms (src/ontology/fork.rs
#                               MODULES names them, in order): ontology.ttl (the header: version, provenance), beatscript.ttl,
#                               vocabulary, concepts, genres, structures, conventions, programs, products, lineage
#   generated/beatscript.ttl    regenerated here: beatscript-serve's vocab dump (src/ontology/vocab.rs) through
#                               tools/ontology/beatscript.py, which leaves out what ns/*.ttl writes by hand
#   bitwrap-map.tsv             every bitwrap term and its IRI here (a record, checked by the tests, named in the manifest)
#
# src/ontology/fork.rs does the rest (the four serializations, the closure and its certificate, the pack, the manifest).
# Deterministic: the same sources give the same bytes, and `cargo test` fails when the vendored release is not what they
# build (ontology::tests::fork_integrity) or when the vocabulary and the code disagree
# (ontology::vocab::tests::ontology_matches_beatscript_serve). After a change to ns/, the grammar, the instruments, the
# control registry or either MCP server's tools: run this, commit release/, release.lock and generated/ with it.
# A new release is a new version: bump owl:versionInfo / owl:versionIRI / owl:priorVersion / dct:issued in ns/ontology.ttl
# first.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
cd "$repo"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG:-0} CARGO_PROFILE_TEST_DEBUG=${CARGO_PROFILE_TEST_DEBUG:-0}

ONTOLOGY_VOCAB_OUT="$tmp/sources.json" cargo test -q -p beatscript-serve --bin beatscript-serve vocab_dump
ONTOLOGY_AUTHORED_OUT="$tmp/authored.nt" cargo test -q -p beatscript-serve --bin beatscript-serve authored_write
python3 -I tools/ontology/beatscript.py "$tmp/sources.json" "$here" "$tmp/authored.nt" > "$tmp/beatscript.ttl"
mv "$tmp/beatscript.ttl" "$here/generated/beatscript.ttl"
ONTOLOGY_FORK_OUT="$here/release" cargo test -q -p beatscript-serve --bin beatscript-serve fork_write
"$here/sync.sh" check
