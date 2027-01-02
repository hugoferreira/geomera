# Sketch gallery

Each example includes a rendered preview and editable Geomera source. Open
a source file in the desktop editor, or render it from the repository root.

```sh
cargo run --locked -- export examples/section-hatching.geom --format svg > section.svg
```

## Profiles and constraints

| Example | Features | Preview |
| --- | --- | --- |
| [Bracket](bracket.geom) | Origin anchor, rectangular profile, centered circular hole. | <img src="previews/bracket.svg" width="230" alt="Dimensioned rectangular bracket with a centered hole"> |
| [Parametric bracket](parametric-bracket.geom) | A named width drives the bracket's span, depth, and centered hole. | <img src="previews/parametric-bracket.svg" width="230" alt="Bracket with a 60 mm span, 30 mm depth, and 10 mm bore"> |
| [Parametric plate](parametric-plate.geom) | Named parameters drive point coordinates, grid pitch, bore diameter, hatch spacing, and dimension placement. | <img src="previews/parametric-plate.svg" width="230" alt="Hatched rectangular plate with a centered bore and dimensions on two sides"> |
| [Rigid bracket](rigid-bracket.geom) | A rigid group's reference pose with an independently constrained placement. | <img src="previews/rigid-bracket.svg" width="230" alt="Bracket at an inclined pose"> |
| [Reference measurements](reference-measurements.geom) | A read-only span, net material area, and perimeter including a bore. | <img src="previews/reference-measurements.svg" width="230" alt="Hatched plate with a bore and a parenthesized dimension"> |
| [Cubic transition](cubic-transition.geom) | A point at an explicit curve parameter and derivative continuity across two cubic splines. | <img src="previews/cubic-transition.svg" width="230" alt="Two smoothly joined cubic spline segments"> |
| [Rational quarter circle](rational-quarter-circle.geom) | Weighted degree-two controls, a clamped knot vector, and a hatched mixed-edge profile. | <img src="previews/rational-quarter-circle.svg" width="230" alt="Hatched rational spline quarter-circle profile"> |
| [Parabolic reflector](parabolic-reflector.geom) | The vertex and focal distance define a reflector section closed by a chord. | <img src="previews/parabolic-reflector.svg" width="230" alt="Hatched parabolic reflector section"> |
| [Hyperbolic section](hyperbolic-section.geom) | Named semiaxes define the selected hyperbola branch, closed by a straight chord. | <img src="previews/hyperbolic-section.svg" width="230" alt="Hatched section bounded by a hyperbola and a chord"> |
| [Oblique bore](oblique-bore.geom) | A full ellipse with driven semiaxes, a circular hole, and analytic hatch clipping. | <img src="previews/oblique-bore.svg" width="230" alt="Hatched elliptical plate with a circular hole"> |
| [Elliptic trim](elliptic-trim.geom) | A quarter-ellipse trim closes a profile with two straight edges. | <img src="previews/elliptic-trim.svg" width="230" alt="Hatched quarter ellipse bounded by two straight edges"> |
| [Ordered arc](ordered-arc.geom) | A major counterclockwise arc satisfies a signed sweep range and visits two points in order. | <img src="previews/ordered-arc.svg" width="230" alt="A major circular arc with a sweep dimension"> |
| [Refraction](refraction.geom) | An oblique ray crosses a finite interface with an outgoing-to-incoming index ratio of 1.5. | <img src="previews/refraction.svg" width="230" alt="Two directed rays meeting at a straight interface"> |
| [Clearance and bounds](clearance-bounds.geom) | A named span range, a directed half-plane, and a minimum gap from a rail to a circle. | <img src="previews/clearance-bounds.svg" width="230" alt="Rail and circle with constrained clearance"> |
| [Rounded slot](rounded-slot.geom) | Tangent circular arcs, matched line lengths, and automatic radius and length dimensions. | <img src="previews/rounded-slot.svg" width="230" alt="Rounded slot with two radius leaders and two length dimensions"> |
| [Linkage branches](linkage-branches.geom) | Equal-length arms allow a joint on either side of the base. A soft constraint ranks the upper branch first. | <img src="previews/linkage-branches.svg" width="190" alt="Linkage with its apex above the base"><br><img src="previews/linkage-branches-alternate.svg" width="190" alt="Alternate branch with its apex below the base"> |
| [Drag a point](drag-point.geom) | One endpoint stays at the origin. Drag the other horizontally to add a position preference. | <img src="previews/drag-point.svg" width="230" alt="Horizontal segment with an anchored end and a movable end"> |
| [Trim with guides](trim-with-guides.geom) | `intersection()` locates each cut. `from … to …` gives the retained line and arc their new endpoints. | <img src="previews/trim-with-guides.svg" width="230" alt="A segment and an arc ending where they meet vertical cutters"><br>[Preview with construction guides](previews/trim-with-guides-construction.svg) |
| [Extend to a point](extend-to-point.geom) | `extended()` reaches a named point on the guide's forward ray. | <img src="previews/extend-to-point.svg" width="230" alt="Dashed line guide with a 15 mm solid extension to a point"> |
| [Extend to a path](extend-to-path.geom) | `extended()` selects the nearer of two forward hits on a circle. | <img src="previews/extend-to-path.svg" width="230" alt="An 11 mm extension reaches the near side of a circle"> |
| [Extend an arc to a point](extend-arc-to-point.geom) | `from … to …` follows the guide’s circle counterclockwise past its end to a named point. | <img src="previews/extend-arc-to-point.svg" width="230" alt="A semicircle follows a quarter-circle guide and extends to the stop point"> |
| [Extend an arc to a path](extend-arc-to-path.geom) | `extended()` selects the first crossing of a segment along the guide's remaining sweep. | <img src="previews/extend-arc-to-path.svg" width="230" alt="An arc extension ends at the upper crossing of a vertical line"> |
| [Triangular grid](triangular-grid.geom) | An equilateral triangle whose vertices are constrained to an 8 mm grid. Open in the editor to see the grid. | <img src="previews/triangular-grid.svg" width="230" alt="Equilateral triangle with a dimensioned base"> |

