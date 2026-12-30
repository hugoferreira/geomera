# 0013 Grid constraints and editor snapping

## Status

Accepted and implemented for source grid declarations, editor dragging, and bounded
hard grid constraints on square, triangular, and hexagonal grids.

## Context

The editor draws an origin-aligned grid whose visible spacing changes with
zoom. Lines, points, and off control its display. Point dragging edits an
existing numeric position target in sketch coordinates. These two features
serve different purposes from a grid constraint that every solution must
satisfy.
[Canvas](../../src/bin/geomera-editor/canvas.rs) ·
[Linked source and canvas editing](0007-linked-source-and-canvas-editing.md#direct-edits)

## Decision

### Grid constraints in sketch source

Use one optional grid declaration anchored at `origin`. The spacing is the
nearest-neighbor distance in sketch units and must be positive and finite.
Opt individual point references in with a hard constraint:

```geomera
sketch bracket
    units mm
    grid 5
    point A, B
    circle Hole
    constrain
        A = origin
        horizontal A B
        snap B, Hole.center
```

| Declaration | Snap sites | Drawn lines |
| --- | --- | --- |
| `grid 5` | Vertices of the axis-aligned square lattice. | Square edges. |
| `grid 5 triangular` | Vertices of an equilateral triangular lattice with horizontal rows. | Triangle edges. |
| `grid 5 hexagonal` | Vertices of a regular hexagonal tiling with a horizontal edge from the origin. | Hexagon edges. |

With spacing `s`, the square basis is `(s, 0)`, `(0, s)`, and the
triangular basis is `(s, 0)`, `(s/2, √3 s/2)`. The hexagonal grid uses
the translation basis `(3s/2, √3 s/2)`, `(3s/2, −√3 s/2)` with two
vertex offsets `(0, 0)` and `(s, 0)`. A site is an integer combination
of the basis vectors plus its offset. Hexagon centers themselves form
a triangular lattice, so the hexagonal option uses the corners to offer
a distinct set of snap sites.

`snap` requires each named position to belong to that grid in every
published solution branch. It resolves point references just as other
constraints do. A line or arc endpoint can be referenced by its named
point or endpoint property. The grid declaration by itself adds no
constraints. Unlisted positions, radii, lengths, and angles keep their
ordinary semantics. Report a missing grid declaration, duplicate declaration,
invalid spacing, or invalid operand at its source location. Resolve the
declaration and references independently of source order within the
applicable sketch structure.

Treat the site indices, including the hexagonal offset, as discrete variables.
The solver can try candidate sites within its search budget and solve the
remaining continuous geometry with those positions fixed. Check grid
membership and the ordinary hard constraints together on every published
candidate. Rounding a continuous solution can violate a length, incidence,
or tangency constraint. Use a
lattice tolerance bounded relative to spacing and reject placements whose
coordinates cannot distinguish adjacent sites. Report
`inconsistent` when a contradiction is proven, such as a hard position
target off the lattice. Use `unresolved` when the search exhausts its budget
without proof. Rank feasible candidates using the existing preference rules.
Interpret continuous degrees of freedom within a fixed lattice assignment.
Other feasible index assignments can produce distinct solution branches.
[Solver diagnostics](../solver.md#diagnostics)

The solver generates nearby joint site assignments from a continuous
relaxation. For each attempted assignment it holds the chosen sites fixed
while refining the remaining parameters. The search is bounded and uses a
dedicated diagnostic when it cannot find a feasible assignment.

The library owns these semantics for the editor, CLI, MCP, and exports. A
spacing or shape edit invalidates the solve components with grid constraints.
The fixed origin and shared grid definition do not couple those components
to one another.
[Incremental solving](0012-incremental-solving.md)

### Snap while dragging in the editor

Add an off-by-default **Snap while dragging** toggle to the existing **Grid**
menu, available for sketches with or without a grid declaration. Draw the
declared grid when present. For other sketches, default to the current
adaptive square grid and allow triangular or hexagonal grids in the menu.
For snapping, use the declared shape and spacing or capture the editor's
shape and adaptive spacing at gesture start. Keep them fixed throughout that
gesture, including while zooming or panning. Grid visibility and opacity
affect drawing only. If dense lattice marks are thinned for display, retain
the snapping spacing and show it with the control.

Choose the nearest eligible site by Euclidean distance in sketch coordinates
before generating numeric edits. Share site generation and membership checks
between the library, editor, and grid renderer. For oblique grids, rounding
the basis coordinates independently can miss the nearest site. Consider both
hexagonal offsets and break ties deterministically. Retain enough precision in
inserted numbers to represent the chosen site within the grid tolerance.
For a single editable axis, consider sites on the line fixed by the other
coordinate. If that line has no sites, keep the drag target unchanged and
indicate why. Keep the constraint mode and existing undo,
cancel, and revision behavior. Pointer motion that stays in the same snap
cell should reuse the same draft. A soft position target can still yield a
solved point away from the requested coordinate. Show the snapped request
and the actual solved position through the existing drag feedback.

The toggle is editor state. A completed gesture writes the changed numbers
through the normal source edit path. It adds no `grid` or `snap` statements.
With the toggle off, a source `snap` constraint still applies. A drag of a
hard target off the lattice uses the existing infeasible edit diagnostics
and last-solved preview behavior.

## Consequences

A sketch can define a reproducible grid for selected positions while letting
other geometry move continuously. The explicit list avoids forcing every
inferred position onto the grid. The square default keeps common declarations
compact. Nonuniform spacing, translation, and rotation can be evaluated
separately if sketches need them.

The editor toggle is usable independently of discrete solving. Incremental
invalidation for constrained grids is tracked in
[ADR 0012](0012-incremental-solving.md).

## Verification

The [lattice solver tests](../../tests/grid_constraints.rs) exercise
published branches, off-grid fixed positions, and bounded search failure.
The [editor workspace tests](../../src/bin/geomera-editor/canvas.rs) drive
pointer and keyboard input through the drag path. They cover all three
shapes with the grid hidden, reuse within a snap cell, zoom during a drag,
undo and Escape, fixed axes with and without reachable sites, and hard
source snapping with editor snapping off.

- For source constraints, test negative indices, fractional spacing, omitted
  or duplicate grids, forward references, and a free point alongside a
  constrained point. Verify lattice membership and all hard residuals for
  every published branch. Cover a feasible combination of a lattice and
  geometric constraints, a proven off-grid fixed position, and budget
  exhaustion.
- For editor snapping, test declared spacing and the fallback without a
  source grid, grid display off, zoom during a drag, fractional spacing,
  a single editable axis with and without reachable sites, and preserved
  soft targets. Verify that repeated
  motion within one snap cell queues no new solve. Verify exact source
  changes, one-step undo, and Escape. Confirm source lattice constraints
  still apply when the toggle is off.
- For triangular and hexagonal grids, check spacing and edge orientation,
  Euclidean nearest-site selection near ties, both hexagonal offsets, and
  rejection of hexagon centers. Verify that line intersections and point
  marks correspond to the same sites used by the solver and editor.
