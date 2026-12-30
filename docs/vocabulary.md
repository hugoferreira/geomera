# Geomera vocabulary

| Term | Meaning | Defined in |
| --- | --- | --- |
| Sketch source | One named sketch in the Geomera text language. | [Sketch language](language.md) |
| Typed IR | A validated sketch whose entity names have been resolved to typed references. | `Sketch` in [the library](../src/lib.rs) |
| Constraint graph | Geometric parameters and the constraints that refer to them. | `Graph` in [the solver](../src/solver.rs) |
| Entity | A declared point, line, or circle. A line is the finite segment between two named points. | [Sketch language](language.md#entities) |
| Construction geometry | An entity marked as a reference. It participates in solving. Construction lines and circles do not contribute boundaries. | [Sketch language](language.md#entities) |
| Hard constraint | An equality or lower bound a feasible solution must satisfy within solver tolerance. | [Hard constraints](language.md#hard-constraints) |
| Soft constraint | A preference used to choose among feasible configurations without changing the feasibility test. | [Soft constraints](language.md#soft-constraints) |
| Degrees of freedom | An estimate of the number of independent local coordinates after applying hard equalities. | [Solver diagnostics](solver.md#diagnostics) |
| Solution branch | A distinct sampled feasible configuration with zero estimated local degrees of freedom. | [Solver search](solver.md#search) |
| Boundary | A simple closed chain of shared-endpoint lines or a circle. | `Boundary` in [the library](../src/lib.rs) |
| Profile | A region specified by an outer boundary and its immediate holes. | `Profile` in [the library](../src/lib.rs) |
| Hole | A boundary nested directly inside a profile's outer boundary. | [Topology](solver.md#topology) |
| CAD sketch JSON | Geomera's versioned export of the typed IR and selected solved geometry. | [Export formats](usage.md#export-a-sketch) |
