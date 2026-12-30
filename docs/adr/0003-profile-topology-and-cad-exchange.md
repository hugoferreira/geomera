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

Proposed extension.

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
Provide a way to show visible detail edges beyond a cut without treating
them as material boundaries. Extend the shared drawing output so the
editor, SVG, and DXF preserve their styling and ownership by view.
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
