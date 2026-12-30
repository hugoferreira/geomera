# Geomera

Geomera turns compact, text-defined constraints into 2D geometry. Use it to put
dimensioned sketches in technical documents, generate drawings from scripts, or
give an agent a sketch it can inspect and edit. The Rust library solves the same
source for the CLI, MCP server, and egui editor.

## Render a sketch

With Rust 1.95 or later, run these commands from this directory.

```sh
cargo run --locked -- solve examples/bracket.geom
cargo run --locked -- export examples/bracket.geom --format svg > bracket.svg
```

Open `bracket.svg` to see an 80 × 40 mm rectangle with a centered Ø10 mm hole.
The [bracket source](examples/bracket.geom) anchors one point at the origin
and describes the rest through constraints. Browse the
[sketch gallery](examples/README.md) for arcs, hatching, dimension placement,
and alternate solution branches.

## Edit and integrate

- Start the [egui editor](docs/usage.md#desktop-editor) with
  `cargo run --locked --features editor --bin geomera-editor`.
- Export [DXF or CAD sketch JSON](docs/usage.md#export-a-sketch).
- Connect the [stdio MCP server](docs/usage.md#mcp-server) or
  [embed the Rust library](docs/usage.md#rust-library).

![Geomera editor showing highlighted sketch source beside a hatched flange with circular holes, a rounded slot, dimensions, and constraint markers](docs/editor-preview.png)

Open the [slotted flange](examples/slotted-flange.geom) in the editor to explore the drawing shown above.

## Reference

- [Sketch language](docs/language.md) for entities, constraints, and rendering options.
- [Solver and topology](docs/solver.md) for diagnostics, branches, and supported profiles.
- [Architecture decisions](docs/adr/README.md) and [roadmap](docs/roadmap.md).

## Develop

Install [cargo-nextest](https://nexte.st/docs/installation/) and run the test
suite with `cargo nextest run --locked --all-features`. Use `cargo test
--locked --doc` for documentation tests.

See [Editor performance](docs/editor-performance.md) for profiling workloads and results.
