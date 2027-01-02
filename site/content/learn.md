learn/
Learn
development
Learn Geomera
Explore what moves, what stays fixed, and how the same sketch becomes a technical drawing.

If you have just installed Geomera, begin with the [first drawing for v0.1.0](/start/).
These lessons use development syntax. The [browser playground](/playground/)
runs the same parser and solver as the development CLI.

## Points, paths and the origin

A point gives you a named position. A path is a line, circle, arc, conic or
spline. A line is finite and uses two point names. A circle has a center and
a radius. A circular arc also has distinct endpoints and a direction of travel.
The built-in `origin` is `(0, 0)`. `X` and `Y` are the horizontal and
vertical axes in the y-up sketch plane.

A hard constraint requires a relationship. Each independent equality removes
some local motion. The first [anchor exercise](/start/#3-anchor-the-first-point)
fixes two coordinates. A [drag example](/examples/drag-point/) leaves one
horizontal coordinate free. Try adding `Edge.length = 20` using the name of
the corresponding line. The degrees-of-freedom estimate describes local motion
in a selected configuration.

## Coincidence, incidence and support

`P = A` is coincidence. It gives two point references the same position
and joins endpoint identities for profile detection. `on P Rail` is
incidence. It leaves P free to slide along the finite line until another
constraint sets its position.

{{compare learn/bounded learn/supporting}}

The left sketch sets P at X = 18, within the solid rail from 0 to 25.
The right sketch uses `Rail.support`, so P can be at X = 35. A dashed
construction line makes the continuation visible. Change the first sketch
to `P.x = 35` and inspect its solve status. Restore the feasible position
or choose the supporting line intentionally.
[Placement and connectivity](/reference/#placement-and-connectivity)

## Orient geometry with relationships

`parallel` allows matching or opposite headings. `perpendicular` gives
two lines a right angle. In this example, `left C of Base` chooses the
upward configuration. Remove that row and compare the available branches.

{{sketch learn/right-angle}}

Reflecting points, lines, or arcs across an axis preserves their shape.
Here the shared point B lies on Y. A and C are mirror images, so the two
legs have equal lengths. Try moving A across the axis.

{{sketch learn/mirror}}

## Read a signed arc sweep

The start, end, and center describe distinct points. For a circular arc
without a direction-selecting relation, Geomera follows the right-hand rule
viewed from +Z. Unqualified counterclockwise travel is the default.
Angles in sketch source are clockwise-positive, so the left arc sweeps
`-90` and the right arc sweeps `90`.

{{compare learn/arc-counterclockwise learn/arc-clockwise}}

Try `-270` for the complementary sweep to the same endpoint as the
clockwise quarter-turn. [Compare sweep and shortest turn](/examples/arc-sweep/).
Use a circle for a full turn.

## Choose a tangency branch or clearance

For two round paths, external contact puts the centers a sum of radii
apart. Internal contact puts the smaller circle inside the first, with
centers a difference of radii apart. Each branch touches at one point.

{{compare learn/tangent-external learn/tangent-internal}}

For a line and circle, `left` or `right` picks the side of the directed
line. A bare line restricts contact to the segment. Its `.support`
allows contact beyond either endpoint. Change a zero-clearance contact
to a positive gap when the parts need space between them.
[Contact and clearance](/reference/#contact-and-clearance) ·
[Clearance exercise](/examples/clearance-bounds/)

## Drive dimensions with parameters

A driving dimension supplies a target for the solve. A named parameter
is evaluated before the solve, so it can control several targets at once.
Set `units mm` for the drawing and use `param width = 6 cm` to express
a value in another supported unit. In the
[parametric bracket](/examples/parametric-bracket/), `depth = width/2`
and `bore = width/6` follow width through changes. Try a width of 72 mm
and compare all three dimensions.

Use `reference span = distance(A, B)` to read a solved measurement.
`dimension (span) below` draws it in parentheses. The value comes from
the branch. A target such as `Edge.length = 2 * Other.length + 5 mm`
can include one geometric measurement with a scalar multiplier and offset.
[Parameters and units](/reference/#named-parameters) ·
[Reference measurements](/examples/reference-measurements/)

## Keep guides out of profiles

Construction geometry participates in the solve. It can supply a midpoint,
cutting path, axis or guide while staying out of profile boundaries.
Use `construction on` under `render` to inspect it. The
[trim with guides example](/examples/trim-with-guides/) has both views.
Its intersection locates a cut and its `from … to …` declaration gives
the retained geometry new endpoints.

A line's `extended()` follows its forward ray. An arc's continuation
follows its supporting circle and sweep direction. A bounded target selects
the first isolated forward hit. Try moving the cutter in
[extend an arc to a path](/examples/extend-arc-to-path/).
[Guide declarations](/reference/#lines-and-arcs-from-guides)

## Choose a curve

Use a circular arc when a radius is constant. Use an ellipse when a pair
of perpendicular semiaxes control the outline. In a parabolic reflector
the vertex and focus describe the curve. A hyperbola has two branches, and
its declaration selects one through a named vertex.

A cubic spline uses endpoint and interior control points. A rational
spline adds weights and knots. Adjust the middle weight in the
[hatched rational quarter circle](/examples/rational-quarter-circle/).
Compare the [cubic transition](/examples/cubic-transition/) with tangent
continuity and with full first-derivative continuity.
[Elliptic trim](/examples/elliptic-trim/) · [Parabolic reflector](/examples/parabolic-reflector/) ·
[Hyperbolic section](/examples/hyperbolic-section/)

## Rank feasible solution branches

Hard equality constraints determine where two equal linkage arms can meet.
A soft constraint expressed with `prefer` ranks feasible configurations.
An upper and a lower joint both satisfy the arm lengths.

{{views linkage-branches linkage-branches-preferred-below}}

Change `prefer Joint.y = 18` to `prefer Joint.y = -18` in the
[linkage sketch](/playground/?example=linkage-branches). The preferred branch
moves below the base, and the alternative remains available. A branch index
belongs to the current solve. A local search may sample only some solutions.
[Troubleshooting solve status](/learn/troubleshooting/)

## Build a profile and annotate it

A profile has a simple outer boundary and its immediate holes. Reuse point
names or constrain endpoint coincidence to join paths. Put a circle strictly
inside an outer boundary for a circular hole. A loop inside a hole starts
another profile. Inspect the [hatched section](/examples/section-hatching/)
to see hatching stop at the recess and circular hole.

Use `dimension` and `centerline` in `render` to draw measurements and
show axes. `dimension diameter(Lower, Upper, Y)` adds a projected
diameter span to a [stepped section](/examples/stepped-section/).
[Rendering and drafting](/reference/#rendering)

## Use an expression across the sketch

Open the [parametric plate](/playground/?example=parametric-plate).
Change `param width = 8 cm` to `param width = 10 cm`. The point
initializers set the corners from the new width and height. The bore
diameter, grid pitch, hatch spacing, and two dimension offsets also
follow the width. Each setting uses the same arithmetic and checks
the units required by its field.
[Constant expressions](/reference/#named-parameters)

## Use grids and snapping

A grid declaration defines an origin-aligned lattice. `snap P` constrains
P to one of its sites. The editor’s **Snap while dragging** option rounds
a drag target before writing to source. Try switching both controls
independently in the [triangular grid sketch](/examples/triangular-grid/).
The CLI uses the grid and constraints declared in source.
[Grid syntax](/reference/#grid) · [Editor controls](/editor/)

## Export the result

Use SVG for documents and other vector tools, DXF for drafting, and CAD sketch
JSON for an application with an adapter. Use the same version to solve and
export. [CLI examples and format details](/integrations/#cli)
