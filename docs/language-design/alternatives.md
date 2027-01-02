# Grammar alternatives

The [baseline audit](audit.md) reconstructs the grammar from parser
revision `7802f4a`. The [sketch comparison](sketches.md) uses the same
13 sketches for the original and each alternative.

## A. Consolidate the existing clauses

Keep `length Edge`, the existing properties, and keyword-led measurements.
Remove implicit-origin distance, signed `distance P Line`, and the
`distance A B along X` alias. Use `angle X Edge` for bearings.
Keep explicit types, ordered path declarations, geometric predicates,
and drafter-facing placement.

A is economical for large existing sketches and retains readable phrases
like `projection A B along X`. Completion and annotations still need
operation-specific delimiters. A new measurement needs its own operand
boundary before the renderer can read placement.

## B. Properties and measurement calls

Use `Edge.length` for a path's length. Use one comma-separated call shape
for measurements taking explicit operands. A bearing is `angle(X, Edge)`.
Use `distance(origin, P)` for distance to the origin and use `offset`
and `projection` for signed values. Call arguments end at the closing
parenthesis, so a comparison, arithmetic offset, or drawing placement
starts at a predictable position.

Retain typed entity declarations and prefix predicates. `line Edge = A -- B`
and `arc Cap = A -- B around O` share endpoint order. `GUIDE from A to B`
remains the explicit directed interval shape for four path kinds. The type
names expose what an engineer is declaring, even with forward references.
`along`, `continue`, and `.support` keep their separate roles.

Use the same measurement spelling across constraints, reference
measurements and dimension annotations wherever the operation is
supported. Use `dimension (span)` to draw a named reference. The grouping makes a
reference name visibly distinct from an inline measurement. Supported
targets depend on the evaluation phase and what
the solver and dimension renderer can represent.

## C. Use calls for construction and relations

Use typed declarations with function-like constructors and use calls for
predicates. A segment and arc become `line Edge = through(A, B)` and
`arc Cap = through(A, B, O)`. Use `span(Guide, P, Q)` for a guided
declaration. Keep dotted properties and measurement calls, as in B.
Use calls for drafting commands, with adjoined key/value options. The
third argument of `through(A, B, O)` is the arc center. Measurement
calls retain B’s positional operands.
Reserve one indentation form for grouping statements and nested poses.

C gives nearly every row a common delimiter and makes argument lists
easy for tools to recognize. It hides the center role inside a positional
argument and makes full fixed poses and rational splines denser. Generic
construction names also create apparent overloads that may lead authors
to expect unsupported guide kinds. It has the widest migration surface.

## Comparison

| Criterion | A | B | C |
| --- | --- | --- | --- |
| Fundamental measurement forms | Prefix clauses and dot properties | Dot properties and calls | Dot properties and calls |
| Measurement operand boundaries | Per operation | Shared closing parenthesis, typed role per position | Shared closing parenthesis, typed role per position |
| Annotation operand boundaries | Seven shape cases | Two generic boundaries | One call boundary |
| Legacy distance spellings retired | Three | Three | Three |
| Implicit bearing form retired | One | One | One |
| Active keyword spellings | 83 | 82 | Depends on constructor and modifier vocabulary |
| Changed rows across the 13 sketches | 4 of 293 in 3 sketches | 32 of 293 in 11 sketches | 134 of 293 in 13 sketches |
| Path readability | Construction cues remain visible | Construction cues remain visible | Parentheses delimit operands while roles depend on position |
| Guide semantics | Type and interval remain visible | Type and interval remain visible | One span constructor suggests greater uniformity than the solver offers |
| Editing and completion | Minimal disruption, continued arity duplication | Canonical delimiters and role-aware calls | Shared call slots throughout, major completion rewrite |
| Implementation and migration | Lowest | Change measurement syntax through parser, editor and docs | Rewrite most declarations, predicates, rendering and editor surfaces |
| Extension | Every clause needs a boundary rule | New measurement calls reuse argument boundaries | New operations reuse call syntax, with pressure to overload constructor names |

The seven old annotation shape cases are path length, offset,
two-point spans, projected spans, dot sizes, ordinary angles, and
contact angles. Diameter shares a span case, and sweep shares the one-token
property boundary. B uses a single token for a property and a closing
parenthesis for either an inline call or a named reference. These counts describe the grammar the author sees and
the boundary logic the renderer needs. They do not measure solver feature
count or total word count. B moves `length` from the active keyword
inventory into the property inventory. The lexer still recognizes the
old word for migration diagnostics. B introduces no reserved names.

## Selected design

B removes the irregular measurement boundaries and redundant distance
spellings while keeping the construction and relation cues that matter
when reading a sketch at the bench. One-entity properties and explicit
calls scale to new measurements. Showing an explicit `X` makes the
bearing datum visible and removes a one-operand angle exception.

Counterexamples checked during selection:

- `Bore.length` would be misleading for profile perimeter. Use
  `perimeter(Bore)` to select the profile whose outer boundary contains
  `Bore`. A path's length and a profile's perimeter have different owners.
- `angle(Cap, Rail)` lacks a tangent location. The operand list must
  explicitly include a point for contact. A contact angle target can
  still compare to an ordinary angle. The current target grammar cannot
  compare two contact-angle measurements.
- `gap(Rail, Hole, left)` keeps the contact branch within the call.
  `dimension distance(A, B) left` puts placement outside the call.
- `Guide from A to B` can extend a line or circular arc past its guide.
  A bounded subset requires `along`. Conic and spline semantics are
  documented by kind. Inferring the declaration kind from its guide
  would make cyclic guides harder to diagnose and hide these distinctions.
- `left P of Rail` is kept as a readable predicate even though it can
  be written as an offset bound. Users still need both the predicate
  family and the more general dimensional bounds for nonzero clearance.
- Moving `---` from the connector to a style setting would remove the
  doubled connector at the cost of another clause and a source migration.
  The connector is kept as a diagrammatic stroke cue. Construction still
  uses the same prefix on every entity kind.
- `dimension length below` could mean the length of a line named `below`
  or a drawing of a reference named `length`. Explicit `dimension below.length`
  and `dimension (length) below` select their meanings independently of
  surrounding declarations.
- Labels such as `at`, `along` and `angle` can appear as names inside a
  call. Commas and parentheses mark roles without inspecting which names
  happen to be declared elsewhere.

## Verification

The 32 checked-in examples produced byte-identical solve JSON to the
baseline. SVG, DXF and CAD sketch JSON matched across all 36 sampled
solution branches. The default, library-only and all-features test
suites passed, along with formatting and all-targets Clippy checks.

In the native macOS editor, clicking the bracket's driving dimension
selected its source target. Changing 80 mm to 90 mm updated the sketch
and its dimensions. The contact-angle example drew its −90° annotation,
and the reference-measurement example drew the parenthesized 30 mm
span with hatching clipped around the bore.
