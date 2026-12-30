# 0013 Grid constraints and editor snapping

## Status

Proposed.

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

Use one optional declaration for an axis-aligned square lattice anchored
at `origin`. The spacing is positive, finite, and expressed in sketch units.
Opt individual point references in with a hard constraint. Proposed syntax:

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

`grid 5` defines positions `(5i, 5j)` for integer indices `i` and `j`.
`snap` requires each named position to belong to that lattice in every
published solution branch. It resolves point references just as other
constraints do. A line or arc endpoint can be referenced by its named
point or endpoint property. The grid declaration by itself adds no
constraints. Unlisted positions, radii, lengths, and angles keep their
ordinary semantics. Report a missing grid declaration, duplicate declaration,
invalid spacing, or invalid operand at its source location. Resolve the
declaration and references independently of source order within the
applicable sketch structure.

Treat lattice indices as discrete variables. The solver can try candidate
indices within its search budget and solve the remaining continuous geometry
with those positions fixed. Check lattice membership and the ordinary hard
constraints together on every published candidate. Rounding a continuous
solution can violate a length, incidence, or tangency constraint. Use a
lattice tolerance bounded relative to spacing and reject placements whose
coordinates cannot distinguish adjacent sites. Report
`inconsistent` when a contradiction is proven, such as a hard position
target off the lattice. Use `unresolved` when the search exhausts its budget
without proof. Rank feasible candidates using the existing preference rules.
Interpret continuous degrees of freedom within a fixed lattice assignment.
Other feasible index assignments can produce distinct solution branches.
[Solver diagnostics](../solver.md#diagnostics)

The library owns these semantics for the editor, CLI, MCP, and exports. A
spacing edit invalidates the solve components with grid constraints. The fixed
origin and shared spacing do not couple those components to one another.
[Incremental solving](0012-incremental-solving.md)

### Snap while dragging in the editor

Add an off-by-default **Snap while dragging** toggle to the existing **Grid**
menu, available for sketches with or without a grid declaration. Draw the
declared lattice when present, retaining the current adaptive grid for other
sketches. For snapping, use the declared spacing or capture the adaptive
spacing at gesture start. Keep the origin and spacing fixed throughout that
gesture, including while zooming or panning. Grid visibility and opacity
affect drawing only. If dense lattice marks are thinned for display, retain
the snapping spacing and show it with the control.

Quantize the requested drag position in sketch coordinates before generating
the existing numeric edits. Use a deterministic rule at ties and retain enough
precision in inserted numbers to represent the chosen site. Edit only the axes
the author can already drag. Keep the constraint mode and existing undo,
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
inferred position onto the lattice. A square grid with a fixed origin keeps
the first syntax compact. Nonuniform spacing, translation, and rotation can
be evaluated separately if sketches need them.

The editor toggle is usable independently of discrete solving. Implement it
against the current drag path while developing the language constraint and
measuring discrete search separately.

## Verification

- For source constraints, test negative indices, fractional spacing, omitted
  or duplicate grids, forward references, and a free point alongside a
  constrained point. Verify lattice membership and all hard residuals for
  every published branch. Cover a feasible combination of a lattice and
  geometric constraints, a proven off-grid fixed position, and budget
  exhaustion.
- For editor snapping, test declared spacing and the fallback without a
  source grid, grid display off, zoom during a drag, fractional spacing,
  a single editable axis, and preserved soft targets. Verify that repeated
  motion within one snap cell queues no new solve. Verify exact source
  changes, one-step undo, and Escape. Confirm source lattice constraints
  still apply when the toggle is off.
