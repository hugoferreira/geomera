# Sketch grammar

`NAME` is a contextual ASCII identifier. `X` and `Y` are reserved.
`origin` is reserved in the sketch body. EOL ends a row and indentation
delimits blocks. Brackets mean optional syntax and braces mean repetition.
Typed operands are validated once declarations have been collected.

```ebnf
document   = "sketch" NAME INDENT { body EOL } DEDENT
body       = "units" ("mm" | "cm" | "m" | "in")
           | "grid" scalar ["square" | "triangular" | "hexagonal"]
           | "param" NAME "=" scalar | "reference" NAME "=" reference
           | ["construction"] entity
           | "constrain" INDENT { constraint EOL } DEDENT
           | "render" INDENT { render EOL } DEDENT
entity     = "point" names
           | "point" NAME "=" (placement | "intersection" "(" locus "," locus ")"
                                        | "extended" "(" line-or-arc "," extension-target ")")
           | "circle" names
           | "line" NAME "=" (NAME stroke NAME | guided)
           | "arc" NAME "=" (NAME stroke NAME ["around" NAME] | guided)
           | "ellipse" NAME "=" (frame | guided)
           | "hyperbola" NAME "=" frame interval
           | "parabola" NAME "=" NAME "focus" NAME interval
           | "spline" NAME "=" (guided | "controls" names
                                      ["degree" scalar "weights" values "knots" values])
names      = NAME { "," NAME }
values     = scalar { "," scalar }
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
linear     = NAME "." ("length" | "radius" | "diameter" | "major" | "minor" | "focal" | "transverse" | "conjugate")
           | "distance" "(" point "," point ")"
           | "projection" "(" point "," point "," direction ")"
           | "offset" "(" point "," direction ")"
ordinary-angle = "angle" "(" direction "," direction ")"
angle      = ordinary-angle | "angle" "(" locus "," locus "," point ")"
sweep      = NAME "." "sweep"
coordinate = point "." ("x" | "y")
diameter   = "diameter" "(" point "," point ["," direction] ")"
clearance  = "gap" "(" locus "," locus ["," branch] ")"
branch     = "left" | "right" | "external" | "internal"
reference  = linear | angle | sweep | diameter | ("area" | "perimeter") "(" outer-path ")"
target     = scalar | [scalar "*"] linear [signed-offset]
signed-offset = ("+" | "-") unary { ("*" | "/") unary } { ("+" | "-") term }
comparison = "=" | ">=" | "<="
constraint = ["disabled"] ["prefer"] (relation | rigid)
relation   = linear comparison target
           | clearance "=" scalar | clearance (">=" | "<=") target
           | angle ("=" (scalar | ordinary-angle) | (">=" | "<=") scalar)
           | sweep comparison scalar | coordinate "=" scalar
           | point "=" placement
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
placement  = point | tuple | "midpoint" "(" (point "," point | arc-name) ")"
           | NAME "." ("focus1" | "focus2")
rigid      = "rigid" INDENT { (point "=" tuple | circle-size "=" scalar) EOL } DEDENT
tuple      = "(" scalar "," scalar ")"
fixed-pose = tuple "--" tuple ["around" tuple] | tuple "radius" scalar
render     = ("dimensions" | "construction") ("on" | "off")
           | "dimension" (graphical-measure | "(" reference-name ")")
                         [("above" | "below" | "left" | "right") [scalar]]
           | "hatch" outer-path { ("angle" | "spacing") scalar }
           | "centerline" point point | "centermark" round-path
           | "cutline" NAME point point ("left" | "right")
```

A `number` is a decimal or scientific literal. All known numeric fields
use `scalar`. Units, positivity, integer range, and spline coefficient
requirements are checked on the evaluated value. A spline degree resolves
to a unitless integer from 1 to 8. An ordinary angle target takes two
directions. A linear measurement target has at most one measurement, with
a unitless scalar factor and a length offset that starts with a unary sign. The top-level `*` immediately before the
measurement marks the end of the optional factor.

Commas, a closing parenthesis, a complete expression followed by a clause,
and end of row delimit expressions. A keyword in a scalar operand
position can name a parameter. The connectors `--` and `---` denote
strokes in path declarations and consecutive minus signs within a scalar
expression. In a fixed pose, the connector follows the closing parenthesis
of the first coordinate tuple.

A graphical measurement may be a line length, point distance, signed
offset, projection, conic size, radius, diameter, section diameter,
ordinary angle, contact angle, or circular sweep. Angular annotations
and radius or diameter leaders use automatic placement. The elliptical
sweep can be read by a named reference and driven by equality. Its
parameter angle has no graphical notation. A profile reference uses a
path on the outside boundary. Area subtracts holes and perimeter includes
their boundaries.

Exact supported entity types, solver behavior and drawing placement are
defined in the [language reference](language.md).
