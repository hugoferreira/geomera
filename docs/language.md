# Sketch language

A document starts with `sketch NAME` at column 1. Indent the body and indent
the entries in `constrain` and `render` a second time. Use spaces. Entries
within a block use the same indentation. Blank lines and comments beginning
with `#` are ignored.

Names are case sensitive and start with an ASCII letter or underscore.
Subsequent characters can also include digits. All entities share one namespace.
References can point forward within the sketch.

`units mm`, `units cm`, `units m`, and `units in` set the document's
coordinate and dimension units. The default is `mm`. Values use decimal or
scientific notation without unit suffixes. The input magnitude is limited to
`1e9`, and dimensions must be at least `1e-6` in sketch units.

## Design principles

Write sketches for people to read and edit. Prefer short declarations and
relations that say what geometry should do. Use consistent syntax across
related operations and infer operand types from the declarations. Add a
qualifier only to express a meaningful choice, such as a supporting line or
a tangency branch. Keep solver and rendering details out of the sketch.

## Entities

| Declaration | Meaning |
| --- | --- |
| `point A, B` | Declare two points with initially unknown coordinates. |
| `line AB = A -- B` | Declare a segment with two distinct point names. Reusing a point name connects segments in the topology. |
| `line AB = A --- B` | Declare a segment with a dashed line style. It participates in constraints and profiles like `--`. |
| `circle H` | Declare a circle with unknown center and radius. Lists such as `circle H, J` also work. |
| `construction line Diagonal = A -- C` | Mark the line as construction geometry. The prefix also works with points and circles. |

Use `construction` on any entity declaration to mark it as construction
geometry. For example, `construction line Diagonal = A --- C` combines
construction visibility with an explicit dashed line style.

## Hard constraints

| Entry within `constrain` | Effect |
| --- | --- |
| `A = origin` or `A = (3, -2)` | Fix the coordinates of a point. |
| `horizontal AB` or `vertical AB` | Align the segment with a sketch axis. |
| `parallel AB CD` or `perpendicular AB BC` | Constrain the segment directions. |
| `length AB = 80` | Set a segment length. |
| `length AB >= 80` | Set a lower bound on a segment length. |
| `H.center = A` | Center a circle on a point. |
| `H.center = midpoint(A, C)` | Center a circle halfway between two points. |
| `H.diameter = 10` | Set a circle diameter. |

### Placement and connectivity

A point reference is a point name, `origin`, a line's `.start` or `.end`,
or a circle's `.center`. An endpoint reference resolves to its declared
point. The built-in `origin` reference is available when a point of that
name has not been declared. `A = origin` always fixes `A` at `(0, 0)`.

| Entry | Effect |
| --- | --- |
| `A = BC.start` | Give the point references the same position. A hard coincidence joins line endpoints in profile detection. |
| `H.center = J.center` | Give two circles the same center. |
| `M = midpoint(AB.start, AB.end)` | Place a point reference halfway between two point references. |
| `on P supporting AB` | Place `P` on the infinite supporting line of `AB`. |
| `on P AB` | Place `P` between the endpoints of `AB`, including the endpoints. |
| `on P H` | Place `P` on the circumference. |
| `on P x_axis` or `on P y_axis` | Place `P` on a sketch axis. Two `on` constraints can locate an intersection. |
| `horizontal A B` or `vertical A B` | Give two point references equal Y or X coordinates. |
| `P.x = 5` or `P.y = -3` | Fix one coordinate relative to the origin. |
| `collinear AB CD` or `collinear A B C` | Put the two segments or the three points on one supporting line. |
| `symmetric A B about AB` | Reflect `A` across the supporting line of `AB` to get `B`. The mirror can also be `x_axis` or `y_axis`. |
| `symmetric A B around M` | Place `M` halfway between `A` and `B` with central symmetry. |
| `symmetric AB CD about x_axis reversed` | Mirror one segment onto the other. The default matches start to start and end to end. `reversed` exchanges the second segment's endpoints. Segment symmetry also accepts `around M`. |

### Dimensions and angles

