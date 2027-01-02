# Geomera's second language review

## Baseline

This review starts at `f38e238`. The first review and redesign are recorded in [the grammar audit](../audit.md), [the alternatives and verification](../alternatives.md), [the complete sketches](../sketches.md), and [ADR 0014](../../adr/0014-measurement-properties-and-calls.md). The implementation landed at `16c49e0`. The 32 gallery sources are identical between that commit and this baseline.

Since that change, `e9b506d` made measurement signatures the common authority for strict calls and their editor slots. `4001e59`, `8a36b2f`, and `f38e238` reduced front-end allocations through borrowed names, inline tokens, shared spans, and typed curve references. `506fce0` unified solver directions, `f57d08e` derived dependencies from typed operands, and `2eedcbd` compiled authored spline coefficients before numerical evaluation. The website derives language cards from editor help, checks published lessons against a release CLI, and runs the development solver via WebAssembly (`744f9b0`, `7de11c2`). The language now has consumers that depend on both semantics and exact source boundaries.

## Model

A sketch declares named parameters and entities, states geometric relationships, and describes a drawing. A parameter binds a constant expression. An entity declaration introduces an identity and its intrinsic geometric structure. A point reference such as `Cap.start` selects an existing operand, with the same identity as the named endpoint. A point computed by midpoint or intersection has a geometric position; to give it independent source identity, declare a point with that construction. A relation limits admissible solutions. Its mode determines whether that restriction is hard, soft, or disabled. A reference measurement gives a post-solve value a name. A drawing annotation uses solved geometry and may identify a driving relation for editing.

There are four evaluation phases. Parse and evaluate constants with known values and units. Resolve entity references and lower typed constraints for solving. Read measurements from a selected solved branch. Lay out the drawing from that branch. Geometry and presentation can both consume constants. Geometry enters a scalar relation through a supported measurement target with explicit solver semantics.

## Grammar inventory

A family below is a teaching pattern. The case counts name the exceptions relevant to comparing designs and are independent of the number of supported entity types.

| Family | Baseline pattern | Shape variants and exceptions | Decision |
| --- | --- | --- | --- |
| Document and scopes | header, indented body, blocks | Two primary blocks and a nested rigid block. One statement per row. | Keep structure and explicit roles. |
| Sketch configuration | keyword plus value | Units is an enum, grid is numeric with an optional shape. Grid used a literal and was read before parameters. | Evaluate the grid scalar after bindings and units. |
| Bindings | kind, name, equals, value | Parameters use arithmetic. References read a typed measurement. | Keep separate evaluation phases. |
| Point and circle declarations | kind plus named list | Point had a second shape with two eligible calls. Circles introduce a center and radius. | Extend named point initialization to existing point placement operations. |
| Path declarations | kind, name, equals, defining operands | Six main forms: chord, chord with center, frame, frame with interval, controls, guided interval. | Keep explicit kind and use the same scalar expressions for spline coefficients. |
| Point and path references | name or dotted property | Built-in origin and axes; five point-property spellings, numbered foci are computed, and support changes the domain. | Keep typed operands and distinguish references from computed values. |
| Scalar expressions | unary, product, sum | Four additional numeric policies: atoms, signed spline atoms, signed hatch literals, positive placement or grid literals. | One arithmetic production with per-field validation. |
| Measurements | property or comma-delimited call | Optional direction or branch changes the signature; contact needs an explicit point. | Keep shared signatures and required operands. |
| Comparisons | measured subject, operator, target | Scalar, one affine linear measurement, or an ordinary angle. Coordinate equality has a scalar target. | Keep solver target shapes and allow a scalar expression as the affine factor. |
| Point and pose assignment | point/path equals placement | Tuple, existing point, midpoint, computed focus, or origin. Poses add a second tuple and optional center, or a radius. | Share point placement across initialized declarations and standalone relations. Use scalars in tuples and radii. |
| Predicates | keyword plus typed operands and clauses | Positional operands, a comma list for snap, sign and domain qualifiers, optional contact and spline parameter, required refraction clauses. | Keep geometric words, arity, and order. The scalar slots share expression syntax. |
| Constraint modes | optional prefix, optional rigid body | Hard default, optional prefer and disabled, some hard-only relations. | Keep mode on each statement and keep rigid as a single semantic constraint. |
| Drafting options | render keyword plus selector and qualifiers | Three drafting marks, two switches, inline and named dimensions, two hatch options. | Preserve explicit selectors and qualifiers. Use scalars for placement, angle and spacing. |

## Three alternatives

The complete [worked sketches](sketches.md) test each approach on a parameterized profile and show the implications for the gallery. The previous redesign's measurement vocabulary is the baseline in all alternatives.

| | A. Shared scalars | B. Composable point placements | C. Bindings and relations |
| --- | --- | --- | --- |
| Constants | Share arithmetic across pre-solve fields. | Same. | Same. |
| Point construction | Keep separate declaration and relation forms. | Use existing point placement on a named point initializer. Retain named branching intersections and directed extension. | General typed initializers and nested point operations wherever a point is accepted. |
| Paths | Existing typed declarations. | Existing typed declarations. | Typed constructors and explicit named segment chains. |
| Relations and drawing | Existing predicates and drafting statements. | Same with typed scalar options and a common point placement rule. | Calls and named arguments across relations and drawing. |
| Implementation | Consolidate scalar parsing and source editing. | Also reuse typed relation lowering for point initializers. | New expression IR, entity identity rules, editor gestures, and migration. |
| Migration | Additive. | Additive. | Every complete candidate changes several rows; construction and presentation need whole-corpus migration. |

