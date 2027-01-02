learn/troubleshooting/
Learn
development
Troubleshoot a sketch
Start with the solve status, then inspect the reported source line and the geometry it controls.

## The sketch can still move

`underdetermined` means the solver found feasible geometry with estimated
local motion. A hard equality can remove some of that motion. One anchored
point and one horizontal line still allow the second endpoint to slide.
A bound can restrict motion to a range while leaving the reported count
unchanged. Try the [drag-point sketch](/examples/drag-point/) and add a length
target for its line. [Degrees of freedom](/internals/solver/#diagnostics)

## Two hard constraints conflict

{{failure learn/conflict inconsistent}}

Keep one length target, or use a range with compatible lower and upper
bounds. Here changing the second line to `prefer Edge.length = 30`
keeps the hard length of 20 and exposes the preference as a competing target.
A `redundant` or `locally_dependent` diagnostic is about repeated or
locally dependent relations. A dependent relation can still restrict a branch.

## The search could not find a solution

{{failure learn/unresolved unresolved}}

A bounded search can fail even when there is no direct contradiction.
`unresolved` reports a failed search. `inconsistent` reports a detected
hard contradiction. In the grid example, use a 10 mm length for a grid
with 5 mm spacing, or remove `snap B` to allow a point between sites.
For a continuous sketch, check signed bounds, degenerate paths, and contact
branches before adding more constraints.
[Solver search limits](/internals/solver/#search)

## An arc goes the other way

Inspect start, end, and center, then check whether the constraints select
a sweep. A positive source sweep turns clockwise. Negative turns
counterclockwise. For the same endpoints one turn may be the major sweep.
[A comparison with solved drawings](/learn/#read-a-signed-arc-sweep)

## Another branch is available

A sketch can have zero local degrees of freedom in more than one place.
Select a sampled branch in the editor or use `--branch 1` with CLI export.
Add a genuine hard requirement to exclude a configuration, or use a
soft preference to change its priority.
[Linkage with two branches](/examples/linkage-branches/)

## A profile or hole is missing

Check that the outer paths form a simple closed boundary. Distinct
endpoints that share coordinates still need shared names or explicit hard
coincidence for connectivity. Remove construction paths from the intended
outline and inspect branches or intersections in its endpoint graph.
Place a hole boundary wholly inside the outer boundary, with separation
from the outline and any other holes.
[Topology rules](/internals/solver/#topology)

## A dimension cannot be edited on the canvas

A unique numeric driving target can be edited through the corresponding
label. A named reference reads the result. For a parameter or an expression,
edit the relevant source value. For several possible drivers, inspect the
linked source rows. [Editor guide](/editor/)

## A point snaps in the editor but moves in a solve

The editor’s snap toggle adjusts the coordinates written by a drag. Use
`snap P` with a declared grid to require every solve to put P on that
grid. [Grid syntax](/reference/#grid)

## A sketch works in one version only

Match the sketch to the binary version first. v0.3.0 uses `Edge.length`,
measurement calls such as `angle(X, Edge)`, and built-in axes `X` and `Y`.
Use the migration guide for sketches with older measurement or axis spellings.
[v0.3.0 syntax](/releases/v0.3.0/language/) ·
[Measurement migration](/reference/migration/)
