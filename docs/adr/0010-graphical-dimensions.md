# 0010 Graphical dimensions

## Status

Proposed.

Automatic and selective linear dimensions, radial leaders, directed angles,
contact angles, and arc sweeps use shared layout in the editor, SVG, and DXF.
The preview retries automatic linear dimensions on the other side of the
span and reports hidden labels. Explicit annotations carry unique driving
constraints in CAD sketch JSON and link to their source in the editor.
Their labels show both values when a driving target differs from the solved
measurement. Linear annotations also support fixed perpendicular offsets.

## Context

The rounded slot preview draws both `30 mm` labels inside the profile.
At 2.52 egui logical points per millimeter, both labels have the same screen
anchor. The top and bottom segments have opposite directions, so offsetting
each label along its own normal moves both labels inward. The preview
maintains readable text size as the camera zooms out, while the available
space between the segments shrinks. SVG and DXF also place independent text
labels. The reference drawing illustrates dimension lines, extension lines,
and arrowheads that make the measured features and spans visible.
[Rounded slot](../../examples/rounded-slot.geom) ·
[Canvas](../../src/bin/geomera-editor/canvas.rs) ·
[Current dimension placement and export](../../src/export.rs)

## Decision

Represent each dimension annotation as a typed measurement reference with
placement intent. Resolve the referenced geometry and value from the selected
solution branch. Draw the measurement with these graphical forms.

| Measurement | Graphics |
| --- | --- |
| Aligned length or point-to-point distance | A dimension line parallel to the measured span, with extension lines from the two anchors and arrowheads at the extension lines. |
| Horizontal or vertical distance | A dimension line parallel to the selected drawing axis, with extension lines projecting the anchors to it. |
| Radius or diameter | An `R` leader with an arrowhead at the circumference or arc. A diameter uses `Ø` with a dimension line through the center or a leader when space is limited. Attach a leader for a bounded arc within its sweep. |
| Directed angle or arc sweep | A dimension arc with arrowheads and extension lines along the reference rays as needed. Use the contact point, intersection, or arc center as appropriate. For a bearing, anchor at the measured direction's start and draw a reference ray. |

