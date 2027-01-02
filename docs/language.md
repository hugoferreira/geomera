# Sketch language

See the [formal grammar](language-grammar.md) and the [migration guide](language-migration.md).

## Start with a segment

```geomera
sketch edge
    point A, B
    line Edge = A -- B
    constrain
        A = origin
        angle(X, Edge) = 0
        Edge.length = 20
```

Save this as `edge.geom` and run
`cargo run --locked -- export edge.geom > edge.svg`. The segment starts at
the origin and extends 20 mm along the positive X axis. Change `20` to
change its length.

## Sketch structure

A document starts with `sketch NAME` at column 1. Indent the body and indent
the entries in `constrain` and `render` a second time. Use spaces. Entries
within a block use the same indentation. Blank lines and comments beginning
with `#` are ignored.

Names are case sensitive and start with an ASCII letter or underscore.
Subsequent characters can also include digits. Entities and named parameters share
one namespace. The horizontal and vertical sketch axes, `X` and `Y`, are
reserved in that namespace and as sketch names. `origin` is reserved in
the sketch body. Other keywords can be names. References can point forward
within the sketch.

When upgrading from 0.1, replace built-in axis references `x_axis` and
`y_axis` with `X` and `Y`. Coordinate properties still use lowercase, as
in `P.x` and `P.y`. See the [migration examples](releases/v0.2.0.md#upgrading-sketches-from-01).

`units mm`, `units cm`, `units m`, and `units in` set the document's
coordinate and dimension units. The default is `mm`. Bare numbers use decimal or
scientific notation. The input magnitude is limited to
`1e9`, and dimensions must be at least `1e-6` in sketch units.

### Grid

Declare one origin-aligned grid in the sketch body. The spacing is the
distance between neighboring sites, expressed as a positive length. For example,
`grid pitch / 2 triangular` can use a parameter declared later.

| Declaration | Grid sites |
| --- | --- |
| `grid 5` | Vertices of square cells. |
| `grid 5 triangular` | Vertices of equilateral triangles. |
| `grid 5 hexagonal` | Corners of hexagonal cells. |

Square is the default and can also be written explicitly as `grid 5 square`.
The grid controls the editor canvas and **Snap while dragging** when enabled.
Declaring one leaves the sketch's constraints and degrees of freedom unchanged.

Use `snap` inside `constrain` to require grid membership for specific point
references. It accepts a comma-separated list such as `snap A, B, Hole.center`.
The editor's drag toggle affects gestures. The source constraint applies to
every solution, including CLI and MCP results.

```geomera
sketch rail
    grid 5
    point A, B
    line AB = A -- B
    constrain
        A = origin
        horizontal AB
        AB.length = 10
        snap B
```

`B` can land at either horizontal site 10 units from the origin. Changing the
length to 7 leaves no site that meets the specified span on this grid.
See the [triangular grid example](../examples/triangular-grid.geom) for a
profile with all three vertices constrained.

## Design principles

1. Give each operation a canonical spelling and reuse a grammatical pattern when the roles agree.
2. Use a constant expression wherever a known number is required. Validate its units and range at the consuming field.
3. Use a property for a feature of one object, a call for an operation with explicit operands, and a relation for a geometric requirement.
4. Give geometry a name where identity, topology, or branch ownership matters. A hard positional relation retains the declared entities and their source ranges.
5. Establish grammatical roles from syntax. Use types to check which operands can fill them. Adding unrelated declarations must preserve those roles.
6. Keep constants, solving, measurement and drawing in their respective evaluation phases. Drawing directives can read a solve and link to a driver for editing without affecting feasibility.
7. Give options predictable defaults and use qualifiers for geometric or drafting choices the author needs to express. Let the simplest useful sketch teach the pattern.
8. Treat source as editable. An operation that updates a literal must preserve expressions, comments, and whitespace around it.

Choose a new operation's spelling by asking what it does. A feature selects
an operand, a construction gives named geometry structure or position, a
relation constrains that geometry, and a measurement reads it. Use a new
grammatical form when the existing roles cannot express its semantics.

## Entities

A sketch entity is a point or a path. Paths include lines, circles, arcs,
conics, and splines. See the [vocabulary](vocabulary.md) for these terms.

| Declaration | Meaning |
| --- | --- |
| `point A, B` | Declare two points with initially unknown coordinates. |
| `point M = midpoint(A, B)` | Declare a named point and add a hard midpoint relation. |
| `line AB = A -- B` | Declare a segment with two distinct point names. Reusing a point name connects segments in the topology. |
| `line Edge = Guide from A to B` | Declare a segment between points on the supporting line of a guide. |
| `line AB = A --- B` | Declare a segment with a dashed line style. It participates in constraints and profiles like `--`. |
| `circle H` | Declare a circle with unknown center and radius. Lists such as `circle H, J` also work. |
| `arc Cap = A -- B around O` | Declare a circular arc with distinct named start, end, and center points. |
| `arc Cap = Guide from A to B` | Declare a circular arc on the guide’s supporting circle, following its sweep direction. |
| `arc Cap = A -- B` | Declare a circular arc whose center comes from an `along` or `continue` constraint. |
| `construction line Diagonal = A -- C` | Mark the line as construction geometry. The prefix also works with points, circles, and arcs. |

Use `construction` on any entity declaration to mark it as construction
geometry. For example, `construction line Diagonal = A --- C` combines
construction visibility with an explicit dashed line style.

A point initializer applies the same hard placement as an assignment
in `constrain`. Write `point A = origin`, `point B = (width / 2, 20)`,
`point C = Hole.center`, or `point M = midpoint(A, B)`. Each declares a
separate selectable point. `point P = Q` adds hard coincidence and can
join profile vertices. Use the same point name in two paths when they
share the same declared endpoint. Points fixed to the same pair of
coordinates need an explicit coincidence to join their profile vertices.
An initializer may refer to later declarations. For a soft placement or a
constraint you can disable, declare the point and put the placement in
`constrain`.

An arc follows the right-hand rule by default. Viewed from +Z, it runs
counterclockwise from its start to its end about the center. Exchanging the
endpoints selects the complementary counterclockwise arc. Both endpoints
must lie at the same radius and have distinct positions. Use a circle for
a full turn. As with a line, `---` gives the arc a dashed stroke.

Use the optional `.sweep` driving dimension when an angle should locate an
endpoint. This sketch fixes the start and center. The quarter-turn places
`B` at `(0, 10)`.

```geomera
sketch rounded_corner
    point A, B
    construction point O
    arc Corner = A -- B around O
    constrain
        O = origin
        A = (10, 0)
        Corner.sweep = -90
```

Circular sweep values use the source angle convention. Negative values
turn counterclockwise. A hard positive sweep selects a clockwise turn
and overrides the default. For example, `Corner.sweep = 90` places `B` at
`(0, -10)`. The [rounded slot](../examples/rounded-slot.geom) uses endpoints
and centers to define its arcs without sweep constraints.

### Lines and arcs from guides

A guided declaration creates a new path between named points. The guide can
be declared later in the sketch. Mark it as construction geometry when only
the new path should appear in the profile.

```geomera
sketch guide_spans
    point A, B, P, Q, R
    construction line Guide = A -- B
    line Trimmed = Guide from P to Q
    line Extended = Guide from Q to R
    constrain
        Guide = (0, 0) -- (10, 0)
        P.x = 2
        Q.x = 7
        R.x = 18
```

`Trimmed` runs from x = 2 to x = 7. `Extended` runs from x = 7 to
x = 18, past the guide's end. Each endpoint lies on the supporting line.
The order after `from` and `to` sets the new line's direction.

For arcs, the guide supplies the center, radius, and sweep direction.
The endpoints can be anywhere on the supporting circle. In this sketch,
`Guide` runs counterclockwise from `A` to `B`. The new arc starts at
`A`, passes through `B`, and ends at `C`.

```geomera
sketch extension
    point O, A, B, C
    construction arc Guide = A -- B around O
    arc Extended = Guide from A to C
    constrain
        O = origin
        A = (10, 0)
        B = (0, 10)
        C = (-10, 0)
```

Set `C = (6, 8)` to trim the guide before `B`. Add
`along Extended Guide` in `constrain` to require the entire arc to stay
within the guide’s sweep. Use `continue` when a separate arc should start
at the guide’s end. See [Extend an arc to a point](../examples/extend-arc-to-point.geom)
for the full-span declaration.

### Ellipses

`ellipse Bore = O axes A B` declares a full ellipse. `O` is its center and
`A` and `B` are the major and minor semiaxis tips. The two axes are
perpendicular and the major semiaxis must be at least as long as the minor
one. Drive or compare their lengths with `Bore.major` and `Bore.minor`.
`Bore.center` aliases `O`. Place points at the foci with `F = Bore.focus1`
toward the major tip and `G = Bore.focus2` on the opposite side.

`ellipse Rim = Bore from P to Q` uses a full ellipse as a guide and names
the trim's start and end points. Leave the sweep free to sample both
branches or use `Rim.sweep = -90` to choose a counterclockwise quarter
interval. The sweep is the angle in the ellipse's unit-circle parameter.
On an ellipse with semiaxes 4 and 2, a counterclockwise parameter turn of
45° from the major tip reaches `(2√2, √2)`, whose polar angle is about 26.6°.
Moving the minor tip to the other side of the major axis preserves the
curve and its sweep convention.

`on P Rim` checks the bounded trim including endpoints. `Rim.support`
opens the full ellipse to incidence and contact. Use `tangent Edge Rim at P`
or `angle(Edge, Rim, P) = 90` for contact at a named point. Mark the guide
as construction geometry when only its trim should appear in the profile.
[Full ellipse example](../examples/oblique-bore.geom) ·
[Trimmed ellipse example](../examples/elliptic-trim.geom)

### Parabolas and hyperbolas

A parabola names its vertex, focus, and two trim endpoints.
The axis points from the vertex to the focus. Use `.vertex` and `.focus`
as aliases for those points, and `.focal` for the distance between them.

```geomera
parabola Reflector = V focus F from P to Q
hyperbola Rim = O axes A B from P to Q
```

For the hyperbola, `O` is its center and `A` is the vertex of the selected
branch. `B` is the perpendicular conjugate semiaxis tip. It can lie on
either side of the transverse axis. `Rim.transverse` and `Rim.conjugate`
are the two semiaxis lengths. `F = Rim.focus1` places a point at the derived
focus toward the selected vertex, and `.focus2` selects the other focus.

The endpoints set the finite interval and its traversal direction.
`.support` extends the interval along the same branch. For a hyperbola,
it never selects the branch opposite the declared vertex. Both curves
support bounded incidence, contact angles and tangency at a named point.

[Parabolic reflector example](../examples/parabolic-reflector.geom) ·
[Hyperbolic section example](../examples/hyperbolic-section.geom)

### Splines

```geomera
spline Belt = controls A, B, C, D
spline Rim = controls P, Q, R degree 2 weights 1, 0.7071067811865476, 1 knots 0, 0, 0, 1, 1, 1
```

The four-control shorthand is a clamped cubic Bézier on `[0,1]`. The
first and last controls are its endpoints. The middle controls shape the
curve and need not lie on it. A rational declaration supplies a degree
from 1 to 8, one positive unitless weight per control, and
`controls + degree + 1` nondecreasing knots. Clamp both ends and keep
interior knot multiplicity at most the degree. Degree, weights, and knots accept unitless constant expressions. Multiplying all weights by the same
positive value preserves the curve.

`on P Belt` places a point on the bounded spline. `on P Belt at 0.5`
selects an authored knot parameter, including on a trim. Use
`spline Trim = Belt from P to Q` for a finite interval in either direction.
`Trim.support` restores the guide's finite interval. A trim endpoint at an
ambiguous self-intersection is diagnosed. Repeating the first control as
the last closes a spline for profile use.

`smooth First Next tangent` joins `First.end` to `Next.start` with matching
oriented tangents. Use `derivative` to match the full first derivatives in
authored knot units, or `curvature` to match tangent direction and signed
curvature. The joint derivatives must be nonzero. At a repeated knot on
a trim endpoint, use the derivative from inside the retained interval.

[Cubic transition example](../examples/cubic-transition.geom) ·
[Rational quarter-circle example](../examples/rational-quarter-circle.geom)

## Hard constraints

| Entry within `constrain` | Effect |
| --- | --- |
| `A = origin` or `A = (3, -2)` | Fix the coordinates of a point. |
| `horizontal AB` or `vertical AB` | Align the segment with a sketch axis. |
| `parallel AB CD` or `perpendicular AB BC` | Constrain the segment directions. |
| `AB.length = 80` | Set a segment length. |
| `AB.length >= 80` | Set a lower bound on a segment length. |
| `H.center = A` | Center a circle on a point. |
| `H.center = midpoint(A, C)` | Center a circle halfway between two points. |
| `H.diameter = 10` | Set a circle diameter. |

### Placement and connectivity

A point reference is a point name, `origin`, a path's `.start` or `.end` where
it has named endpoints, or a circle or arc's `.center`. Arc point references
and line endpoint references resolve to their declared points. The built-in `origin`
always denotes `(0, 0)`.

| Entry | Effect |
| --- | --- |
| `A = BC.start` | Give the point references the same position. A hard coincidence joins line and arc endpoints in profile detection. |
| `H.center = Cap.center` | Give the circle and arc the same center. |
| `M = midpoint(AB.start, AB.end)` | Place a point reference halfway between two point references. |
| `M = midpoint(Cap)` | Place `M` halfway along the arc's sweep. |
| `on P AB.support` | Place `P` on the infinite supporting line of `AB`. |
| `on P AB` | Place `P` between the endpoints of `AB`, including the endpoints. |
| `on P H` | Place `P` on the circumference. |
| `on P Cap` or `on P Cap.support` | Place `P` on the bounded arc or anywhere on its supporting circle. Arc endpoints belong to the bounded arc. |
| `on P X` or `on P Y` | Place `P` on a sketch axis. Two `on` constraints can locate an intersection. |
| `horizontal A B` or `vertical A B` | Give two point references equal Y or X coordinates. |
| `P.x = 5` or `P.y = -3` | Fix one coordinate relative to the origin. |
| `collinear AB CD` or `collinear A B C` | Put the two segments or the three points on one supporting line. |
| `symmetric A B about AB` | Reflect `A` across the supporting line of `AB` to get `B`. The mirror can also be `X` or `Y`. |
| `symmetric A B around M` | Place `M` halfway between `A` and `B` with central symmetry. |
| `symmetric AB CD about X reversed` | Mirror one segment onto the other. The default matches start to start and end to end. `reversed` exchanges the second segment's endpoints. Segment symmetry also accepts `around M`. |
| `symmetric Cap Other about X` | Mirror two arcs, including their centers. A mirror flips their directions. Central symmetry with `around M` preserves their directions. Adding `reversed` exchanges the second arc's endpoints and flips the required direction. |

Declare `point P = intersection(Edge, Cap)` to place a new point on both
operands. This adds the same hard constraints as `on P Edge` and `on P Cap`.
Operands can refer forward and use the same bounded geometry and axes as
`on`. Use `.support` on either operand to select a line extension or an
arc's full circle. Multiple crossings can yield separate solution branches.
Use `construction point` to hide the point by default.
[Trim with guides](../examples/trim-with-guides.geom)

Declare `point Hit = extended(Guide, Boundary)` to find the first hit past
the end of a line or arc. A line extends along its forward ray. An arc follows
its supporting circle in the same direction up to and including its own start.
A named point target must lie on that continuation. For a bounded segment,
arc, or circle target, use the first isolated hit in the guide's direction.
Hits at target endpoints and grazing contacts count. Skip a hit at the guide
end. An overlap gives an error because it contains a span of hits. Use bare
path names for bounded targets. The nearest hit is computed for each solved
guide and target configuration.
[Extend to a point](../examples/extend-to-point.geom) ·
[Extend to a path](../examples/extend-to-path.geom)

Use `continue Tail Guide` to join a line or arc tail to the end of a guide of
the same kind. The tail shares the guide's direction. For arcs it also shares
the center and radius, and its sweep fits within the remaining portion of the
circle. You can omit the tail's `around CENTER` when a single guide supplies
the center.
[Extend an arc to a path](../examples/extend-arc-to-path.geom)

Use `along KeptLine LineGuide` or `along KeptArc ArcGuide` to keep a path
on a contiguous portion of a bounded guide of the same kind. The start and
end must lie on the guide in its direction of travel. The guide's endpoints
are included, so the kept path can also span the entire guide.

Add `along` to an arc declared with `from … to …` when its endpoints
must stay inside the guide’s sweep. Arcs related by `along` share a center
and radius. An arc with an omitted center takes
the center from its single guide. Guide declarations and their constraints
can appear later in the sketch, including through a chain of guides.
Use `around Center` when specifying a center or applying multiple guides.
An explicit center must coincide with the guide's center.
[Trim with guides](../examples/trim-with-guides.geom)

### Dimensions and angles

Lengths and distances use sketch units. Projection follows the named line
from start to end, or the positive direction of `X` or `Y`.
Angles are in degrees, clockwise when positive and counterclockwise when negative.
They run from the first direction to the second.
Use `angle(X, Edge)` to measure a bearing from the positive X axis.

Read `Edge.length` as the length along the line or circular arc. Properties such as
`Corner.radius` and `Corner.sweep` refer to a single entity. Use a call
with comma-separated operands for a measurement involving multiple references. `distance(A, B)`
measures unsigned point-to-point distance. `offset(P, Edge)` measures
signed perpendicular distance, with the left side of `Edge` positive.
`projection(A, B, Edge)` measures the signed component from `A` to
`B` along the direction of `Edge`. Both signed forms also accept `X` or `Y`.

| Entry | Effect |
| --- | --- |
| `distance(A, B) = 10` or `distance(origin, A) = 10` | Set a point-to-point or point-to-origin distance. A zero target matches both coordinates. Use point equality to join topology. |
| `offset(P, AB) = -5` | Set signed perpendicular distance from the supporting line of `AB` to `P`. The left side of the directed line is positive. |
| `projection(A, B, X) = -5` | Set the signed projection of `B - A`. Use `Y` or a named line for other directions. |
| `AB.length = CD.length` | Set two lengths equal. The same comparison works for distances, radii, and diameters. |
| `AB.length = 2*CD.length+5` | Compare one measurement with a scaled or offset measurement. Spaces around `*`, `+`, and `-` are optional. The multiplier has no units. |
| `H.radius = 5` or `H.radius = Cap.radius` | Set a radius or relate circle and arc radii. The `.diameter` property uses the same comparison form. |
| `Cap.sweep = -90` or `Cap.sweep = 90` | Drive a counterclockwise or clockwise quarter turn. The magnitude must be strictly between 0 and 360 degrees. |
| `Cap.length = 2 * AB.length` | Compare the length along the curved arc with a segment or another arc. Use `distance(Cap.start, Cap.end)` to measure the chord. |
| `angle(X, AB) = 30` or `angle(AB, CD) = -45` | Set the bearing or angle between directions. Use 0° for the same heading and 180° for opposite headings. |
| `angle(AB, CD) = angle(EF, GH)` | Require two directed angles to agree. |

A length target has one of two forms.

| Target | How it is evaluated |
| --- | --- |
| `(width + 2 mm) / 2` | A unit-checked expression evaluated before solving. Here `width` is declared with length units, as in `param width = 4 cm`. |
| `scale * CD.length + 5 mm` | One geometric measurement evaluated during solving, with an optional multiplier and offset. The multiplier is a single unitless number or parameter name. The offset is a length expression evaluated before solving. |

For example, `AB.length = 2e0 * CD.length - 1e-3` uses scientific
notation in both positions. A sum such as `CD.length + EF.length`
requires two geometric measurements and is outside the target grammar.

#### Bounds

Use `>=` and `<=` on lengths, distances, offsets, projections, radii, diameters,
and gaps. Write both rows to give a measurement a range. Bounds accept
unit-checked parameter expressions and the same measured comparisons as
length equality. Meeting a bound leaves the local equality degrees of
freedom unchanged. A gap between two lines still requires parallel lines.

```geomera
Rail.length >= minimum
Rail.length <= 24
gap(Rail, Hole, left) >= 3
```

`left P of Rail` and `right P of Rail` constrain a point to a half-plane of
the supporting line from its declared start to end. Points on the line
satisfy either side. Use a signed perpendicular distance bound to require
strict clearance, or bound a signed projection to order two points along
a direction. [Clearance and bounds example](../examples/clearance-bounds.geom)

Bearing and contact-angle bounds use the signed shortest turn in degrees,
with clockwise positive and opposite headings reported as +180°. A contact
angle bound still places the named point on both operands. For example,
`angle(Rail, Ramp, Joint) >= -45` limits the turn at the joint.

Arc sweep bounds use signed clockwise degrees. An explicit sign-selecting
bound can override the default direction, as in `Cap.sweep >= 0` for
clockwise travel. The range from `Cap.sweep >= -300` to
`Cap.sweep <= -240` selects a counterclockwise major arc. Use `before P Q on Cap` to put both points on the bounded
arc in that order from its start toward its end. Equal positions fail
the order condition, even when the points have distinct names. The solver
requires an angular separation of at least `1e-8` radians within tolerance.
[Ordered arc example](../examples/ordered-arc.geom)

#### Named parameters

Use `param` in the sketch body to name a constant expression. Reuse the
value in geometry, constraint targets, and drawing settings.

```geomera
sketch bearing
    param bore = width/4
    param width = 40
    point A, B
    line Edge = A -- B
    circle Hole
    constrain
        A = origin
        angle(X, Edge) = 0
        Edge.length = width
        Hole.center = midpoint(A, B)
        Hole.diameter = bore
```

A bare number takes its units from the target. In this sketch, both
`width` and `bore` are used as lengths in millimeters. To declare a length
in a specific unit, write `param width = 4 cm`. The parser converts it to
the sketch's units. For an angle, write `param turn = 90 deg`. A typed
length cannot drive an angle, and a typed angle cannot drive a length.

Every field that takes a known number accepts a constant expression.
Use unary signs, `+`, `-`, `*`, `/`, parentheses, parameter names, and
number literals with optional units. Multiplication and division happen first. Spaces
around operators are optional. Add and subtract values with matching unit
types. For example, subtract `2 mm` from `4 cm`, or `2` from `40`.
Multiply a length or angle by a unitless factor. Dividing values with
matching units gives a unitless ratio. A linear target can use one geometric measurement with an optional
unitless factor and length offset, as in
`Edge.length = (count + 1) * Guide.length + margin / 2`.

Parameters can refer to other parameters anywhere in the sketch. The
parser reports unknown names and cycles even in unused definitions.
Parameter expressions use known values before solving. Use measurement
comparisons such as `AB.length = CD.length` for relationships that depend
on solved geometry. The comma in a coordinate pair separates its two length expressions.
After a complete expression, keywords such as `triangular`, `spacing`,
and `weights` can introduce the next clause. A word required as an
arithmetic operand is a parameter name even if it also names an option.
[Parametric plate example](../examples/parametric-plate.geom)

For sketches written with the earlier angle convention, negate literal
angles and sweeps to preserve their turns. Remove the old `clockwise`
suffix from arc declarations and use a positive sweep to select that turn.
If a sketch previously relied on the solver choosing either arc between fixed
endpoints, order the endpoints for the desired counterclockwise arc or specify
an explicit clockwise sweep. Add `along` if a guided arc relied on the guide’s
endpoints bounding its travel.

### Named reference measurements

Declare a reference in the sketch body to read a value from the selected
solution. Constants and parameters can drive dimensions. References get
their value after the solve and cannot be used as driving targets.

```geomera
reference span = Base.length
reference material = area(Base)
reference boundary = perimeter(Base)
```

Reference values are included in the solve report and CAD sketch JSON,
even when dimensions are hidden. Lengths use sketch units, areas use
square sketch units, and angles use clockwise degrees. For profile
measurements, name a path on the outer boundary. Area subtracts holes,
and perimeter includes their boundaries. The value is unavailable when
that path belongs to no closed material profile in the selected solution.

Named references also accept `reference clearance = offset(P, Rail)`
and `reference reach = projection(A, B, X)`.

Use `dimension (span) below` in the render block to draw the reference span
in parentheses. Named references never edit a driving target. Measurements
without graphical notation, such as profile area, are available in the
solve report. [Reference measurements example](../examples/reference-measurements.geom)

### Contact and clearance

| Entry | Effect |
| --- | --- |
| `angle(AB, Cap, P) = 90` | Put `P` on both entities and set a clockwise quarter turn from the line's direction to the arc tangent at `P`. The arc tangent follows its solved sweep. A circle's tangent is counterclockwise. A line refers to its bounded segment. |
| `tangent AB H` | Make a circle tangent to a line segment on either side. |
| `tangent AB H left at P` | Require the circle center on the left of AB and name the contact point. `right` selects the opposite side. Both qualifiers are optional. |
| `tangent AB.support H` | Allow contact anywhere on the supporting line. |
| `tangent Cap H external` or `tangent Cap H internal` | Select round-curve contact with center distance equal to the radii sum or difference. For internal contact, the first supporting circle encloses the second. Use `at Cap.start` or `at P` for a specific contact point. |
| `gap(AB, CD) = -3` | Make two supporting lines parallel and set the signed offset of CD from AB. Left of AB is positive. |
| `gap(AB, H, right) = 3` | Set the clearance between the supporting line and the circle. The optional side limits the circle center to that half-plane. Zero is contact and negative clearance crosses the line. |
| `gap(H, J, external) = 3` or `gap(H, J, internal) = 3` | Set the boundary clearance in the selected configuration. External clearance is center distance minus both radii. Internal clearance is the first radius minus the second radius and the center distance. |

Tangency accepts arcs with lines, other arcs, or circles. It checks each
bounded operand at the contact. Apply `.support` to each operand that may
extend, as in `tangent AB.support Cap.support`. The same suffix works with
a contact angle. Clearance with an arc uses the same
signed rules as clearance with a circle. Its normal or center-line witness
must fall on the arc's sweep. `gap(AB, Cap.support) = 3` uses the supporting
circle directly. Clearance with a line uses the line's supporting direction.

To update a sketch that used the `supporting` qualifier, attach `.support`
to each operand that should extend. For example, rewrite
`on P supporting Rail` as `on P Rail.support` and
`tangent supporting Rail Cap` as `tangent Rail.support Cap.support`.

### Refraction

```geomera
refract Incoming Outgoing at Hit across Surface ratio 1.5
```

Each ray travels from its declared start to end. The incoming line ends
at `Hit` and the outgoing line starts there. Both cross the straight
interface. Its own endpoint order is immaterial. Use `Surface.support`
to allow contact beyond the finite segment.

The ratio is the outgoing refractive index divided by the incoming index.
For example, an incoming ray with a signed tangential direction component
of 0.6 has an outgoing component of 0.4 at a ratio of 1.5. Reverse both
rays and use the reciprocal ratio to reverse the relation. A grazing ray
or total internal reflection has no transmitted solution.
[Oblique refraction example](../examples/refraction.geom)

### Fixed entities and rigid groups

Assign coordinates inside `constrain` to fix an entity's defining geometry.
Coordinates and radii take length expressions.

| Assignment | Geometry it fixes |
| --- | --- |
| `A = (0, 0)` | A point's position. |
| `AB = (0, 0) -- (5, 0)` | A line's endpoints in declaration order. |
| `H = (2, 3) radius 1` | A circle's center and radius. |
| `Cap = (4, 0) -- (0, 4) around (0, 0)` | An arc's endpoints and center. |

Use endpoint order to select the counterclockwise arc. A signed sweep can
specify a clockwise turn or drive an endpoint that is free to move.

Use a `rigid` block inside `constrain` to describe a shape in its own
reference pose. The group moves and rotates as one shape, preserving point
distances and handedness. For a line, give its two
points or endpoint references. For a whole circle, give its center and
radius or diameter. For an arc, give its start, end, and center references.

```geomera
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle(X, AB) = -30
```

The assignments inside `rigid` describe only the reference pose. `A = origin`
and `angle(X, AB) = -30` outside the block place it on the sketch plane.
See the complete [rigid bracket example](../examples/rigid-bracket.geom).

### Disabled constraints

Prefix a constraint with `disabled` to keep it in the source while you
try another configuration. This also works with `prefer` and whole
`rigid` groups.

```geomera
disabled Rail.length = 80
disabled prefer P = (12, 8)
```

Operands and units still need to be valid. A disabled row stays available
for source selection and CAD JSON, with no effect on geometry, profile
connectivity, snapping, or dimension targets.

## Soft constraints

Prefix any constraint with `prefer` to make it soft. For example, adding
`prefer C = (80, 40)` to the [bracket](../examples/bracket.geom) favors the
branch extending right and up from the origin. Preferences can also place
entities where hard constraints leave room for movement.

## Rendering

Without dimension rows, annotations are off by default. Construction
geometry is also off by default.
Each switch applies to the whole sketch. Repeating a switch with the same
value is allowed. Opposing values are an error, even in separate blocks.

| Entry within `render` | Effect |
| --- | --- |
| `dimensions on` | Show line lengths with dimension lines and arrowheads, and show arc radii and circle diameters with leaders. |
| `construction on` | Show construction entities. A visible line or arc uses its endpoints even when those points are construction geometry. |

Add `dimension` rows to show a specific set of measurements. Rows turn on
that set automatically. Use `dimensions off` to hide the set temporarily.

```geomera
    render
        dimension Top.length above
        dimension Bottom.length below
        dimension Right.radius
        dimension Left.radius
```

These rows apply to the [rounded slot](../examples/rounded-slot.geom).
Linear annotations accept line lengths, point-to-point distances, signed
offsets such as `dimension offset(P, Rail) left`, and projections such
as `dimension projection(A, B, X) above`. A bare row uses automatic
placement. Use `above`, `below`, `left`, or `right` to choose the side
of the span in drawing coordinates.
With only a side, placement is automatic when that side is parallel to the
span. Add a positive length expression after the side to fix the perpendicular
offset, as in `dimension Top.length above margin + 2 mm`. A projected span
uses the line through its first point parallel to the named axis as the
offset datum. A fixed annotation needs a span direction and a side that
selects one of its normals. A zero projected span can still use its named
direction. See [fixed dimensions](../examples/fixed-dimensions.geom).
Properties such as `dimension Hole.diameter` use automatic leaders. To
show a diameter across a section, use `dimension diameter(Lower, Upper)`
or `dimension diameter(Lower, Upper, Y)` to project the span. These rows use linear dimension
lines and display an unsigned `Ø` value. A projected row keeps the same
first-point placement datum as a projected distance. Use opposite points
of the section feature as the operands.
[Stepped section example](../examples/stepped-section.geom)

Use `dimension angle(X, Top)`
for the bearing of a line from the positive X axis, or
`dimension angle(Top, Bottom)` for the turn between two line directions.
The shortest signed turn is positive clockwise and negative
counterclockwise. Opposite directions display as 180°. Use
`dimension Right.sweep` for the arc's full directed sweep, including turns
larger than 180°. Use `dimension angle(Edge, Cap, P)` to draw the angle
between the line direction and the arc tangent at `P`. A circle's tangent
runs counterclockwise. An arc's tangent follows its solved sweep.
The contact dimension appears on branches where `P` lies on both operands.
Use `Edge.support` or `Cap.support` to measure beyond a segment or arc on
its supporting line or circle. See the [contact angle example](../examples/contact-angle.geom).
Angular rows use automatic placement. Annotations add no constraints.
An explicit row shows the solved measurement by default. When exactly one
dimensional constraint matches, it shows the target and also shows the
measurement if the two differ. An expression target uses the selected
solution. See [dimension targets](../examples/dimension-targets.geom).
Explicit rows can measure hidden construction geometry. Automatic
dimensions follow the visibility of the underlying entities.

### Drafting strokes

Use `centerline A B` under `render` to draw a long–short stroke between
two point references. These can be named points, endpoints such as
`Edge.start`, centers such as `Hole.center`, or `origin`. When the
points coincide on a solution branch, the stroke is omitted there.
Use `centermark Hole` to draw a small cross at a circle or arc center.
Both rows can reference hidden construction geometry. They add no
constraints or profile edges.
Use `cutline B Bottom Top left` for a cutting-plane indicator with label
`B` repeated at each end. The arrows point left of the direction from
`Bottom` to `Top`. Use `right` for the opposite view. This adds drawing
notation without generating a section view.
[Drafting marks example](../examples/drafting-marks.geom)

### Section hatching

Use a `hatch` row under `render` to mark a material profile. Name a path on
its outer boundary. Hatching follows that boundary and leaves enclosed
holes clear. Select a nested island
separately if it also represents material.

```geomera
    render
        hatch Wall
        hatch Flange angle -45 deg spacing pitch / 2
```

The default is 45° clockwise and 2 mm of perpendicular spacing, converted
to sketch units. Give `angle` an angle expression and `spacing` a positive
length expression. Bare values use degrees and sketch units, respectively.
Either setting can be omitted, and the settings may appear in either
order. Hatching follows the selected solution branch and adds no solver
constraints. The [section hatching example](../examples/section-hatching.geom)
shows a profile with a recess, a bore, and an unhatched nested island.

See [topology](solver.md#topology) for how connected paths and nested
boundaries become profiles.
