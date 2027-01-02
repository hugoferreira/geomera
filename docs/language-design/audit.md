# Sketch grammar audit

This records the parser at `7802f4a`. The current arc rule comes from that
revision. Circular arcs default to counterclockwise, source angles are
clockwise-positive, and a hard sweep can choose the opposite direction.

## Baseline grammar

`NAME` is a contextual ASCII identifier. `X` and `Y` are reserved throughout. `origin` is reserved for body names
and accepted as a sketch name. Entities, parameters and references share a
namespace.
EOL terminates a statement. Indentation delimits blocks. Brackets mean
optional syntax, braces mean repetition, and quoted text is literal.
Typed operand names describe validation after declarations have been collected.
The rational spline degree resolves to a unitless integer from 1 to 8.

```ebnf
document   = "sketch" NAME INDENT { body EOL } DEDENT
body       = "units" ("mm" | "cm" | "m" | "in")
           | "grid" positive-number ["square" | "triangular" | "hexagonal"]
           | "param" NAME "=" scalar | "reference" NAME "=" reference
           | ["construction"] entity
           | "constrain" INDENT { constraint EOL } DEDENT
           | "render" INDENT { render EOL } DEDENT
entity     = "point" names
           | "point" NAME "=" ("intersection" "(" locus "," locus ")"
                              | "extended" "(" line-or-arc "," extension-target ")")
           | "circle" names
           | "line" NAME "=" (NAME stroke NAME | guided)
           | "arc" NAME "=" (NAME stroke NAME ["around" NAME] | guided)
           | "ellipse" NAME "=" (frame | guided)
           | "hyperbola" NAME "=" frame interval
           | "parabola" NAME "=" NAME "focus" NAME interval
           | "spline" NAME "=" (guided | "controls" names
                                      ["degree" scalar-atom "weights" values "knots" values])
names      = NAME { "," NAME }
values     = signed-atom { "," signed-atom }
frame      = NAME "axes" NAME NAME
guided     = NAME interval
interval   = "from" NAME "to" NAME
stroke     = "--" | "---"
point      = NAME | "origin" | NAME "." ("start" | "end" | "center" | "vertex" | "focus")
locus      = NAME ["." "support"] | "X" | "Y"
direction  = line-name | "X" | "Y"
scalar     = term { ("+" | "-") term }
term       = unary { ("*" | "/") unary }
unary      = ("+" | "-") unary | number [unit] | NAME | "(" scalar ")"
unit       = "mm" | "cm" | "m" | "in" | "deg"
linear     = "length" line-or-arc
           | NAME "." ("radius" | "diameter" | "major" | "minor" | "focal" | "transverse" | "conjugate")
           | "distance" point [point-or-direction]
           | ("projection" | "distance") point point "along" direction
           | "offset" point "from" direction
angle      = "angle" (direction [direction] | locus locus "at" point)
sweep      = NAME "." "sweep"
coordinate = point "." ("x" | "y")
diameter   = "diameter" point point ["along" direction]
clearance  = "gap" locus locus [branch]
branch     = "left" | "right" | "external" | "internal"
reference  = linear | angle | sweep | diameter | ("area" | "perimeter") outer-path
target     = scalar | [scalar-atom "*"] linear [("+" | "-") scalar]
comparison = "=" | ">=" | "<="
constraint = ["disabled"] ["prefer"] (relation | rigid)
relation   = linear comparison target
           | clearance "=" scalar | clearance (">=" | "<=") target
           | angle ("=" (scalar | ordinary-angle) | (">=" | "<=") scalar)
           | sweep comparison scalar | coordinate "=" scalar
           | point "=" (point | tuple | "midpoint" "(" (point "," point | arc-name) ")"
                      | NAME "." ("focus1" | "focus2"))
           | path-name "=" fixed-pose
           | ("horizontal" | "vertical") (line-name | point point)
           | ("parallel" | "perpendicular") line-name line-name
           | "collinear" (line-name line-name | point point point)
           | "on" point locus ["at" scalar]
           | "snap" point { "," point }
           | ("along" | "continue") line-or-arc line-or-arc
           | "tangent" locus locus [branch] ["at" point]
           | "symmetric" (point point | line-name line-name | arc-name arc-name)
                         ("about" direction | "around" point) ["reversed"]
           | ("left" | "right") point "of" direction
           | "before" point point "on" arc-name
           | "smooth" spline-name spline-name ("tangent" | "derivative" | "curvature")
           | "refract" line-name line-name "at" point "across" locus "ratio" scalar
rigid      = "rigid" INDENT { (point "=" tuple | circle-size "=" scalar-atom) EOL } DEDENT
tuple      = "(" scalar-atom "," scalar-atom ")"
fixed-pose = tuple "--" tuple ["around" tuple] | tuple "radius" scalar-atom
render     = ("dimensions" | "construction") ("on" | "off")
           | "dimension" (graphical-measure | reference-name)
                         [("above" | "below" | "left" | "right") [positive-number]]
           | "hatch" outer-path { ("angle" | "spacing") signed-number }
           | "centerline" point point | "centermark" round-path
           | "cutline" NAME point point ("left" | "right")
```

