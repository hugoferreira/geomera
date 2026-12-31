# Geomera

**Mermaid for geometry.** Geomera quickly turns plain-text constraints into
dimensioned 2D drawings. Specify lengths, angles, and tangencies, then use
the solved sketch in technical documents, generate drawings from scripts,
or give an agent sketch source it can inspect and edit.

**Rich WYSIWYG editor.** See your drawing update as you type, drag movable
points on the canvas, and click driving dimensions to edit their values.
Copy the drawing you see as SVG or DXF.

**Fast incremental solving.** In a macOS benchmark, parsing and updating 300
hole-diameter edits took 3.8 ms total, about 48× faster than solving each edit
from scratch. [Benchmark details](docs/editor-performance.md#independent-circle-size-edits)

![Dragging a point on a slotted flange in Geomera updates the curved outline, hatching, dimensions, and sketch source](docs/slotted-flange-drag.gif)

The slotted flange drag is shown at recorded speed.
[Canvas close-up](docs/slotted-flange-drag-detail.gif) ·
[Flange screenshot](docs/editor-preview.png)

[Slotted flange source](examples/slotted-flange.geom) ·
[Sketch gallery](examples/README.md) ·
[Language reference](docs/language.md)

## Render a sketch

With Rust 1.95 or later, run this command from the repository root.

```sh
cargo run --locked -- export examples/bracket.geom --format svg > bracket.svg
```

Open `bracket.svg` to see an 80 × 40 mm rectangle with a centered Ø10 mm hole.
Four constraints in the [bracket source](examples/bracket.geom) set the
width, height, hole center, and diameter.

```text
length AB = 80
length BC = 40
H.center = midpoint(A, C)
H.diameter = 10
```

Change a dimension in the source and rerun the export to see the updated
drawing. Run `cargo run --locked -- solve examples/bracket.geom` to inspect
the solved sketch.

## Edit and integrate

The CLI, MCP server, and desktop editor share a Rust library and accept the same
sketch source.

- Start the [desktop editor](docs/usage.md#desktop-editor) with
  `cargo run --locked --features editor --bin geomera-editor`.
- Export [DXF or CAD sketch JSON](docs/usage.md#export-a-sketch).
- Connect the [stdio MCP server](docs/usage.md#mcp-server) or
  [embed the Rust library](docs/usage.md#rust-library).

### Drag a spline control point

Drag control point **B** to reshape the rational quarter circle. The curve
and the ends of the hatch strokes follow the drag in the zoomed-in, 60 fps GIF.
[Spline source](examples/rational-quarter-circle.geom) ·
[Editor screenshot](docs/editor-spline-preview.png)

![Zoomed-in Geomera canvas showing the rational spline and its hatching update as control point B moves](docs/hatched-spline-drag.gif)

## Reference

- [Sketch language](docs/language.md) for entities, constraints, and rendering options.
- [Solver and topology](docs/solver.md) for diagnostics, branches, and supported profiles.
- [Architecture decisions](docs/adr/README.md) and [roadmap](docs/roadmap.md).

## Develop

Install [cargo-nextest](https://nexte.st/docs/installation/) and run the test
suite with `cargo nextest run --locked --all-features`. Use `cargo test
--locked --doc` for documentation tests.

See [Editor performance](docs/editor-performance.md) for profiling workloads and results.