Keep the sign, angular direction, and units of the source measurement.
Treat a display format such as parenthesized reference values as a Geomera
convention. Distinguish a driving target from a measured reference value in
the annotation's accessible name and presentation.
[Measurements and sign conventions](../language.md#dimensions-and-angles)

### Source and identity

Keep `dimensions on` alone as the automatic mode for the current line
lengths, arc radii, and circle diameters. A list of `dimension` rows inside
`render` turns on only the requested dimensions. `dimensions off` hides the
annotations in either mode. The following entries apply to the rounded slot.

```geomera
    render
        dimension length Top above
        dimension length Bottom below
        dimension Right.radius
        dimension Left.radius
```

Reuse typed measurement operands from constraints. For example,
`dimension distance A B along x_axis above` requests a projected span.
A bare measurement uses automatic placement. `above` and `below` use
positive and negative Y in the drawing. `right` and `left` use positive
and negative X. These qualifiers select a side and let layout choose the
lane. An automatic lane may choose a normal when the requested side is
parallel to the solved span. A positive number after the side fixes the
perpendicular distance in sketch units, as in `dimension length Top above 12`.
For a projected span, measure the offset from the projection line through the
first operand. If a fixed annotation has no span direction or its side is
parallel to the span, omit it from that branch's drawing and report the source
row. A zero projected span has its named direction. Reject side qualifiers
on radial measurements during parsing.
Angular and radial placement use automatic layout. `dimension angle Top`
uses the positive X axis as its reference and `dimension angle Top Bottom`
measures the shortest signed turn between directions. `dimension Right.sweep`
shows the solved signed sweep even when it exceeds 180° in magnitude.
Angular graphics can use a translated reference ray for parallel or nearly
parallel lines so their annotations remain near the geometry.
The contact form `dimension angle Edge Cap at P` uses the tangents at the
named point. It appears only when the branch places that point on both
operands. The `.support` qualifier includes extensions beyond bounded
segments or sweeps. Missing contact contributes no zoom-hidden label.
[Contact angle example](../../examples/contact-angle.geom)

An explicit annotation displays the solved measurement by default. Where
one driving constraint matches its typed measurement, retain that
constraint's source identity and present its target. When target and
measured values differ, identify both values and anchor the graphics to the
solved geometry. Ambiguous matches display as reference measurements until
the author can select a specific driving constraint. A driving literal can
become editable through ADR 0007 when its source range is available. A
reference value and an expression-derived target remain read-only. Display
selection and placement contribute no solver residuals. The solver alone
determines feasible branches, degrees of freedom, and geometry.
[Dimension modes](0006-planar-sketch-constraint-coverage.md#constraint-modes-and-geomera-extensions) ·
[Direct edits](0007-linked-source-and-canvas-editing.md#direct-edits)

### Mechanical section notation

The reference section uses diameter spans across a centerline, a ratio
leader on a tapered surface, a parenthesized reference angle, a groove
angle above the opening, and aligned axial dimension chains. Add these
presentation forms over typed measurement references.

| Required notation | Proposed coverage |
| --- | --- |
| Diameter across a section | Reference the opposite edges or stations of the same circular feature in the section and show their projected width as a `Ø` span with extension lines. Preserve the existing circle and arc diameter leaders. |
| Taper ratio | Attach a leader and taper symbol to a flank. Format the typed change in full diameter over axial run as a ratio such as `1:9.98`. Compute the value from geometry. [Taper measurement](0006-planar-sketch-constraint-coverage.md#mechanical-section-geometry) |
| Parenthesized reference value | Allow an explicit reference presentation such as `(2.87°)`. Support specified precision and trailing zeroes per label while keeping the underlying value and units. |
| Included groove angle | Choose the rays that bound the physical opening, including extensions of separated flanks. Place the arc on the chosen interior side and retain the existing signed direction semantics for ordinary angle rows. |
| Axial chain and overall dimensions | Allow shared baselines and explicit offsets for chained spans and place overall spans on their own lanes. Keep the ordering and alignment stable in fixed-scale exports. |

Use `dimension diameter Lower Upper along y_axis right 8` for a section
diameter. Omit `along y_axis` to measure the aligned span. The diameter
label uses the magnitude of the measured or driving value. The graphics
keep the directed span and its first-point projection datum. A unique
matching distance constraint keeps its source target and edit link.
[Stepped section example](../../examples/stepped-section.geom)

Keep geometry, value formatting, and placement as distinct fields. Continue
to derive labels by default and add syntax only for choices that the
renderer cannot infer. Verify the new forms in one section view before
reusing them across coordinated views.
[Drawing views and drafting strokes](0003-profile-topology-and-cad-exchange.md#drawing-views-and-drafting-strokes)

### Placement and rendering

Share a library layout pass that consumes solved anchors, annotation intent,
and target text and stroke metrics. Return lines, arcs, arrowheads, text,
and hit bounds associated with annotation identities, including when
annotations have identical text. The editor supplies screen-space metrics
in logical points and uses the same view transform for hit testing and
drawing. Derive fixed export metrics from the geometry or export scale
before layout, then extend the output bounds around the annotations.
Canvas zoom and pan have no effect on exports.

Reserve space using measured label bounds and collect occupied areas from
other annotations and nearby geometry. Group dimensions with parallel,
overlapping spans into separate lanes. Put shorter spans nearer the
geometry in automatic layouts, and use stable source order for equal
spans. Give explicit placement priority over automatic candidates. A fixed
offset keeps its dimension line in place. Layout can move its label along
the line or outside the span, and can move automatic annotations farther
out or to another side where permitted.

If text and arrowheads cannot fit between the extension lines, draw the
text outside the span and move the arrowheads outside as needed. Keep
leaders attached to the measured feature and avoid intersections with
other labels. When a viewport still cannot display every label legibly,
retain the selected annotation and favor explicit over automatic
annotations. Suppress lower-priority labels in the preview with an
indication that dimensions are hidden at this zoom. If fixed placements in
an export leave an unresolved collision, keep the requested annotations and
report the conflict. Stable ordering and a deterministic layout for a
given view make these decisions repeatable.

SVG includes the graphical primitives and expands its bounds to contain
them. DXF initially emits the graphical primitives and text on the
`DIMENSIONS` layer. Native associative dimensions can be evaluated
separately. CAD sketch JSON retains typed measurement references, placement
intent, and any driving constraint link as additive data. Screen positions
belong to the renderer.
[Export contracts](../usage.md#export-a-sketch)

## Consequences

The editor and exporters share dimension semantics and placement rules.
Each output can account for the size of its actual text and arrows.
Annotations use separate presentation data, so rendering changes are
independent of solve feasibility. A shared layout pass has to account for
geometry, label sizes, and target bounds, especially when dimensions are
nested or a drawing is crowded.

## Verification

The original rounded slot layout had coincident text anchors at 2.52
logical points per millimeter. The shared layout tests now check that
scale and two others, along with separate lanes for overlapping spans,
outside labels for short spans, and clearance from nearby geometry.
Contact angle tests exercise bounded arcs across two branches, explicit
supporting lines and arcs, and selection of a matching source target.
[Dimension tests](../../tests/dimensions.rs)

- Render the rounded slot with automatic dimensions and with the proposed
  list at several zoom levels. At the coincident-anchor scale, use a
  viewport with space on both sides of the slot and verify that both
  `30 mm` label bounds are visible and disjoint. Check that explicit
  dimensions follow their selected sides, that the `R5 mm` leaders
  terminate on the arcs, and that a cramped span uses an outside label.
- Check aligned and projected spans, nested vertical dimension lanes,
  radius and diameter, signed angles, and both sweep directions. Verify
  repeatable placement, annotation hit regions, and visibility toggles.
- Solve the same sources with dimensions on and off, compare feasible
  branches and degrees of freedom, and export SVG and DXF at multiple
  preview zooms. Check export bounds, dimension primitives, and typed JSON
  references against the selected branch.
- Verify that changing the placement of a driving dimension preserves its
  source target and that a reference dimension is read-only. Check ambiguous
  matches and stale source revisions in the editor.