`scalar-atom` is a bare number or a named parameter. The explicit spline
lists also accept a detached sign before a numeric value. A graphical
measurement is a supported linear measure, a point-span diameter, a
directional or contact angle, or a circular sweep. Property and operation
availability depends on the entity and statement. For example, an
elliptical sweep can be a named reference and an equality target. Its
parameter angle has no graphical arc-sweep annotation. A circle or arc
radius/diameter leader and angular annotation use automatic placement.
The baseline direct dimension parser requires both distance operands.
A one-point distance works through a named reference.
Spline incidence with `at` takes an authored knot parameter. Tangency
and gap validate operand pairs and their branch options. Only a fixed
circle size appears in a rigid group, together with its center.

## Findings by family

| Family | Inconsistency | Distinction the grammar must carry |
| --- | --- | --- |
| Measurements | A single entity uses both prefix `length Path` and properties. Multi-operand measurements alternate between positional tokens, `from`, `along`, `at` and unlabelled branch suffixes. The render parser repeats measure arities. | Unsigned distance, left-positive offset, directed projection, shortest turn, full sweep and clearance have different mathematical domains. |
| Distance | One point means distance from origin. A line or axis as second operand changes the result to signed offset. A third qualifier changes it to projection. Explicit forms already exist for all three. | A diameter annotation uses unsigned notation but retains the original projected datum. It cannot be migrated to an absolute-valued driving projection. |
| Construction | Point/circle declarations share a list form. Explicit paths name anchors and use five surface templates. Derived points and midpoint placement already use calls. Implicit-center arcs defer center resolution to a relation. | Named endpoints give topological identity. A circle adds free center/radius, a full ellipse requires an axis frame, a parabola requires a focus and endpoints, and a rational spline requires knot and weight data. |
| Guided paths | Four path types use the same interval words but parse and complete them separately. An arc interval follows the guide direction while an ellipse interval can choose either sweep branch. Line and arc intervals can exceed the bounded guide. | `along` requires a bounded contiguous span. `continue` joins at the guide end. `.support` changes the incidence locus. `intersection` finds feasible crossings and `extended` selects the first isolated forward hit. |
| Relations | Equality fixes, connects, or drives according to its typed operands. Predicates use prefix words, with clauses when the order alone is insufficient. `left P of Rail` and `offset P from Rail >= 0` express the same signed half-plane. `intersection` provides two hard incidences plus a declaration. | Moving a declaration-derived constraint to the end of a block can affect source diagnostics and sampled order. Fixed path poses and rigid groups differ in whether the coordinates move together. |
| Expression phases | A dimensional target uses one measured linear operand plus optional scale and offset. Parameters use arithmetic but geometry cannot be read there. Angles compare to a scalar or another ordinary angle. Coordinates and sweeps have specialized drive rules. | Preserve unit checking and evaluation phase, as well as equality, bounds, preference and disabled behavior. |
| Presentation | Construction is an entity role and also a visibility switch. Dashing is encoded by the endpoint connector. Dimension placement and hatching settings each use their own tail. | Construction excludes paths from profiles. Stroke style does not. Placement is a drawing choice, and hatch settings control clipped strokes without adding constraints. |

## Investigation of existing tooling

`src/syntax.rs` owns the tokenizer and spellings. Statement keyword roles,
declaration operand completion and constraint operand completion each
recognize parts of the grammar separately. `parser/relations/annotations.rs`
duplicates the linear operand lengths before splitting placement. The
parser resolves forward names before lowering constraints. `src/source_map.rs`
maps authored rows and targets to dimensions and point positions. This
makes a spelling change possible without changing the typed IR or editing
coordinates in a reconstructed string.

[ADR 0001](../adr/0001-shared-typed-sketch-library.md) establishes the
shared library boundary. [ADR 0006](../adr/0006-planar-sketch-constraint-coverage.md)
documents the solver distinctions. [ADR 0007](../adr/0007-linked-source-and-canvas-editing.md)
and [ADR 0010](../adr/0010-graphical-dimensions.md) require source-linked
editing. [ADR 0003](../adr/0003-profile-topology-and-cad-exchange.md) and
[ADR 0011](../adr/0011-section-hatching.md) establish the topology and
drawing boundary. [ADR 0013](../adr/0013-grid-constraints-and-editor-snapping.md)
separates grid declaration from grid membership.

The development baseline used the locked default suite. Every checked-in
example was also solved and exported as SVG, DXF and CAD sketch JSON before
the migration.
