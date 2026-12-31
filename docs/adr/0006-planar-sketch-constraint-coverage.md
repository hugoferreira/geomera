# 0006 Planar sketch constraint coverage

## Status

Accepted by implementation, with taper measurement deferred.

The first milestone implements [placement and connectivity](../language.md#placement-and-connectivity)
for points, lines, and circles. Explicit hard coincidence joins endpoint
classes for topology. Original endpoint and entity indices remain in the
typed IR and solved lines. [Dimensions and angles](../language.md#dimensions-and-angles)
share typed measurement operands, and angular comparisons preserve direction.
[Contact and clearance](../language.md#contact-and-clearance) distinguish bounded
contact, signed offsets, and internal and external circle branches.
[Fixed entities and rigid groups](../language.md#fixed-entities-and-rigid-groups)
reuse coordinates and circle dimensions to describe an absolute or reference pose.
The second milestone implements [circular arcs](../language.md#entities)
with signed sweeps, bounded incidence and contact, dimensions, and connected
profiles. Arc point references resolve to named points. Full and trimmed
ellipses now support named axes and foci, signed trim sweeps, bounded
incidence and contact, profile topology, hatching, editor picking, and
SVG and DXF output. Bounded parabolas and hyperbolas reuse the conic
contact and profile pipeline. DXF exports their exact quadratic spline
representation. SVG uses an exact quadratic for parabolas and reports the
chord-error bound on hyperbola approximations.
[Splines](../language.md#splines) support clamped cubic controls, bounded
rational knot domains, finite trims, point incidence and contact, and
end-to-start tangent, derivative, and signed curvature continuity.

Named parameters now supply [driving dimensions](../language.md#named-parameters).
They resolve forward references and check units before lowering targets to the
existing constraint relations. Referencing a parameter does not add solver
variables. [Named reference measurements](../language.md#named-reference-measurements)
read each solved branch without driving it. Profile area and perimeter use
analytic line, arc, and circle geometry.

[Bounds](../language.md#bounds) compare linear measurements and gaps with
lower or upper targets. A pair of rows sets a range. Signed bounds express
half-plane clearance and projected ordering without adding equality rank.
Bearing, contact-angle, and signed sweep bounds constrain angular ranges.
Strict order on a bounded arc selects admissible arc configurations.
[Disabled constraints](../language.md#disabled-constraints) retain their typed
operands and source links while leaving solver dependencies inactive. The
editor's point context menu can lock mobile axes at their solved position
as a single undoable source edit.

## Context

Geomera supports points, finite line segments, and circles. At `e677ad1`,
its typed IR contains ten relations. They fix a point, align a line with
either axis, relate two line directions by parallelism or perpendicularity,
set a line length or its lower bound, set a circle diameter, and place a
circle center on a point or at the midpoint of two points. Every relation
can be hard or soft. These are the baseline for the gap inventory below.
[Typed IR](../../src/lib.rs) · [Sketch language](../language.md)

The comparison covers planar constraint tools in SolveSpace and FreeCAD
Sketcher, including planar relations in their APIs that have no dedicated
tool. Workplane, plane, face, and assembly constraints belong to 3D modeling.
Text placement and interaction tools belong to their own subsystems.
[SolveSpace reference manual](https://solvespace.com/ref.pl) ·
[SolveSpace constraint API](https://github.com/solvespace/solvespace/blob/master/include/slvs.h) ·
[FreeCAD Sketcher tools](https://github.com/FreeCAD/FreeCAD-documentation/blob/main/wiki/Sketcher_Workbench.md#sketcher-constraints) ·
[FreeCAD constraint types](https://github.com/FreeCAD/FreeCAD/blob/main/src/Mod/Sketcher/App/Constraint.h)

## Decision

Extend the typed IR in order of geometry dependencies. Implement relations
over points, lines, and circles first. Add circular arcs and their relations
as a second milestone. Scope conics, splines, and specialized relations
against real sketches before committing to their implementation. The
[roadmap](../roadmap.md) owns delivery sequencing.

Keep the source compact and legible to a human, in the spirit of Mermaid.
Extend existing relationship forms and property access before adding new
syntax. Infer operand types from their declarations. Use words for
choices that affect the geometry, such as a supporting line or tangency
branch. A library, renderer, or solver implementation detail alone does
not justify a language construct.

Resolve aliases in the parser, preserve entity and source identities, and
give the constraint graph the typed operands for each relation. Document
operand order, sign, angular units, and whether a relation acts on the
bounded entity or its supporting geometry. A reference dimension measures
the solved result and contributes no solver residual. A branch condition
restricts which otherwise feasible configurations are allowed. A soft
constraint ranks feasible configurations.

### Points, lines, and circles

| Baseline gap | Coverage defined by this ADR |
| --- | --- |
| Point coincidence | A shared name connects segments, and a circle center can reference a point. Add equality of positions for distinct points, including endpoint and center references. Define how explicit coincidence joins profiles while preserving the original identities in the IR. |
| Incidence on an axis, line, or circle | Add point-on-axis, point-on-supporting-line, point-on-segment, and point-on-circle. Support a point at the intersection of two entities by applying incidence twice. |
| Point-pair alignment and single-coordinate lock | Horizontal and vertical take a named line today. Add same X or Y for two points and a signed X or Y offset from another point or the origin. Two such offsets express a relative point lock. |
| General midpoint | Only a circle center can use a midpoint today. Allow a named point or point reference at a pair's midpoint. A line midpoint on another locus can compose midpoint and incidence. |
| Collinearity | Parallel lines may be offset. Add two lines on one supporting line and collinearity of points. |
| Line and point symmetry | Add reflection of points across a named line or sketch axis, and central symmetry of two points around a third. Use endpoint correspondence for symmetric lines, with explicit choices for reversed endpoints. |
| Distance and projection | A construction segment can express a nonzero point-to-point distance. Add direct point-to-point and point-to-origin measures, signed perpendicular point-to-line distance, and signed projection of the displacement between two points onto a named direction. |
| Equal length and dimension relationships | Add equal lengths, length ratios, and length differences between lines. Add equality of two perpendicular point-to-line distances and equality of a line length with a perpendicular distance. |
| Angle and orientation | Add a line bearing from the sketch X axis, a prescribed angle between lines, equality of two angles, and same or opposite directed headings. Represent orientation and supplementary-angle choice explicitly. Parallelism and perpendicularity already apply to line directions. |
| Intersection and contact angle | Add an angle, including perpendicularity, at a common point. A line-line angle describes direction alone today. Contact angles require incidence and tangents at the specified point. |
| Radius and equal radii | A fixed circle radius can be expressed with twice that value as the diameter. Add radius syntax and equality of radii or diameters between circles. Share the same size measure with circular arcs when those exist. |
| Concentricity | Two circles can already share a named center. Add direct center-to-center coincidence and extend it to circular arcs when those exist. |
| Tangency | Add a line tangent to a circle and internal or external tangency between circles. Define optional contact-point incidence and whether the contact must lie on the finite line segment. |
| Edge distance and offset | Add the perpendicular offset between parallel lines, and explicit gap measurements from a line to a circle or between circles. Distinguish internal and external configurations and establish the distance convention before exposing arc variants. |
| Fixed entity and rigid group | A line can already be fixed by fixing both endpoints, and a circle by fixing its center and diameter. Add a fixed-entity shorthand over known parameters. A rigid group preserves relative positions and orientations while allowing the group to move. |

### Circular arcs

Circular arcs add endpoints, a center, a radius, and a signed sweep. A
point on an arc must satisfy the chosen arc interval when the operand
denotes the bounded arc. Arc length measures the curve rather than the chord.

| Baseline gap | Coverage defined by this ADR |
| --- | --- |
| Arc incidence and midpoint | Constrain a point to the arc or to its halfway point along the sweep. Support coincidence of arc endpoints with other point references. |
| Arc dimensions | Drive radius, diameter, sweep angle, and arc length. Chord length follows from endpoint distance. |
| Arc comparisons | Equal radii between arcs and circles. Equal arc lengths, ratios, and differences for arc–arc and arc–line pairs. |
| Arc contact | Tangency and prescribed contact angle at a shared endpoint or named point for arc–line, arc–circle, and arc–arc pairs. Distinguish inside and outside contact, and test that the contact belongs to the intended sweep. |
| Arc alignment and gap | Apply concentricity, symmetry, fixed geometry, and edge distance to arcs. Distinguish a bounded arc from its supporting circle when selecting candidate contacts. |

### Mechanical section geometry

A manually authored stepped section and end view can use the existing
lines, arcs, circles, point symmetry, and tangent constraints. Repeated
end-view details and symmetric section features would be more concise
with reusable mirrored or rotated geometry groups. A derived fillet or
chamfer would create and trim the relevant boundary segments while
preserving stable references. Scope these as geometry operations over
existing relations. Hand-authored segments and tangent arcs remain
available.

Taper measurement is deferred. A taper can already be shaped by fixing or relating its flank angle and
axial span. A reusable taper ratio needs a unitless measurement derived
from the signed change in full diameter over axial run. Specify the
axis, ordered stations, and behavior for zero axial run. Define driving
semantics with named, unit-checked expressions if the same measurement
later controls the sketch. An included groove angle can be constrained
with two line directions, using contact when the flanks meet at a named
point. A drawn interior angle spanning separated flank extensions is a
placement problem for [ADR 0010](0010-graphical-dimensions.md#mechanical-section-notation).

### Conics, splines, and specialized relations

| Missing constraint | Required coverage |
| --- | --- |
| Conic dimensions and equality | Add ellipse and hyperbola axis dimensions, ellipse-arc variants, and equality of compatible conic dimensions. Constrain a parabola through its vertex, focus, axis, or equivalent parameters. |
| Internal alignment | Refer to conic centers, foci, principal axes, parabola focal axis, and spline control points and knots. Allow construction entities to coincide with these derived features. |
| Curve incidence, contact, and normality | Add point-on-conic and point-on-spline. Extend tangent, perpendicular, and arbitrary-angle contact to line–curve and compatible curve–curve pairs, with endpoint or parameter selection. This includes SolveSpace's cubic–line and curve–curve cases. |
| Spline control and continuity | Pin control points, expose rational spline weights and eligible knot parameters, and define endpoint position and tangent continuity. Consider curvature continuity where the curve type exposes a well-defined curvature. |
| Refraction | [Straight-interface refraction](../language.md#refraction) uses Snell’s law, a shared contact, and an outgoing-to-incoming index ratio. The interface can be bounded or supporting. |

#### Acceptance fixtures for advanced curves

Use the following dimensioned cases to implement and verify the curve
families. Their numeric values define the verification cases for each family.
Full and bounded ellipses establish the branch and endpoint rules for the
other conics. The spline cases cover both polynomial and rational curves.

| Sketch | Required behavior |
| --- | --- |
| Oblique bore | A closed ellipse with semi-axes 4 and 2 has area `8π`. A concentric circular hole of radius 1 leaves `7π` of material. A hatch through the center along the major axis clips to `[-4,-1]` and `[1,4]` in local coordinates. A quarter ellipse closed by the axes has area `2π`. The opposite major-axis endpoint is on the supporting ellipse and outside the quarter arc. |
| Reflector section | The parabola `y = x²/4` has focus `(0,1)` and directrix `y = -1`. Its trim from `x = -2` to `x = 2`, closed by the chord at `y = 1`, has area `8/3`. The point `(3,9/4)` is on the support and outside the trim. |
| Hyperbolic section | The positive branch `(3 cosh t, 2 sinh t)`, trimmed between `y = -2` and `y = 2`, has foci `(±√13,0)`. Closing it with the vertical chord gives area `6(√2 − asinh 1)`. The negative vertex `(-3,0)` belongs to the other branch, including when using the positive branch’s support. |
| Smooth transition | Cubic controls `(0,0), (2,4), (4,2), (6,0)` give midpoint parameter position `(3,2.25)` and tangent slope `-1/4`. A closing chord gives area 9. At a successive segment, verify that collinear tangents of unequal magnitude satisfy geometric tangency and fail first-derivative continuity. |
| Rational quarter circle | Degree-2 controls `(2,0), (2,2), (0,2)`, weights `1, √2/2, 1`, and clamped knots `0,0,0,1,1,1` give `(√2,√2)` at the half parameter. Closing with the axes gives area `π` and perimeter `4 + π`. Inserting a knot at the half parameter must preserve the curve. |

Keep finite trims and named branches in the IR. Supporting operands extend
the selected conic branch, while unbounded supports are excluded from
drawing and topology. Budget solver parameters for incidence and contact,
including their bounded domains, and normalize rational weights to remove
the common-scale ambiguity. Distinguish positional, tangent, derivative,
and curvature continuity. Exercise reversed intervals, zero derivatives,
tangent intersections, and singular or invalid parameter sets.

A curve milestone includes typed operands and source ranges, feasible branch
and rank tests, mixed-profile connectivity and clipping, native preview
picking, and CAD JSON. Render with native primitives where representable.
When a renderer requires approximation, make the error tolerance explicit
and keep the authored curve in CAD sketch JSON.

### Constraint modes and Geomera extensions

These gaps affect how constraints or measurements are applied. Most do not
need new geometry types.

| Missing capability | Required coverage |
| --- | --- |
| Named driving dimensions and expressions | Named parameters provide unit-checked scalar expressions and cycle diagnostics. During parsing, resolved values become constraint targets so the solver can identify which constraints changed after a parameter edit. |
| Reference dimensions | Named reference values follow the selected solution. A named graphical dimension renders in parentheses and is read-only. |
| Disabled constraints and drag locks | Disabled rows retain typed source records and are excluded from solving. The editor can write a hard position constraint for mobile axes from a solved point. |
| Upper bounds and ranges | Two ordinary comparison rows define a range for a supported linear, gap, or angular measurement. |
| Sidedness, directional order, and clearance | Use half-planes, signed projection bounds, arc order, and gap bounds. Profile containment and non-overlap require separate bounded-profile predicates. |
| Profile measurements | Net area and total boundary length are available as read-only reference measurements. |

The last three rows extend the CAD comparison. Helper tools such as
automatic snapping, profile editing operations, dimension visibility,
text annotations, and external-geometry import are separate capabilities.
External geometry may later provide operands to the same relations.

## Consequences

A small typed vocabulary can represent several editor commands without
adding a unique solver relation for each one. Coincidence must carry enough
information for profile connectivity, and contact between paths must include the
chosen parameter range and branch. Prefer a reusable typed measurement where
its semantics match. Keep explicit relation types where a formula alone
would lose contact, connectivity, or branch information.

Extend CAD sketch JSON deliberately as operand and relation kinds are added.
Keep existing relation tags and operand meanings. Circular arcs also require
updates to topology, SVG, DXF, and the desktop preview. This ADR leaves the
solver backend choice in [ADR 0002](0002-sampled-constraint-solver.md).

## Verification

Observed baseline is the relation inventory in the parser and solver, with
regression coverage in [sketch tests](../../tests/sketch.rs) and the
[CLI and MCP process tests](../../tests/interfaces.rs).

[Planar tests](../../tests/planar.rs) exercise the first milestone, including
coincidence topology, signed distances and bearings, both tangency branches,
fixed entities, and rigid pose preservation. For later milestones, exercise
valid operands, invalid operand pairs,
independent residuals, local degrees of freedom, and conflicting constraints.
Test both feasible solutions of branch-sensitive relations, including
internal/external circle tangency and positive/negative signed offsets.
The [arc tests](../../tests/arcs.rs) cover signed sweeps, bounded and
supporting incidence, contact angles, tangency branches, measurements,
symmetry, fixed arcs, and profile closure through explicit coincidence.
The [CLI and MCP tests](../../tests/interfaces.rs) solve and export a
[rounded slot](../../examples/rounded-slot.geom) and check its arc sweeps,
closed profile, and CAD sketch JSON relations. See the
[solver guide](../solver.md#topology) for profile construction rules.

[Reference measurement tests](../../tests/reference_measurements.rs) cover
read-only source links, measurements on alternative branches, profile
metrics, and refresh after a preview edit. [Profile tests](../../tests/arc_topology.rs)
cover analytic measurements of mixed line and arc boundaries.
[Refraction tests](../../tests/refraction.rs) cover Snell’s law, contact
identity, bounded interfaces, and rejected transmission.
[Ellipse](../../tests/ellipses.rs), [open conic](../../tests/conics.rs), and
[spline](../../tests/splines.rs) tests exercise solver and source behavior.
[Curve topology tests](../../tests/curve_topology.rs) cover mixed profiles,
touching boundaries, and hatching.
