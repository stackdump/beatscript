# The BeatScript ontology

What `/ontology/` on beatscript.app serves (`src/ontology.rs`): the vocabulary behind BeatScript as Turtle,
JSON-LD, N-Triples and RDF/XML, a read-only SPARQL endpoint and an MCP server, CC0.

It is the **BeatScript ontology**, version 0.5.0 (`owl:versionIRI https://beatscript.app/ontology/0.5.0`), and the
**one home of every music term**: Matt's decision (2026-12-09) that beatscript.app is the only music ontology. Its
namespace is `https://beatscript.app/ontology/ns#`. 0.2.0 was the release of BeatScript 2, the language's second
version; 0.3.0 added bitwrap's genre conventions module; 0.4.0 has every genre the seeded generator knows; 0.5.0 is the
move: the ontology is no longer a fork built from vendored bitwrap files but written here, module by module, and it
carries every term the bitwrap ontology had through 0.7.1 (its lineage module, its products, the example-CID fixes),
the lineage terms layered on the pflow ontology's lineage core. It began as a fork of the **bitwrap ontology 0.2.0**
(ontology.bitwrap.io, CC0); `bitwrap-map.tsv` maps every bitwrap IRI to its IRI here, and nothing here is fetched from
bitwrap, at build or at serve time.

## What is in a release

A release is built from its sources, and only from them:

