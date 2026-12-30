# 0011 Section hatching

## Status

Proposed. Region selection, hatch layout, and export are pending.

## Context

The reference mechanical drawing has a longitudinal section beside an end
view. Diagonal strokes identify cut material. Bores and recesses remain
clear. Several outlines in the section are visible detail beyond the cut.
Geomera already solves closed boundaries made from lines, circular arcs,
and circles, and groups holes with their enclosing profiles. A renderer
needs to know which of those profiles represent cut material.
[Profile topology and CAD exchange](0003-profile-topology-and-cad-exchange.md)

## Decision

Make hatching an opt-in render annotation on selected profiles of the
active solution branch. A compact source entry identifies each region by a
named entity on its outer boundary, so authors can refer to geometry they
already declared. Resolve that identity through solved topology. A region
with several disconnected areas uses one selection per profile. Reject a
selector on a hole, an open component, or an ambiguous boundary with a
diagnostic on the hatch entry. Keep the sketch geometry available in that
case. If several entries select one profile, identical specifications
coalesce and conflicting specifications get a diagnostic.

Start with parallel, thin strokes and one default diagonal pattern. Measure
angle from the sketch X axis with the existing clockwise-positive
convention. Measure spacing perpendicular to the strokes in sketch units.
Allow explicit angle and spacing when the default obscures a narrow region
or adjoining regions need distinct patterns. Anchor the pattern in sketch
coordinates so panning and zooming preserve its phase. Reserve source
spelling for grammar review before implementation.
[Language principles](../language.md#design-principles)

Use a shared layout pass to clip the pattern to the outer boundary and
subtract that profile's holes. A nested island receives hatching when its
own profile is selected. Handle line and circular boundary intersections
with consistent tolerances at shared endpoints and tangencies. Draw hatch
strokes behind outlines, centerlines, and annotations. Preview density
limits may omit fine strokes during zoomed-out viewing. Exports use the
resolved spacing and phase and report unsupported density rather than
silently changing spacing.

Render clipped vector strokes in the editor, SVG, and initially DXF on a
dedicated hatch layer. Preserve the typed region selection and pattern
settings as additive CAD sketch JSON data. Evaluate native DXF hatch
entities after the boundary and hole behavior is verified. Hatch strokes
leave profile connectivity, constraints, and degrees of freedom unchanged.

## Consequences

A single sketch can show the material in a manually authored section, with
the same boundaries in preview and export. Hatching every enclosed region
automatically would also fill closed visible details, so selection is
explicit. Associative section generation, cutting-plane callouts, and
common scaling across views are separate drawing presentation work.
[Drawing views and drafting strokes](0003-profile-topology-and-cad-exchange.md#drawing-views-and-drafting-strokes)

## Verification

- Hatch a concave section with a stepped opening, a circular hole, a
  curved boundary, and a nested island. Verify that strokes stop at each
  boundary and that the island is hatched only when selected.
- Exercise hatches through shared vertices, tangent to circles or arcs, and
  at both sweep directions. Check open boundaries, hole selectors, repeated
  selectors, and branches whose topology changes.
- Pan and zoom the editor, then compare fixed-scale SVG and DXF outputs.
  Check clipping, pattern direction and phase, annotation readability, and
  the typed JSON references for the selected branch.
- Solve and export with hatching enabled and disabled. Compare the
  geometry, profile topology, and degrees of freedom.
