# Complete sketch comparison

## Baseline

The [parameterized bracket](../../../examples/parametric-bracket.geom) binds dimensions and uses a midpoint for the hole. Four directed edges name independent dimensions and define a closed profile.

## A. Shared scalars

```geomera
sketch plate
    units mm
    grid margin / 2
    param width = 8 cm
    param height = width / 2
    param margin = width / 10
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Hole
    constrain
        A = origin
        B = (width, 0)
        C = (width, height)
        D = (0, height)
        Hole.center = midpoint(A, C)
        Hole.diameter = width / 8
    render
        dimension Base.length below margin
        dimension Right.length right margin
        dimension Hole.diameter
        hatch Base angle 45 deg spacing margin / 4
```

## B. Named point placement

```geomera
sketch plate
    units mm
    grid margin / 2
    param width = 8 cm
    param height = width / 2
    param margin = width / 10
    point A = origin
    point B = (width, 0)
    point C = (width, height)
    point D = (0, height)
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Hole
    constrain
        Hole.center = midpoint(A, C)
        Hole.diameter = width / 8
    render
        dimension Base.length below margin
        dimension Right.length right margin
        dimension Hole.diameter
        hatch Base angle 45 deg spacing margin / 4
```

The same syntax accommodates forward geometry references. In this example the midpoint and intersection have separate names and source rows. Both can be selected on the canvas. A named point, unlike a bare tuple, can be a segment endpoint.

```geomera
sketch named_placements
    units cm
    point A = (-size, 0)
    point B = (size, 0)
    construction point M = midpoint(A, B)
    construction line at = A --- B
    point Hit = intersection(at, Ring)
    circle Ring
    constrain
        Ring = (0, 0) radius size / 2
        prefer Hit.x = size / 2
        disabled Hit = origin
    param size = 20 mm
```

The circle and dashed guide have two isolated intersections. Both satisfy
the hard constraints. The preference ranks the positive-X hit first.
The disabled placement has no effect, and the guide is omitted from the
drawing and profile boundary.


## C. Bindings and relations

This is a design sketch, using novel syntax to expose the costs of removing the specialized statements.

```text
sketch plate
    units mm
    param width = 8 cm
    param height = width / 2
    param margin = width / 10
    grid(spacing = margin / 2)
    point A = origin
    point B = (width, 0)
    point C = (width, height)
    point D = (0, height)
    path A -- Base -- B -- Right -- C -- Top -- D -- Left -- A
    circle Hole = circle(center = midpoint(A, C), diameter = width / 8)
    render
        dimension(Base.length, side = below, offset = margin)
        dimension(Right.length, side = right, offset = margin)
        dimension(Hole.diameter)
        hatch(Base, angle = 45 deg, spacing = margin / 4)
```

The chain alternates names playing two roles, and the circle initializer mixes construction with a hard size and a computed point. Retaining those forms would require rules for per-edge options and for identifying which nested operand owns a draggable source entity. Named arguments standardize punctuation but take longer to read in drafting clauses whose geometry is already clear.

## Gallery review

Each entry links to a complete baseline sketch. These sources remain valid under A and B. These are the effects considered on the complete geometry rather than changes contingent on isolated examples.

| Sketch | A and B | Pressure on C |
| --- | --- | --- |
| [Bracket](../../../examples/bracket.geom) | Keep directional alignment and independent edges. B can declare the anchor with the point. | A chain needs four addressable segments. |
| [Parametric bracket](../../../examples/parametric-bracket.geom) | Keep forward parameters, angle directions and hole midpoint. | A nested center must retain relation and editing identity. |
| [Rigid bracket](../../../examples/rigid-bracket.geom) | Arithmetic can scale a local reference pose. Keep its three free rigid motions until constrained. | An ordinary group would imply independent fixes. |
| [Slotted flange](../../../examples/slotted-flange.geom) | Keep mixed line and arc identity and ordered endpoints. | An alternating line chain would still need typed arc entries. |
| [Stepped section](../../../examples/stepped-section.geom) | B can move independently fixed corners to point rows. | Named chain remains necessary for dimensions. |
| [Trim with guides](../../../examples/trim-with-guides.geom) | Keep the distinction between derived intersections and bounded guide relations. | Nested intersections hide identities used by several paths. |
| [Extend arc to path](../../../examples/extend-arc-to-path.geom) | Keep first-forward selection and explicit continuation. | A bare intersection omits traversal from the guide's terminal point. |
| [Elliptic trim](../../../examples/elliptic-trim.geom) | Keep the parameter sweep and supporting ellipse explicit. | A generic arc constructor could confuse parameter angle with world angle. |
| [Rational quarter circle](../../../examples/rational-quarter-circle.geom) | Share scalar expressions across degree, weights, knots and incidence parameter. | Named arguments add little to already delimited lists. |
| [Cubic transition](../../../examples/cubic-transition.geom) | Keep tangent, derivative and curvature modes. | The order and sided derivative remain part of smoothness. |
| [Contact angle](../../../examples/contact-angle.geom) | Preserve explicit contact point and signed angle. | One generic orientation operation would conceal the required contact. |
| [Clearance bounds](../../../examples/clearance-bounds.geom) | Allow a computed factor in the existing affine target shape. | A general numeric comparison would imply new nonlinear targets. |
| [Reference measurements](../../../examples/reference-measurements.geom) | Named and inline measurements can share placement expressions. | A bare name needs a grammar role or an explicit namespace. |
| [Section hatching](../../../examples/section-hatching.geom) | Spacing and angle take the same scalar grammar as geometry. | Keyword arguments formalize two already distinguishable options. |
| [Triangular grid](../../../examples/triangular-grid.geom) | Arithmetic and units can set grid pitch. Snap remains a hard relation. | A grid constructor cannot encode hard membership by itself. |
| [Refraction](../../../examples/refraction.geom) | The ratio already accepts an expression. Keep clause roles. | Positional call operands obscure the incident point and interface. |
