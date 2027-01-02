# Migrate sketch syntax

## Constant expressions and point initializers

These forms extend the language. Existing sketches need no rewrite for
this change. Keep literal coordinates when you want to drag-edit them.
To move a hard placement into a declaration, remove the corresponding
constraint row. Keep soft or disabled placements in `constrain`.

| Earlier form | Extended form |
| --- | --- |
| `grid 5 triangular` | `grid pitch / 2 triangular` |
| `P = (width, depth)` | `P = (width / 2, depth + 2 mm)` |
| `H = (10, 20) radius bore` | `H = (width / 2, 20 mm) radius bore / 2` |
| `degree 2 weights 1, w, 1` | `degree order - 1 weights 1, (w + 1) / 2, 1` |
| `Edge.length = factor * Guide.length` | `Edge.length = (count - 1) * Guide.length` |
| `dimension Edge.length below 12` | `dimension Edge.length below margin + 2 mm` |
| `hatch Base angle 45 spacing 2` | `hatch Base angle 45 deg spacing pitch / 2` |
| `point M` and `M = midpoint(A, B)` in `constrain` | `point M = midpoint(A, B)` |

An expression can change units or constraints if it evaluates to a
different value. Compare solve reports and exports when refactoring old
sketches. Moving a relation can change source lines and the order in which
the solver encounters constraints. Use the earlier source form when
sharing with a version predating these extensions.

## Migrate measurement syntax

Update measurement expressions in constraints, their targets, reference
declarations, and dimension annotations. Use the same rewrite after
`prefer` or `disabled`. Keep the comparison operator, arguments, signs,
targets, and placement suffixes.

| Previous spelling | Current spelling | Reason |
| --- | --- | --- |
| `length Edge` | `Edge.length` | Use a property for length measured along a line or circular arc. |
| `distance A B` | `distance(A, B)` | Use a call for an unsigned span. |
| `distance P` | `distance(origin, P)` | Give the origin explicitly. |
| `distance P Rail` or `offset P from Rail` | `offset(P, Rail)` | Name the signed perpendicular measurement. Left of the directed line is positive. |
| `distance A B along X` or `projection A B along X` | `projection(A, B, X)` | Name the directional measurement and retain its direction operand. |
| `angle Rail` | `angle(X, Rail)` | Give the start direction of the bearing explicitly. |
| `angle Rail Slope` | `angle(Rail, Slope)` | Keep the directed order. |
| `angle Rail Cap at P` | `angle(Rail, Cap, P)` | Supply the contact point as the third argument. |
| `gap Rail Hole left` | `gap(Rail, Hole, left)` | Keep the optional branch inside the call. Use the same rule for `right`, `internal`, `external`, or no branch. |
| `diameter A B` or `diameter A B along Y` | `diameter(A, B)` or `diameter(A, B, Y)` | Keep the optional direction inside the section diameter call. |
| `area Edge` or `perimeter Edge` | `area(Edge)` or `perimeter(Edge)` | Give the profile's outer path inside the call. |
| `dimension span below` | `dimension (span) below` | Mark the annotation as a named reference. Placement follows the closing parenthesis. |

## Resolve contextual names

For a two-operand `distance` row, check the second operand in the original
sketch. A point reference, including `origin` or a path's endpoint or center,
uses `distance(A, B)`. A declared line or the axis `X` or `Y` uses
`offset(A, DIRECTION)`. Use the declarations from the whole document, including
those below the row. Preserve operand order in signed projections and angles.

When a reference name is also an old measurement keyword, resolve the old
annotation before rewriting it. For example, `dimension length below`
measured the line named `below` if one existed. In that case write
`dimension below.length`. If it instead drew the named reference `length`
with placement below, write `dimension (length) below`. The current forms
keep their meanings if either declaration is later added.

A previously valid sketch needs no change in geometric intent. If a
keyword-named operand is unclear, solve or export the previous source
with the prior version and compare it with the migrated source. A distance,
projection, gap or angle with the operands exchanged can have a different
sign or choose a different branch.

## Check the migrated sketch

```sh
geomera solve sketch.geom --json
geomera export sketch.geom --format cad-json
```

Compare status, degrees of freedom, branch geometry, and reference
measurements. For drawing changes, compare SVG or DXF as well. If the
sketch predates the uppercase sketch axes or signed clockwise source
angles, follow the [0.2.0 migration notes](releases/v0.2.0.md#upgrading-sketches-from-01)
and the [angle convention notes](language.md#named-parameters) first.
