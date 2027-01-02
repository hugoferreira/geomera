# Geomera on GitHub Pages

## Editorial and design decisions

The opening pairs a readable sketch with the drawing it produces. A width
control gives curious visitors a concrete way to discover what a named
parameter does. The first drawing tutorial uses the published release.
The gallery, browser solver, and language guide identify the development
revision in their page headers and provide routes back to the release guide.

Three directions were considered.

| Direction | Reader experience | Trade-off |
| --- | --- | --- |
| Reference book | A persistent contents tree gets returning readers to syntax quickly. | Gives new readers little sense of what a solved sketch looks like. |
| Gallery first | A page of drawings makes reuse and visual discovery easy. | The relationship between source, constraints, and output is easy to miss. |
| Drawing sheet | A source and drawing pair demonstrates one change, with focused navigation into docs and examples. | The home layout needs careful reflow to keep both panes legible on phones. |

The drawing sheet is the homepage, the gallery is a searchable reuse library,
and the text-first layout serves documentation. Fine rules, paper tones, a
deep teal drawing field, and a single amber accent are shared across layouts.
Figures use Geomera exports. The dark theme gives those exports a controlled
paper surface so their original line and dimension colors stay legible.

Mermaid shows the value of taking an example straight into an editor.
Typst groups its short tutorial separately from the detailed reference.
Penrose makes the gallery an entry point for exploring declarative diagrams.
Geomera adds visible dimensions and branch comparisons to these patterns.

- [Mermaid user guide](https://mermaid.js.org/intro/getting-started.html)
- [Typst tutorial](https://typst.app/docs/tutorial/)
- [Penrose gallery](https://penrose.cs.cmu.edu/examples)

## Architecture

Starlight offers a mature documentation shell and Pagefind search. mdBook
offers a compact book layout and Markdown preprocessors. VitePress and
Eleventy both support static documentation and generated pages. This site
uses a small Python build around CommonMark. It already needs a build step
to call the Rust exporter, read versioned Git files, discover the examples,
and verify links across the generated pages. Keeping those tasks in one
build avoids a second content layer or a framework runtime. Plain browser
modules enhance the generated HTML. The browser solver is a separate Rust
adapter and only loads on the playground.

- [Starlight](https://starlight.astro.build/)
- [mdBook](https://rust-lang.github.io/mdBook/)
- [GitHub Pages workflow documentation](https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages)

## Content ownership

Use the repository language guide, grammar, usage, vocabulary, ADRs, and solver
notes as the canonical references. The site adds teaching sequences, exercises,
navigation, and summaries. Gallery descriptions and alternative text come
from the repository gallery, with a fallback for new sketches. A release
page must name a published tag, use its docs, and validate any release
sketches against that tag's executable. Verify the downloadable release
through GitHub before changing the site's release target. A local Git tag
or a release note in the repository is insufficient evidence of publication.

## Build and preview locally

From the repository root, install Python 3.11 or later, Node 22 or later,
FFmpeg with the MJPEG and libx264 encoders, and Rust with the
`wasm32-unknown-unknown` target. CI uses Rust 1.101.0. On a machine with
multiple Rust installations, ensure Cargo uses the same Rust toolchain as
`rustup target add`.

```sh
python3 -m venv target/site-venv
target/site-venv/bin/python -m pip install -r site/requirements.txt
rustup target add wasm32-unknown-unknown
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release --bin geomera
cargo build --locked --release --manifest-path site/engine/Cargo.toml --target wasm32-unknown-unknown
```

Set `release_cli` to an absolute path to the command-line executable from
the [v0.1.0 download](https://github.com/hugoferreira/geomera/releases/tag/v0.1.0)
or to the executable you built in a separate checkout of that tag. Both
CLI versions build the site so shared snippets always get tested against
their documented edition.

```sh
target/site-venv/bin/python site/build.py --cli target/release/geomera --release-cli "$release_cli" \
  --base / --out target/pages-root
target/site-venv/bin/python -m http.server 8760 --bind 127.0.0.1 --directory target/pages-root
```

Open [the local preview](http://127.0.0.1:8760/). Repeat the build after
changes and reload the page. The build remains under `target/` and
replaces the previous output only after rendering and local link
validation. The default build uses the `/geomera/` prefix for the GitHub
project site. Serve it at that prefix when testing the deployment layout.

```sh
target/site-venv/bin/python site/check.py --cli target/release/geomera --release-cli "$release_cli"
node site/check-wasm.mjs target/wasm32-unknown-unknown/release/geomera_web.wasm target/release/geomera
```

The example build discovers all `examples/*.geom`, checks that each
sketch solves, and renders new SVG previews. Add a row in
`examples/README.md` for the title, explanation, and alternative text.
Update the exercise mapping only when the example benefits from specific
guidance. The card generator reads the editor’s property and constraint
help and reports a mismatch if its expected explicit construct mapping
drifts. The builder checks links, missing assets and anchors. Test examples
from both versions with `check.py` and compare the WebAssembly renderer
and solver with the native CLI using `check-wasm.mjs`.

The Python and Rust dependency versions are fixed in `requirements.txt`
and the two Cargo lockfiles. The generated tree is rebuilt from source and
is never committed. Geometric SVGs are generated by the current build's
engine. Media encoding can vary with FFmpeg version.

## Publishing after review

The Pages workflow always builds and verifies pull requests and pushes to
`main`. Publishing uses GitHub’s Pages artifact and deploy actions and
requires all of the following repository settings.

1. Choose **GitHub Actions** as the source in **Settings → Pages**.
2. Restrict the `github-pages` environment to `main`, and add reviewers
   if they are available for this repository.
3. After the site is approved for publication, set the repository Actions
   variable `GEOMERA_PAGES_ENABLED` to `true`.
4. Push an approved change to `main`, or dispatch **Geomera Pages** on
   `main` with **Publish the verified build** selected.

The expected public URL is [hugoferreira.github.io/geomera](https://hugoferreira.github.io/geomera/).
