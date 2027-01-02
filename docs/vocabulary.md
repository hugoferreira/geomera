# Geomera vocabulary

| Term | Meaning | Defined in |
| --- | --- | --- |
| Sketch source | One named sketch in the Geomera text language. | [Sketch language](language.md) |
| Typed IR | A validated sketch whose entity names have been resolved to typed references. | `Sketch` in [the library](../src/lib.rs) |
| Constraint graph | Geometric parameters and the constraints that refer to them. | `Graph` in [the solver](../src/solver.rs) |
| Solve component | A connected set of scalar parameters and relations that can be solved independently. Proposed. | [ADR 0012](adr/0012-incremental-solving.md) |
| Invalidation scope | The cached solver or derived results that an edit makes stale. Proposed. | [ADR 0012](adr/0012-incremental-solving.md) |
| Entity | A declared point or path. | [Sketch language](language.md#entities) |
| Declaration keyword | The word that introduces a point or path declaration, such as `point`, `line`, or `circle`. | `SourceHighlight::DeclarationKeyword` in [source syntax](../src/syntax.rs) |
| Path | A declared line, circle, arc, conic, or spline. | [Sketch language](language.md#entities), `SourceEntityKind::Path` in [source syntax](../src/syntax.rs) |
| Path reference | A use of a declared path name, such as `H` in `H.center`. | `SourceHighlight::Path` in [source syntax](../src/syntax.rs) |
| Property | A dot suffix that identifies a feature, coordinate, or measurement, such as `.center`, `.x`, or `.radius`. | `SourceProperty` in [the library](../src/lib.rs) |
| Measurement call | A named measurement with its operands in parentheses, such as `distance(A, B)` or `angle(X, Rail)`. | [Dimensions and angles](language.md#dimensions-and-angles) |
| Line | The finite segment between two named points. | [Sketch language](language.md#entities) |
| Curve | A curved path, such as a circle, arc, conic, or spline. The typed IR stores conics and splines in its `curves` collection. | [Curve geometry](../src/curve_geometry.rs) |
| Circular arc | A bounded portion of a circle between named endpoints, with a named center and counterclockwise travel by default. | [Sketch language](language.md#entities) |
| Sweep | An arc's signed angle from start to end about its center. In source, a positive value turns clockwise. | [Sketch language](language.md#dimensions-and-angles) |
| Chord | The straight segment between an arc's endpoints. | [Sketch language](language.md#dimensions-and-angles) |
| Line style | The presentation of a line or arc stroke, independent of its constraint, profile, and construction behavior. | `LineStyle` in [the library](../src/lib.rs) |
| Elliptical sweep | The signed change in the ellipse’s unit-circle parameter over a bounded trim. Source angles are clockwise-positive. | [Ellipses](language.md#ellipses) |
| Knot parameter | The authored scalar coordinate along a spline’s finite knot interval. | [Splines](language.md#splines) |
| Spline continuity | An end-to-start relation between splines that matches oriented tangents, first derivatives, or signed curvature. | [Splines](language.md#splines) |
| Construction geometry | An entity marked as a reference. It participates in solving and is excluded from profile boundaries. | [Sketch language](language.md#entities) |
| Hard constraint | A geometric requirement a feasible solution must satisfy within solver tolerance. | [Hard constraints](language.md#hard-constraints) |
| Declared grid | An origin-aligned grid whose shape and spacing are set in sketch source. | [Sketch language](language.md#grid) |
| Disabled constraint | A typed source relation excluded from the solve and from driving edits. | [Disabled constraints](language.md#disabled-constraints) |
| Grid constraint | A hard constraint that requires a point reference to lie on a site of the declared grid. | [ADR 0013](adr/0013-grid-constraints-and-editor-snapping.md#grid-constraints-in-sketch-source) |
| Editor snapping | An editor option that rounds an editable drag target to a grid site before writing coordinates to source. | [ADR 0013](adr/0013-grid-constraints-and-editor-snapping.md#snap-while-dragging-in-the-editor) |
| Soft constraint | A preference used to choose among feasible configurations without changing the feasibility test. | [Soft constraints](language.md#soft-constraints) |
| Degrees of freedom | An estimate of the number of independent local coordinates after applying hard equalities. | [Solver diagnostics](solver.md#diagnostics) |
| Solution branch | A distinct sampled feasible configuration with zero estimated local degrees of freedom. | [Solver search](solver.md#search) |
| Boundary | A simple closed chain of paths with shared endpoints, or one closed path. | `Boundary` in [the library](../src/lib.rs) |
| Profile | A region specified by an outer boundary and its immediate holes. | `Profile` in [the library](../src/lib.rs) |
| Hole | A boundary nested directly inside a profile's outer boundary. | [Topology](solver.md#topology) |
| Section view | A drawing view of a part at a cut, which can also show visible detail beyond the cut. Proposed as a drawing presentation role. | [Drawing views and drafting strokes](adr/0003-profile-topology-and-cad-exchange.md#drawing-views-and-drafting-strokes) |
| Cutting-plane line | A labeled line on a source view with arrows identifying the cut and viewing direction for its section view. Proposed. | [Drawing views and drafting strokes](adr/0003-profile-topology-and-cad-exchange.md#drawing-views-and-drafting-strokes) |
| Centerline | A long–short drafting stroke marking an axis of symmetry or rotation. | [Drafting strokes](language.md#drafting-strokes) |
| Center mark | A small drafting cross that identifies a circle or arc center. | [Drafting strokes](language.md#drafting-strokes) |
| Hatching | A pattern of thin strokes clipped to a selected profile to identify cut material. | [ADR 0011](adr/0011-section-hatching.md) |
| CAD sketch JSON | Geomera's versioned export of the typed IR and selected solved geometry. | [Export formats](usage.md#export-a-sketch) |
| Point reference | An operand that identifies a point, a named path endpoint, a circle or arc center, or the sketch origin. | [Sketch language](language.md#placement-and-connectivity) |
| Sketch axis | One of the two built-in axes through the origin, `X` for horizontal and `Y` for vertical. | [Sketch language](language.md#sketch-structure) |
| Coincidence | A constraint that requires two point references to have the same position. Hard coincidence joins endpoint identities in profile detection. | [Sketch language](language.md#placement-and-connectivity) |
| Incidence | A constraint that places a point reference on a path, a sketch axis, or a path's supporting geometry. | [Sketch language](language.md#placement-and-connectivity) |
| Signed offset | The perpendicular distance from a directed line or sketch axis to a point reference, positive on the left. | [Dimensions and angles](language.md#dimensions-and-angles) |
| Signed projection | The component of the displacement between two point references along a directed line or sketch axis. | [Dimensions and angles](language.md#dimensions-and-angles) |
| Supporting line | The infinite line through a segment's endpoints. | [Sketch language](language.md#placement-and-connectivity) |
| Supporting circle | The full circle containing a circular arc. | [Sketch language](language.md#placement-and-connectivity) |
| Driving dimension | A prescribed value or expression that supplies the target of a dimensional constraint. | [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md#constraint-modes-and-geomera-extensions) |
| Constant expression | Arithmetic over literals and named parameters, evaluated before solving. | [Named parameters](language.md#named-parameters) |
| Point initializer | A placement or construction on a point declaration that adds hard constraints for the named point. | [Entities](language.md#entities) |
| Named parameter | A value or expression declared in sketch source and resolved before solving. | [Named parameters](language.md#named-parameters) |
| Reference dimension | A drawing annotation that displays a solved value without driving the geometry. | [Named reference measurements](language.md#named-reference-measurements) |
| Reference measurement | A named value read from a solved branch. | `ReferenceMeasurement` in [the library](../src/references.rs) |
| Dimension annotation | A drawing element that relates a displayed measurement or driving value to the measured geometry. | [ADR 0010](adr/0010-graphical-dimensions.md) |
| Dimension line | The line or arc along which arrowheads show the span of a measurement. | [ADR 0010](adr/0010-graphical-dimensions.md) |
| Fixed dimension offset | A perpendicular distance in sketch units that fixes a linear dimension line on a chosen side of its measured span. | [Rendering](language.md#rendering) |
| Extension line | A thin line from a measured point or feature to a dimension line offset from the geometry. | [ADR 0010](adr/0010-graphical-dimensions.md) |
| Leader | A line that connects an annotation to the feature or measurement it identifies. | [ADR 0010](adr/0010-graphical-dimensions.md) |
| Branch condition | A condition that restricts a relation to a valid geometric configuration, such as internal circle tangency. | [Contact and clearance](language.md#contact-and-clearance) |
| Refraction | Transmission of a directed ray across an interface at a stated refractive-index ratio. | [Sketch language](language.md#refraction) |
| Rigid group | Point references and optional circle sizes whose shape is preserved as the group moves and rotates. | [Fixed entities and rigid groups](language.md#fixed-entities-and-rigid-groups) |
| Reference pose | The point coordinates and circle sizes that describe a rigid group's shape in source. | [Fixed entities and rigid groups](language.md#fixed-entities-and-rigid-groups) |
| Constraint icon | An editor glyph that identifies a constraint relation on the canvas or in a filter. | [Editor icon design system](adr/0008-editor-icon-design-system.md) |
