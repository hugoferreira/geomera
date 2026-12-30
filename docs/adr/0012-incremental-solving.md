# 0012 Incremental solving

## Status

Proposed.

Implemented in preview sessions for source metadata, presentation changes,
dependency-scoped continuous solving, scoped search for new grid assignments,
and reuse of component rank and mobility. Conics and splines participate in
dependency-scoped solving. Scoped solves reuse profiles and
hatch resolution when the boundary inputs agree. Finer invalidation within
changed boundaries remains pending.

## Context

The editor parses each submitted revision and builds a fresh source map.
Before this work, `PreviewSolver` already reused coordinates across render
setting, dimension annotation, and hatching edits. Changes to names or some
source locations triggered a full solve, as did changes to driving dimensions.
[Preview worker](../../src/bin/geomera-editor/preview.rs) ·
[Preview reuse](../../src/solver/preview.rs)

## Decision

The library determines the scope of an edit from the validated typed IR.
Keep the latest source map, names, and presentation data separate from cached
numeric results. Give equivalent parameters and relations stable identities
across revisions when they can be matched unambiguously. Use resolved references
for matching and rebuild any mapping whose identity is uncertain. An entity
rename can reuse coordinates when the declaration and every reference resolve
to the same geometry. An edit that changes a reference, such as switching
`on C x_axis` to `on C Guide`, follows the changed relation.

The first milestone compares resolved operands in their current solver order
and checks that retained names keep their declaration slots. It refreshes
geometry labels and regenerates source-dependent diagnostics. The numerical
result, branch order, and point mobility remain available to the new revision.

Build dependency edges from each hard or soft constraint to every scalar
parameter it reads. Include implicit arc relations, shared endpoints, hard
coincidence, rigid groups, branch conditions, and geometry validity checks.
Constant references such as the origin do not connect otherwise independent
parameters. A **solve component** is a connected set of dependent parameters
and relations in this graph. Determine the edit's **invalidation scope** from
both revisions. A new relation can join two components. Removing a relation
can split one, so reconsider all parameters in its former component.

| Edit | Solver work | Derived work |
| --- | --- | --- |
| Comment, whitespace, or source span change | Reuse numeric results. | Rebuild source links and attach current diagnostic locations. |
| Sketch label or consistently renamed entity with unchanged resolved references | Reuse numeric results. | Refresh names in geometry, selection, diagnostics, and exports. |
| Line style, render options, or annotation placement | Reuse numeric results. | Refresh affected presentation. A construction flag can also change topology. |
| Change `H.diameter` where its driving constraint is the only relation that uses the radius | Update the radius and check its component. Use direct substitution for a validated positive constant target. | Recheck affected bounds, dimensions, and topology, including nesting against other boundaries. |
| Change a radius used by tangency, a size ratio, or a preference | Re-solve the component containing those relations. | Recompute downstream results that read changed geometry. |
| Add or remove a relation that joins or splits components | Invalidate the components touched in either revision. | Reassemble the report and refresh derived results. |

The bracket is an example of radius and center dependencies differing within
the same circle. Its center follows the rectangle's diagonal midpoint. The
radius is driven independently, so a diameter edit leaves the center and the
rectangle reusable.

The circle size milestone uses the solver graph's parameter dependencies to
identify a radius used only by its own hard size constraint. Substitute the
new radius in every retained branch, validate each branch against the current
graph, and rebuild profiles and hatching. When this shortcut does not apply,
the same dependency-scoped solve used for other geometry handles the size edit.

The continuous solver tracks dependencies at the scalar parameter level.
It compares the old and new graphs, including both sides of a changed
reference. A compact solve varies only the affected parameters and carries
forward the other coordinates in sketch units. The same path handles
point assignments, line and arc dimensions, constraints between entities,
and entity additions and removals when surviving slots can be matched safely.

Track ellipse sweep slots by their owning curve declaration. Include
conic frame points, bounded endpoints, spline controls, and trim guides
in the intrinsic curve dependencies. A change to spline weights, knots,
degree, or control order invalidates those dependencies even when the
authored point names and relation operands are unchanged.

Keep cached coordinates in sketch units. Today the solver uses a sketch-wide
normalization scale and scores candidates across the whole sketch. A scale
change invalidates components with soft constraints because it can change
their relative weights. Validate assembled geometry against the current hard
constraints and validity checks before publishing it. Preserve the meaning
of soft costs, contradiction diagnostics,
and degrees of freedom when assembling a report. If an affected component has
multiple candidates, reserve a branch for each retained independent
configuration before filling the branch budget. Follow the user's selected
configuration when it can be identified. Use a full solve when entity identity
is ambiguous, everything is affected, or the scoped search cannot validate a
configuration with retained geometry.

