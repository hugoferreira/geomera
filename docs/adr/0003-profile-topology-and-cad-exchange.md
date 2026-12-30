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