| Source | What |
|---|---|
| `ns/ontology.ttl` | the `owl:Ontology` header: title, version, version IRI, prior version, issued, creator, licence, `prov:wasDerivedFrom` the bitwrap 0.2.0 release it was forked from |
| `ns/beatscript.ttl` | the terms BeatScript added by hand: the language's versions and programs, pairing, drafts and marks, the DJ tier, and an aesthetics module (terms from the philosophy of digital art such as notation, allographic work, display and interactive work, each defined in the ontology's own words with `dct:source` naming the work the idea comes from, and linked to the BeatScript term it describes by `skos:closeMatch` / `skos:relatedMatch`) |
| `ns/vocabulary.ttl` | the classes and properties (`ns:Genre`, `ns:bpm` ...) |
| `ns/concepts.ttl` | the engine and music concepts (`concept:bjorklund`, the pattern transforms ...) |
| `ns/genres.ttl` | genres, families, scales, grooves, instruments, roles, rhythms, progressions, drum variants |
| `ns/structures.ttl` | song structures, sections and their slots |
| `ns/conventions.ttl` | the genre conventions (tempo ranges, usual kits and voices, section lengths). `beatscript_serve::genres` (check's style advice, `genre_template`) reads them from the release |
| `ns/programs.ttl` | the example programs and their CIDs (bitwrap 0.7.1's corrections: hand-dubstep-140's CID is its text's; dark-techno-122 and trance-138-story have none, their texts were never found) |
| `ns/products.ttl` | the products: BeatScript's site, language, MCP servers, SDK, apps, and the libraries and builds they are made of |
| `ns/lineage.ttl` | lineage: how a track grew from others (roots, forks, takes, splits, cuts, grafts), the verdicts and the licence states (cc0, licensed, nfd, unknown). Its classes and properties are `rdfs:subClassOf` / `rdfs:subPropertyOf` the [pflow ontology](https://ontology.pflow.xyz/)'s lineage core, its verdicts and licence states `skos:exactMatch` pflow's |
| `generated/beatscript.ttl` | the BeatScript vocabulary, generated from beatscript-serve's own code: every production and keyword of `crates/djlive/grammar.ebnf`, the voices, kits, families and palettes (`beatscript_api::instruments_json()`) and each family word's generic sound (djrust `wave::synth::tonal_voice`), the control registry's nouns and verbs, djlive's generators, transforms and evolve and mutation operators, both MCP servers' tools, and the seeded generator's genres `ns/genres.ttl` does not have (`vocab::generator_genres`, from djrust's genre tables). A term already written by hand in `ns/` keeps its hand-written label and definition: the generator adds facts only |

`src/ontology/fork.rs` assembles them (`fork::MODULES`, in that order):

- **Provenance.** Each term that came from bitwrap keeps exactly one `prov:wasDerivedFrom` to the bitwrap IRI it came
  from, and the ontology is `prov:wasDerivedFrom <https://ontology.bitwrap.io/release/bitwrap-ontology-0.2.0.tar>`.
  These are the only bitwrap IRIs in the release (`ontology::tests::fork_integrity`). The manifest's `derived_from`
  names the release it was forked from (with its pack digest), the bitwrap commit it carried through (0.7.1) and the
  sha256 of `bitwrap-map.tsv`.
- **`bitwrap-map.tsv`.** Every term of the bitwrap ontology at 0.7.1 and its IRI here (identical, renamed, merged or
  dropped), and the BeatScript ontology's own terms beside them. `ontology::tests::bitwrap_map_is_whole` holds the
  release to it: every bitwrap 0.2.0 term has a row, every row names a term of this release, and every derivation link
  names the bitwrap term mapped to its subject. The ontology MCP's `describe_term` takes an old bitwrap IRI and answers
  for its term here, and the bitwrap ontology's retirement release (`owl:deprecated`, `dct:isReplacedBy`,
  `owl:equivalentClass` / `owl:equivalentProperty`) and its redirects are made from it.
- **Serializations.** `ns.nt` (sorted), `ns.ttl`, `ns.jsonld`, `ns.rdf`: one graph, the asserted ontology.
- **The certificate and the pack.** The closure under the RDFS and OWL 2 RL schema rules (the `owl-rl` profile of
  open-ontologies, the engine bitwrap releases with) with one derivation step per inferred triple, in
  open-ontologies' `oo-cert/1` format (`cert/asserted.tsv`, `asserted.sha256`, `derivations.tsv`, `scope.tsv`), and
  `pack.json`: the materialized graph and the certificate, bound by open-ontologies' `oo-pack-content/1` digest. Run
  on bitwrap 0.2.0 itself (`history/`), the same closure gives exactly that release's pack graph, its certificate
  replays here, and the digest is its `content_sha256` (`fork::tests::upstream_pack_reproduced`).
- **`manifest.json`.** Name, version, version IRI, what it was derived from, the sha256 of every source, the pack's
  digest and size, the licence, and the sha256 of every file.

The build is deterministic: the same sources give the same bytes. `history/` (pinned by `history.lock`) keeps the
bitwrap 0.2.0 release and conventions module the ontology was forked from, as test fixtures only: no release reads it.

## Regenerating

Run `scripts/regenerate.sh` instead of the manual steps below (the MCP `tools-list.json` fixture, `build.sh`, `fixtures.py`
against a local server, `tools/ontology/refresh.py`). It runs them in order on a free port with a temporary data dir,
is idempotent (a second run changes nothing, the snapshot keeps the `fetched` date it has) and changes only the generated
paths listed at the top of the script. `scripts/regenerate.sh --check` regenerates, prints the paths that differ from what
is committed, exits 1 if there are any and puts the tree back. The merge queue runs the script after a rebase, so two
pull requests that both change the vocabulary no longer conflict on `generated/`, `release/`, `release.lock`, `fixtures/`
and `tools-list.json`: whatever the rebase made of them, the script rebuilds them from the rebased tree.

To bring main into a branch: `scripts/merge-main.sh` (it keeps the generated files out of the text merge, then runs the
script above). Before a push: `scripts/check-fast.sh`, the same checks for stale files and tables as CI's first job;
`scripts/check-fast.sh --files` takes a second and needs no compiler.

## Changing it

```
scripts/regenerate.sh                          # everything generated, in order: use this, and the lines below only to see what it runs
crates/beatscript-serve/ontology/build.sh      # dump beatscript-serve's vocabulary, regenerate generated/, build release/, lock, check
crates/beatscript-serve/ontology/sync.sh check # every file against release.lock, manifest.json and history.lock (offline)
```

- A change to the grammar, the instruments, the control registry, the language's versions (`djlive::version`, listed in
  `vocab::VERSIONS`), either MCP server's tools or the generator's genre tables (a djrust bump that adds a genre or moves
  a genre's tempo, scale, rhythm or progressions) changes the vocabulary: run `build.sh`, then `tools/ontology/refresh.py`
  (the header snapshot `#! genre:` reads), and commit `generated/`, `release/`, `release.lock` and the snapshot with the
  change. `ontology::vocab::tests::ontology_matches_beatscript_serve` fails until you do. A genre `ns/genres.ttl` already
  has is not regenerated: if the generator moves one of its values, the test names it, and the fix is a decision, not a
  rebuild.
- A change to the ontology's terms goes in the module of `ns/` that holds them, then `build.sh`. A new term that has an
  IRI at bitwrap too needs a row in `bitwrap-map.tsv`. A release that changes what the ontology says is a new version:
  bump `owl:versionInfo`, `owl:versionIRI`, `owl:priorVersion` and `dct:issued` in `ns/ontology.ttl` first, and the
  version `ontology::tests` expects. Only the current release is served: the version
  IRI of an earlier one names it, and its bytes are in git.
- A program's upgrade to a later language version is a second program, never a second CID of the first:
  `ns:programCid` is functional, so the upgrade is its own individual with its own `ns:programCid` and
  `ns:inLanguageVersion`, `prov:wasRevisionOf` the original (`ontology::tests::functional_properties_have_one_value`
  refuses two values of a functional property).
- `fixtures.py` records the ontology MCP's answers from a running beatscript-serve into `fixtures/mcp-<version>.json`
  (`ontology::tests::mcp_tools_match_fixtures` replays them), so a changed answer is a change made on purpose.

`cargo test -p beatscript-serve --bin beatscript-serve ontology` checks the rest (`ontology::tests::fork_integrity`): the served files
are the vendored ones, the vendored ones are what the sources build, the lock and manifest hashes match, the version and
its provenance, every IRI is in the ontology's namespace except the declared derivation links, the serializations are
one graph, the certificate replays to the pack's graph, and the vocabulary has no drift; `bitwrap_map_is_whole` holds
the release to the map, and `lineage_terms_are_in_the_release` checks that every term the tree documents
(`/p/<cid>/tree.jsonld`) write is defined and stands on pflow's lineage core.

## Nothing reads bitwrap

BeatScript data lives on beatscript.app only (2026-11-22). Programs link to this ontology: a `#! genre:` / `#! tags:` line
resolves against `crates/djhost/data/beatscript-ontology.json` (the music terms of this release, refreshed offline by
`tools/ontology/refresh.py`), and is written with this ontology's IRIs; an IRI under `https://ontology.bitwrap.io/`, which
programs wrote before, is read as the same path here (`djlive::linked::rehome`). The program JSON-LD's `bw:` prefix is
`https://beatscript.app/ontology/ns#` (the BeatScript context), `beatscript_serve::genres` reads this release (bitwrap's
conventions are `ns/conventions.ttl`), and `ontology::tests::genres_read_as_bitwrap` shows they answer exactly what
they answered from bitwrap's files (`history/`), in this ontology's IRIs. Header lines are not in a program's CID, so no
CID moved. The only bitwrap IRIs left are the `prov:wasDerivedFrom` links in this ontology's own files, the old IRIs
`djlive::linked::rehome` reads, and the v1 JSON-LD context, which is content-addressed and stays as it was written
(`deploy/bitwrap-allowlist.tsv`).

## Serving

`/ontology/` is the docs page. `/ontology/ns` and the version IRI are content-negotiated (Turtle, JSON-LD, N-Triples,
RDF/XML; a browser gets the page). A term's IRI (`/ontology/genre/techno`) answers with what the release says of it as
Turtle, JSON-LD, N-Triples or an HTML page, by `Accept` or `?format=ttl|jsonld|nt|html`; a kind's IRI with a trailing
slash (`/ontology/genre/`) lists its terms the same ways. `/ontology/sparql` and `/ontology/mcp` (the ontology's MCP
server, its own endpoint beside the BeatScript MCP at `/mcp`) run over the materialized graph.