Select **B**, limited to expressions with an existing lowering. A point initializer creates a point with source identity and a hard relation. A point on the right selects an existing operand. Its equality uses Geomera's current hard coincidence rule, including the topology consequences for named points. A tuple fixes a position. A midpoint constrains position and keeps separate topology. An initialized point can refer forward, and can be marked construction. `intersection` introduces two incidence constraints and retains all feasible sampled intersections. `extended` invokes the first isolated forward hit rule. Neither operation becomes a nested operand. Reusing the existing lowerings makes the distinction visible in the solver and source map.

### Counterexamples

- `distance(midpoint(A, B), C)` would need a directly evaluated positional operand or a generated point. Generated points would affect variables, solver rank, source selection, and diagnostics. Name the midpoint when it matters. `H.center = midpoint(Left.center, Right.center)` already works. `midpoint(Edge)` currently accepts a circular arc, where its sweep determines the midpoint. For a line, write the two endpoint properties. A general midpoint for a spline would require a definition in terms of parameter or arclength.
- `on midpoint(A, B) X` would create a new class of unnamed constraint targets. `distance(P, intersection(First, Second))` leaves branch ownership implicit. Named points make solver alternatives and canvas targets explicit.
- A plain `A -- B -- C -- D -- A` loses each segment's reference, style, source range, and construction setting. Adding explicit names restores those roles while introducing chain punctuation and per-segment options. Bracket sketches benefit from a compact drawing of connectivity. Slotted flange and stepped section still need per-segment names, styles, constraints, or dimensions. Keep individual declarations as the single reusable construction.
- A guide supplies geometry and direction. An interval selects endpoints. `from … to …` selects an interval and can extend a line or circular arc; `along` requires a bounded subset and `continue` joins at the directed end. An ellipse trim has a parameter sweep. Spline support remains finite in its authored knot domain. A blanket trim operator would conceal these cases. Inferring an implicit center from more than one guide is already diagnosed; allowing arbitrary inference would make unrelated source changes consequential.
- Keyword-led relations distinguish the operands of an operation from an expression that returns a value. Calls such as `tangent(Edge, Hole, left, P)` lose the `at` cue and still need argument and branch typing. Infix `P on Edge` reads naturally in isolation, but mixed prefix and infix predicates would add a second rule without helping `refract` or `smooth`. Keep qualifiers in fixed positions and contextual words in operand slots.
- Horizontal coordinate equality has the same ideal axis condition for a valid segment, but the dedicated relation communicates direction-independent alignment and has its own diagnostic identity. Zero bearing selects one direction. `left P of Rail` matches the ideal half-plane of a nonnegative signed offset, while the latter is a measured bound with different affordances. Central symmetry of two points entails their midpoint, but symmetry also operates on paths. Hard named point coincidence can merge topology. Zero distance describes a number and cannot substitute for that identity rule.
- Prefix modes are orthogonal, but wholesale grouping introduces indentation and precedence questions while each canvas-linked constraint still needs its own row. `rigid` earns a block because its rows collectively describe one reference pose. Construction affects profile membership and visibility. A dashed stroke affects drawing style. Both must remain expressible independently.
- Named dimension references use parentheses to keep their grammar independent of declarations and placement words. A render row can select a measure with an existing driver or read a solved reference. Changing placement must not change feasibility or topology. Radius and angular placement stay automatic where drawing semantics require it.

## Complexity measures

Count teaching patterns at the family level, measurement selector boundaries, extra scalar input policies, and example changes separately. Typed shape and unit rules remain part of the semantic model.

| Measure | Before ADR 0014 | First redesign | Second design |
| --- | ---: | ---: | ---: |
| Annotation measurement boundary forms | 7 | 2 | 2 |
| Illustrative canonical affine target | prefix measurement | property/call and atom factor | property/call and scalar factor |
| Scalar input policies observed in the parser | 5 | 5 | 1 |
| Known numeric positions using restricted scalar syntax | 11 | 11 | 0 |
| New reserved names relative to the preceding design | — | 0 | 0 |
| New punctuation relative to the preceding design | — | measurement parentheses and commas reused | 0 |
| Mandatory migrations | — | retired measurement forms | 0 |
| Gallery sources edited for the selected examples | — | 32 examples replayed | 2 rewritten, 1 added |

The five input policies are arithmetic, scalar atoms, spline atoms with
detached signs, signed hatch literals, and positive grid or placement
literals. The 11 restricted positions count the coordinate scalar once
across fixed and rigid tuples, plus fixed circle radius, rigid circle
size, grid spacing, hatch angle, hatch spacing, dimension placement,
spline degree, weight, knot and linear measurement factor. The historical
grammar calls the degree an integer, and the historical parser at
`7802f4a` already applies that check to a single scalar token. This count
follows the parser. Other numerical restrictions remain because unit
compatibility, positivity, integer range, and spline validity describe
meaning. The second pass added no keyword or symbol spelling.
The implementation moved grid and spline value evaluation behind the
parameter bindings and uses the scalar reader's token tail for clause
boundaries in parsing, highlighting, and completion. Completion still
tracks incomplete operand positions and typed suggestions separately.

The [verification record](verification.md) reports gallery equivalence,
browser and editor observations, and measured front-end cost.

An affine target still has one measurement. Angle comparison, gap equality, hard and soft feasibility, and finite sampling remain existing semantic rules. Canonicalizing a future geometry operator should start by asking whether it retrieves a feature, produces a value, declares an identity, adds a relation, selects a branch or domain, or presents a result. Only operations with equivalent typing and evaluation obligations should share a role.

If starting from scratch, the scalar distinction would never appear in the grammar. Typed entity declarations, value calls, named topology, and explicit boundary and branch choices would still be needed. Richer nested positional operands remain an option after a direct typed operand model can demonstrate stable solver rank, branch behavior, and source editing.