Treat the two coordinates of a snapped point as a single dependency for
invalidation. A grid definition change reaches every snapped point. A snap
membership change reaches the old or new component of the affected point.
Keep each retained branch's exact sites outside the affected scope. Within
the scope, generate site assignments from relaxed solutions and refine with
those sites pinned in the reduced system. Share the candidate ordering and
per-search budget with the fresh solver. Skip a proposed assignment when a
hard residual depends only on its pins and already exceeds tolerance.

Validate each assembled branch against the world-space lattice and all hard
constraints. Assess degrees of freedom and local mobility with the sites
fixed and suppress redundancy warnings for internal pins. Use a full solve
when scoped search fails to produce a valid result for each retained
configuration, all parameters are affected, or a site's position changes the
normalization scale used by the scoped solver. Site search is bounded, so the
order and set of sampled branches can differ from a fresh solve.

Evaluate equality rank in independent blocks of the hard constraint graph,
including intrinsic arc constraints and lattice pins. Store each primary
block's rank, scalar mobility, and dependent rows when a scoped solve
succeeds. Later edits reuse a block when its dependencies, ordered hard
relations, normalized coordinates, and scale agree. The cache holds one
revision. Alternatives can reuse matching primary blocks and recompute the
others. Free columns contribute mobility without an equality block. Resolve
diagnostic line numbers and branch selection against the current sketch.

Analyze topology independently of solver connectivity. Compare the assembled
branch with its retained geometry. Reuse profiles when boundary identities,
canonical endpoints, curve geometry, and diagnostic names agree. An isolated
point or construction entity can move without changing those inputs. Reuse
hatch resolution when the hatch rows also agree. Resolve edited hatch rows
against the retained profiles.

Recompute topology when a boundary changes. Independent circles can move
into or out of containment, changing profiles, holes, and hatching. If a
retained alternative becomes primary, rebuild its profile diagnostics for
the report. Refresh syntax links and diagnostics for the current source revision.
Keep revision checks and cancellation at publication. If the new revision
has no feasible geometry, keep the last feasible solve available for the next
revision and follow the editor's last-solved-drawing behavior.
[Linked source and canvas editing](0007-linked-source-and-canvas-editing.md)

### Solution branches and symmetry

A reflection or rotation that preserves a component's hard constraints can
generate another candidate from a known solution. The intersection of two
circles with fixed centers is a useful first case. Reflecting a solved
intersection point across the line through the centers gives the other
candidate, with a single candidate at tangency. Validate the actual bounded
entities, grid sites, and signed or directional constraints, then deduplicate
and score the candidate with the usual preferences. A reflection of an arc
changes the sign of its sweep. Symmetry can expand the sampled set, while
independent component choices can be combined within the existing branch
budget. Symmetry-generated candidates remain future work.

## Consequences

An unchanged disconnected component can retain its coordinates during a local
edit. The solver owns reuse and can serve any caller with a retained session.
Dependency tracking and branch composition add implementation cost. Use the
full solve when matching is ambiguous, a solver dependency is unaccounted for,
or assembled geometry fails validation. Keep cache storage bounded.

A whole-sketch warm start could shorten search, but it would still build and
evaluate the full system, and can favor a different sampled configuration.
Entity-level partitioning would be simpler, but would group a circle's center
with its radius even when its constraints make them independent.

## Verification

Add edit-sequence tests that compare incremental results with fresh solves for
feasibility, degrees of freedom, diagnostics at current source ranges, topology,
and admissible branches. Allow equivalent sampled coordinates when the sketch
is underdetermined. Separately assert unchanged coordinates for reused
components and count numerical work. Test label and comment edits with zero
search, an isolated diameter edit with one affected component, and the same
edit with coupled tangency. Cover component merge and split, radius changes
that alter nesting, cancellation, and invalid source recovery.

Profile these sequences against full recomputation on a corpus with independent
and coupled geometry. Time both the changed stage and the full preview update
including parsing and source mapping. Record component solves, wall time, and
retained memory.
The [editor profiling notes](../editor-performance.md#metadata-edits) record
metadata, independent size, and construction-edit measurements. Component work
and retained memory still need measurement across the corpus.

The [incremental solver tests](../../src/solver/incremental.rs) compare
retained lattice branches with fresh solves for square, triangular, and
hexagonal grids. They exercise closely spaced sites, an added point that
shifts a snapped circle's parameter offsets, cancellation, and both scoped
search and fallback for grid edits and relations that connect or separate
components. The [coupled grid measurements](../editor-performance.md#searching-for-new-grid-sites)
compare full preview updates with several interacting constraints per assembly.

The [coupled curve measurements](../editor-performance.md#coupled-conic-and-spline-edits)
compare scoped and fresh solves on a mixed conic and spline sketch.
