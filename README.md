# Geomera

**Mermaid for geometry.** Describe a sketch in plain text with lengths, angles,
and tangencies. Geomera solves the geometry and turns it into a dimensioned 2D
drawing you can put in a document, generate from a script, or give an agent to edit.

[Download for macOS (Apple silicon)](https://github.com/hugoferreira/geomera/releases/latest) ·
[What's new in 0.3](docs/releases/v0.3.0.md)

## Edit a sketch on the canvas

In the WYSIWYG editor, drag a point to reshape the slotted flange or click a
driving dimension to change its value. The drawing and sketch source stay in
sync, and fast incremental solving updates the preview as you work.
[Editor benchmarks](docs/editor-performance.md)

While editing source, press Ctrl+Space for suggestions that match the current
operand. Hover over a declaration keyword, constraint, or property to see
an example. [Desktop editor guide](docs/usage.md#desktop-editor)

![Dragging a point on a slotted flange updates its curved outline, hatching, dimensions, and sketch source](docs/slotted-flange-drag.gif)

[Flange source](examples/slotted-flange.geom) ·
[Canvas close-up](docs/slotted-flange-drag-detail.gif) ·
[Editor screenshot](docs/editor-preview.png)

Try it with Rust 1.95 or later. From the repository root, open the flange in
the desktop editor.

```sh
cargo run --locked --features editor --bin geomera-editor -- examples/slotted-flange.geom
```

On macOS, build and open the app bundle with the Finder and Dock icon.

```sh
open "$(./scripts/bundle-macos.sh)"
```

Drag control point **B** in the rational quarter circle to reshape the spline.
Hatching follows the profile boundary as you drag.
[Spline source](examples/rational-quarter-circle.geom) ·
[Editor screenshot](docs/editor-spline-preview.png)

![The spline and its hatching update as control point B moves](docs/hatched-spline-drag.gif)

## Put a drawing in your docs

Export a bracket as SVG and open it to see an 80 × 40 mm rectangle with a
centered Ø10 mm hole.

```sh
cargo run --locked -- export examples/bracket.geom --format svg > bracket.svg
```

Change `H.diameter = 10` in the bracket source and run the export again to
resize the hole. You can also copy SVG or DXF directly from the editor.
[Bracket source](examples/bracket.geom) · [Sketch gallery](examples/README.md)

## Use sketches in scripts, agents, and apps

- **Automate drawings.** Pipe sketch source into the CLI, inspect the solve as
  JSON, or export SVG, DXF, or CAD sketch JSON.
  [CLI guide](docs/usage.md)
- **Give an agent a sketch to work with.** Connect the MCP server so an agent
  can validate, solve, and export sketch source.
  [MCP setup](docs/usage.md#mcp-server)
- **Embed Geomera.** Use the Rust library to parse and solve sketches in your
  own app. [Rust library guide](docs/usage.md#rust-library)

The [parametric plate](examples/parametric-plate.geom) uses one width to
set coordinates, bore diameter, grid pitch, and drawing spacing.

## Explore the project

[Sketch language](docs/language.md) ·
[Upgrade sketch syntax](docs/language-migration.md) ·
[Solver and topology](docs/solver.md) ·
[Architecture decisions](docs/adr/README.md) ·
[Roadmap](docs/roadmap.md) ·
[Apache-2.0 license](LICENSE)

Run the full test suite with `cargo nextest run --locked --all-features` and
documentation tests with `cargo test --locked --doc`.
[Install cargo-nextest](https://nexte.st/docs/installation/)
