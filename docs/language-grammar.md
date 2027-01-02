# Sketch grammar

`NAME` is a contextual ASCII identifier. `X` and `Y` are reserved.
`origin` is reserved in the sketch body. EOL ends a row and indentation
delimits blocks. Brackets mean optional syntax and braces mean repetition.
Typed operands are validated once declarations have been collected.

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
           | "dimension" (graphical-measure | "(" reference-name ")")
                         [("above" | "below" | "left" | "right") [positive-number]]
           | "hatch" outer-path { ("angle" | "spacing") signed-number }
           | "centerline" point point | "centermark" round-path
           | "cutline" NAME point point ("left" | "right")
```

A `number` is a decimal or scientific literal. A `scalar-atom` is a bare
numeric literal or a parameter name. Rational spline scalar lists also
accept a detached numeric sign. A spline degree resolves to a unitless
integer from 1 to 8. Named parameters and dimensional scalar targets use
arithmetic and unit validation. A linear measurement target permits one
geometric measurement with an optional scalar-atom multiplier and a
scalar offset. An ordinary angle target takes two directions.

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