Lengths and distances use sketch units. Projection follows the named line
from start to end, or the positive direction of `x_axis` or `y_axis`.
A declared name takes precedence over a built-in axis name. Angles are
counterclockwise in degrees, from the first direction to the second.
With one direction, the first direction is the sketch's positive X axis.

| Entry | Effect |
| --- | --- |
| `distance A B = 10` or `distance A = 10` | Set a point-to-point or point-to-origin distance. A zero target matches both coordinates. Use point equality to join topology. |
| `distance P AB = -5` | Set signed perpendicular distance from the supporting line of `AB` to `P`. The left side of the directed line is positive. |
| `distance A B along x_axis = -5` | Set the signed projection of `B - A`. Use `y_axis` or a named line for other directions. |
| `length AB = length CD` | Set two lengths equal. The same comparison works for distances, radii, and diameters. |
| `length AB = 2 * length CD` or `length AB = length CD + 5` | Compare one measurement with a scaled or offset measurement. Put spaces around `*`, `+`, and `-`. The multiplier has no units. |
| `H.radius = 5` or `H.radius = J.radius` | Set a radius or relate it to another circle's radius. The `.diameter` property uses the same comparison form. |
| `angle AB = 30` or `angle AB CD = -45` | Set the bearing or angle between directions. Use 0° for the same heading and 180° for opposite headings. |
| `angle AB CD = angle EF GH` | Require two directed angles to agree. |

### Contact and clearance

| Entry | Effect |
| --- | --- |
| `angle AB H at P = 90` | Put `P` on both entities and set the directed angle between their tangents there. A circle's tangent is counterclockwise. A line refers to its bounded segment. |
| `tangent AB H` | Make a circle tangent to a line segment on either side. |
| `tangent AB H left at P` | Require the circle center on the left of AB and name the contact point. `right` selects the opposite side. Both qualifiers are optional. |
| `tangent supporting AB H` | Allow contact anywhere on the supporting line. |
| `tangent H J external` or `tangent H J internal` | Select circle contact with center distance equal to the radii sum or difference. For internal contact, the first circle encloses the second. Append `at P` to name the contact point. |
| `gap AB CD = -3` | Make two supporting lines parallel and set the signed offset of CD from AB. Left of AB is positive. |
| `gap AB H right = 3` | Set the clearance between the supporting line and the circle. The optional side limits the circle center to that half-plane. Zero is contact and negative clearance crosses the line. |
| `gap H J external = 3` or `gap H J internal = 3` | Set the boundary clearance in the selected configuration. External clearance is center distance minus both radii. Internal clearance is the first radius minus the second radius and the center distance. |

### Fixed entities and rigid groups

Use `fix AB = (0, 0) -- (5, 0)` to fix both endpoints in declaration order,
or `fix H = (2, 3) radius 1` to fix a circle's center and radius. A point
already accepts `A = (0, 0)`.

Use a `rigid` block inside `constrain` to describe a shape in its own
reference pose. The group moves and rotates as one shape, preserving point
distances and handedness. For a line, give its two
points or endpoint references. For a whole circle, give its center and
radius or diameter.

```geomera
    constrain
        rigid
            A = (0, 0)
            B = (20, 0)
            H.center = (10, 5)
            H.radius = 2
        A = origin
        angle AB = 30
```

The assignments inside `rigid` describe only the reference pose. `A = origin`
and `angle AB = 30` outside the block place it on the sketch plane.
See the complete [rigid bracket example](../examples/rigid-bracket.geom).

## Soft constraints

Prefix any constraint with `prefer` to make it soft. For example, adding
`prefer C = (80, 40)` to the [bracket](../examples/bracket.geom) favors the
branch extending right and up from the origin. Preferences can also place
entities where hard constraints leave room for movement.

## Rendering

Both render options default to `off`.

| Entry within `render` | Effect |
| --- | --- |
| `dimensions on` | Show computed lengths of visible segments and diameters of visible circles. |
| `construction on` | Show construction entities. A visible segment uses both endpoints even when one of them is a construction point. |

See [topology](solver.md#topology) for how connected lines and nested
boundaries become profiles.