## Drawing annotations

| Example | Features | Preview |
| --- | --- | --- |
| [Projected dimensions](projected-dimensions.geom) | Horizontal and vertical spans, an aligned bevel dimension, and explicit placement sides. | <img src="previews/projected-dimensions.svg" width="230" alt="Beveled plate with dimensions on four sides"> |
| [Arc sweep](arc-sweep.geom) | The same endpoints give a 235° clockwise sweep and a −125° shortest turn between the two radii. | <img src="previews/arc-sweep.svg" width="230" alt="Circular sector annotated with a major sweep and a shortest turn"> |
| [Contact angle](contact-angle.geom) | A signed range constrains the angle at line–arc contact, and a dimension shows the measured turn. | <img src="previews/contact-angle.svg" width="230" alt="Arc and line with an angular dimension at their intersection"> |
| [Dimension targets](dimension-targets.geom) | Two preferences show their targets beside the solved length and radius. A third label shows a reference measurement. | <img src="previews/dimension-targets.svg" width="230" alt="Drawing with target and measured values for a line and circle"> |
| [Fixed dimensions](fixed-dimensions.geom) | Two spans share a baseline and an overall dimension sits on its own baseline. | <img src="previews/fixed-dimensions.svg" width="230" alt="Plate with a 24 mm and 36 mm chain, a 60 mm overall dimension, and a 22 mm height"> |
| [Drafting marks](drafting-marks.geom) | Two centerlines cross a concentric bore, and a center mark locates a separate port. | <img src="previews/drafting-marks.svg" width="230" alt="Concentric circles with long–short axes, beside a circle with a center mark"> |
| [Cutting plane](cutting-plane.geom) | Matching arrows mark a section through a concentric bore and show the view direction. | <img src="previews/cutting-plane.svg" width="230" alt="Circular part with a center cut marked by two left-pointing arrows labeled B"> |
| [Stepped section](stepped-section.geom) | Projected and aligned diameter spans measure a hatched axial section with a blind bore. | <img src="previews/stepped-section.svg" width="230" alt="Hatched stepped section with a centerline and diameter spans across both ends"> |
| [Section hatching](section-hatching.geom) | Hatch strokes stop at a recess and a circular hole. The nested island has its own outline. | <img src="previews/section-hatching.svg" width="230" alt="Hatched section with an open recess and an unhatched circular hole and island"> |
| [Slotted flange](slotted-flange.geom) | A hatched profile with arc ends, three cutouts, a dashed construction line, and explicit dimensions. | <img src="previews/slotted-flange.svg" width="230" alt="Dimensioned flange with two circular holes and a rounded slot"> |

## Add an example

Pick a small sketch that makes the feature visible. Add its source here
and export the matching SVG to `previews/`. Use `--branch` for alternate
views. Link the source and preview in the table.

```sh
cargo run --locked -- export examples/linkage-branches.geom --format svg --branch 1 \
  > examples/previews/linkage-branches-alternate.svg
```
