# 0003 Profile topology and CAD exchange

## Status

Accepted by implementation.

## Context

SVG, DXF and a CAD adapter need the same geometry, while mechanical profile
recognition also needs endpoint identities, nesting, and visibility semantics.

## Decision

Use shared point identities for line connectivity, infer holes by containment,
and exclude construction lines and circles from topology. Keep coordinates
in the y-up sketch plane. Export geometry and topology together with the typed
IR in CAD sketch JSON. Apply render options to the SVG, DXF and desktop
projections.

The preview and drawing exporters use a shared presentation layer for
visible extents and isolated points.
[Presentation geometry](../../src/presentation.rs)

### Drawing views and drafting strokes

Centerlines, center marks, and cutting-plane indicators are implemented.
Drawing sheets remain proposed.

The reference mechanical drawing places an end view beside a longitudinal
section. Geomera currently exports one solved sketch. A future drawing
presentation can first place separately authored sketch views on a common
sheet with view identities, consistent display scales, and explicit
placement. Transforms belong to drawing layout and leave each source
sketch's geometry and units intact. Associative orthographic and section
views require projection and cutting from a common model. Scope that
dependency separately from manually authored views.

The reference also needs long–short centerlines, center marks on circular
features, and a labeled cutting-plane line with end arrows giving the
viewing direction. Keep these roles distinct from the current solid or
dashed entity style and from construction visibility. Drawing-only strokes
can refer to solved features and remain outside profile boundary detection.
Use `centerline A B` under `render` for a finite long–short stroke
between solved point references. Use `centermark Hole` to draw a cross
on a solved circle or arc center. Explicit rows can reference hidden
construction geometry and remain outside the constraint graph and
profile detection. Use `cutline B Bottom Top left` for a cutting plane
with label `B` and two arrows on the left of the directed span. This
annotates a drawing without generating a section view. The editor, SVG,
and DXF use shared stroke geometry.
CAD sketch JSON retains the typed operands and source line. The exports
group the generated strokes separately from profile edges.
Provide a way to show visible detail edges beyond a cut without treating
them as material boundaries when adding section views.
[Drafting marks example](../../examples/drafting-marks.geom)
[Section hatching](0011-section-hatching.md) ·
[Graphical dimensions](0010-graphical-dimensions.md)

## Consequences

The library can distinguish a drilled plate from independent geometry
entities. Branched line components and invalid boundary intersections produce
diagnostics. CAD applications need an adapter to turn the JSON into their
native editable sketches.

## Verification

The [topology tests](../../tests/sketch.rs) check the bracket hole, construction
visibility, nested islands, and touching boundaries. The
[process test](../../tests/interfaces.rs) checks that CAD sketch JSON carries
both the typed IR and profile nesting.
