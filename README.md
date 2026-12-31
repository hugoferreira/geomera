# Geomera

**Mermaid for geometry.** Describe a 2D sketch in plain text and Geomera
solves its geometry from constraints such as lengths, angles, and tangencies.
Embed dimensioned sketches in technical documents, generate drawings from
scripts, or give an agent sketch source it can inspect and edit.

![Geomera editor showing sketch source beside a dimensioned, hatched flange with circular holes and a rounded slot](docs/editor-preview.png)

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

The CLI, MCP server, and egui editor share a Rust library and accept the same
sketch source.

- Start the [egui editor](docs/usage.md#desktop-editor) with
  `cargo run --locked --features editor --bin geomera-editor`.
- Export [DXF or CAD sketch JSON](docs/usage.md#export-a-sketch).
- Connect the [stdio MCP server](docs/usage.md#mcp-server) or
  [embed the Rust library](docs/usage.md#rust-library).

## Reference

- [Sketch language](docs/language.md) for entities, constraints, and rendering options.
- [Solver and topology](docs/solver.md) for diagnostics, branches, and supported profiles.
- [Architecture decisions](docs/adr/README.md) and [roadmap](docs/roadmap.md).

## Develop

Install [cargo-nextest](https://nexte.st/docs/installation/) and run the test
suite with `cargo nextest run --locked --all-features`. Use `cargo test
--locked --doc` for documentation tests.

See [Editor performance](docs/editor-performance.md) for profiling workloads and results.
