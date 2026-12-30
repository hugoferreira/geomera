# Roadmap

1. Build a reproducible sketch corpus before changing solver backends. Include
   singular configurations, inequalities, repeated constraints, and known
   branch counts. Use it to measure accuracy, diagnostics, and latency.
2. Evaluate a general-purpose or CAD-specific solver against that corpus.
   Scope conics, splines, and specialized relations against real sketches.
   See the remaining constraint scope in
   [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md).
3. Validate a first CAD adapter by importing the bracket, editing a dimension
   in the destination application, and checking its behavior after re-solving.
4. Explore Markdown embedding using the same source and SVG output. See
   [ADR 0007](adr/0007-linked-source-and-canvas-editing.md) for linked
   selection and direct geometry editing in the desktop editor, and
   [ADR 0010](adr/0010-graphical-dimensions.md) for graphical dimensions.
5. Use a manually authored section with
   [section hatching](adr/0011-section-hatching.md) to exercise
   [mechanical dimension notation](adr/0010-graphical-dimensions.md#mechanical-section-notation)
   before adding [coordinated views](adr/0003-profile-topology-and-cad-exchange.md#drawing-views-and-drafting-strokes).
6. Apply [ADR 0012](adr/0012-incremental-solving.md) in stages. First reuse
   numeric results across metadata edits, then handle isolated driving
   dimensions and solve components. Measure each stage against full
   recomputation on the sketch corpus.
7. Add drag snapping to the editor and evaluate discrete lattice search
   independently. See [ADR 0013](adr/0013-grid-constraints-and-editor-snapping.md)
   for the sketch language and editor behavior.

See [ADR 0002](adr/0002-sampled-constraint-solver.md) for the current solver
boundary and backend alternatives, and [ADR 0003](adr/0003-profile-topology-and-cad-exchange.md)
for the current topology and exchange formats.
