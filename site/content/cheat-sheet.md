reference/cheat-sheet/
Reference
development
Language cheat sheet
A compact reference for current sketch source. Print this page for a working copy.

## Document shape

```geomera
sketch plate
    units mm
    param width = 60 mm
    point A = origin
    point B
    line Edge = A -- B
    constrain
        angle(X, Edge) = 0
        Edge.length = width
    render
        dimension Edge.length below
```

Source angles are clockwise-positive. The y-up sketch plane uses
`origin`, `X`, and `Y`. The default length unit is `mm`. Use spaces
for indentation and `#` for comments. Names are case sensitive. A known
number accepts a constant expression of the appropriate unit type.

## Declare and connect

| Write | Meaning |
| --- | --- |
| `point A, B` · `line AB = A -- B` | Points and their finite segment. |
| `circle H` · `arc Cap = A -- B around O` | Circle and circular arc. |
| `ellipse Rim = O axes U V` · `spline Path = controls A, B, C, D` | An ellipse and a cubic spline. |
| `construction line Axis = A --- B` | A dashed guide excluded from profile boundaries. |
| `P = A` · `point M = midpoint(A, B)` | Hard coincidence and named midpoint placement. |
| `on P AB` · `on P AB.support` | Bounded incidence and supporting-line incidence. |
| `point P = intersection(AB, H)` | A point on both bounded paths. |

## Constrain and measure

| Write | Meaning |
| --- | --- |
| `A = (width / 2, 0)` · `P.y = 5` | Fix two coordinates or one coordinate. |
| `horizontal AB` · `parallel AB CD` · `perpendicular AB CD` | Align path directions. |
| `symmetric A B about Y` | Reflect A and B across the Y axis. |
| `tangent AB H left at P` · `tangent H J internal` | Contact with a side, point or circle branch. |
| `Edge.length = width` · `H.diameter >= 10` | Drive a measurement or give it a lower bound. |
| `distance(A, B)` · `offset(P, AB)` · `projection(A, B, X)` | Unsigned span, signed left offset, and signed projection. |
| `angle(X, AB)` · `Cap.sweep` | A direction from +X and a full signed arc sweep. |
| `gap(AB, H, right)` · `area(AB)` · `perimeter(AB)` | Clearance and profile measurements. |
| `prefer P.y = 4` · `disabled parallel AB CD` | Rank feasible solutions or exclude a typed relation. |
| `grid (0.5 cm) triangular` · `snap P` | Declare a grid in the sketch body and constrain a point in the constraint block. |

## Annotate and export

| Write | Meaning |
| --- | --- |
| `reference span = distance(A, B)` | Name a solved measurement in the sketch body. |
| `dimension (span) below` · `dimension H.diameter` | Annotate a named reference or a circle diameter in `render`. |
| `dimension Edge.length above 10 mm + 2 mm` | Put a dimension line at a fixed offset. |
| `centerline A B` · `centermark H` · `cutline B A C left` | Draw drafting marks. |
| `hatch Edge angle 45 deg spacing 5 mm / 2` | Hatch the profile selected by an outer boundary path. |
| `geomera export part.geom --format svg` | Write the SVG to stdout. |

[Full reference](/reference/) · [Formal grammar](/reference/grammar/) ·
[Properties](/reference/properties/) · [Constraints](/reference/constraints/)
