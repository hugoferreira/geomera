# Roadmap

## Current sequence

1. Close [ADR 0013](adr/0013-grid-constraints-and-editor-snapping.md)
   with solver and editor verification for square, triangular, and hexagonal
   grids. This milestone is complete.
2. Prioritize [ADR 0012](adr/0012-incremental-solving.md). Preview solves
   preserve independent grid sites, search affected components, reuse
   profiles and hatching, and cache component rank and mobility.
3. Continue [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md) with
   [advanced curve entities](adr/0006-planar-sketch-constraint-coverage.md#acceptance-fixtures-for-advanced-curves).
   Bounds, disabled rows, direct position locks, named reference measurements,
   arc order, and straight-interface refraction are implemented.
4. Extend workspace layout and interaction tests from the completion popup to
   other controls under [ADR 0009](adr/0009-reuse-egui-widgets-and-techniques.md).

Coordinated drawing views and the CAD adapter from
[ADR 0003](adr/0003-profile-topology-and-cad-exchange.md), and taper
measurement from [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md)
and [ADR 0010](adr/0010-graphical-dimensions.md), are deferred.

## Longer-term work

1. Build a reproducible sketch corpus before changing solver backends. Include
   singular configurations, inequalities, repeated constraints, and known
   branch counts. Use it to measure accuracy, diagnostics, and latency.
2. Evaluate a general-purpose or CAD-specific solver against that corpus.
   Use the advanced curve cases in [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md#acceptance-fixtures-for-advanced-curves)
   to check conditioning, branch coverage, and profile validity.
3. Explore Markdown embedding using the same source and SVG output. See
   [ADR 0007](adr/0007-linked-source-and-canvas-editing.md) for linked
   selection and direct geometry editing in the desktop editor, and
   [ADR 0010](adr/0010-graphical-dimensions.md) for graphical dimensions.
4. Use a manually authored section with
   [section hatching](adr/0011-section-hatching.md) to exercise the remaining
   [mechanical dimension notation](adr/0010-graphical-dimensions.md#mechanical-section-notation).

See [ADR 0002](adr/0002-sampled-constraint-solver.md) for the current solver
boundary and backend alternatives, and [ADR 0003](adr/0003-profile-topology-and-cad-exchange.md)
for the current topology and exchange formats.
