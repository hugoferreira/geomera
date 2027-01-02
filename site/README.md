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
