# Sketch library

This directory owns the sketch language, typed IR, constraint graph, solver,
topology, and SVG and DXF rendering.

- Resolve names and validate entity kinds in the parser before constructing
  the constraint graph.
- Check hard constraint feasibility before publishing geometry. Report
  search failures separately from proven contradictions.
- Keep topology and geometry in a y-up plane. Apply display transformations
  in renderers and publish topology independently of render options.
- Check [solver semantics](../docs/solver.md) and run `cargo test --test sketch`.
