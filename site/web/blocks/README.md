# site/web/blocks

The Blocks view's workspace package, which `js/blocks.js` loads.

- `pkg/`: the `beatscript_blocks` wasm-bindgen package (`--target web`), built from `crates/beatscript-blocks`
  (branch `feat/blocks-core`, docs/blocks.md) and deployed with the page like `site/web/wasm/`. It is never committed.
- `stub/beatscript_blocks.js`: a JS stand-in with the same surface and only the logic the host's tests need. The page
  uses it when `pkg/` is not built, or always with `?blocks=stub`. It goes away once `pkg/` is built in CI and deploy.

What the host relies on in that surface is in docs/blocks-requests.md.
