internals/
Internals
development
How Geomera works
Follow a sketch from named entities and geometric relations to an exported drawing.

## The pipeline

{{pipeline}}

In the [parametric bracket](/examples/parametric-bracket/), the parser
resolves `AB`, `BC`, and `Hole` to typed path references and evaluates
width, depth and bore expressions. The graph associates each relation
with the coordinates or size parameters it reads. The solver tries
sampled starting configurations, tests the hard constraints, and
ranks feasible results by soft preference cost.

## Numerical search and feasibility

Geomera uses damped nonlinear least squares with local finite differences.
It normalizes lengths using the stated scale and tests each hard relation
within tolerance. Zero-length lines and zero-radius circles are rejected.
Direct contradictions and unsuccessful numerical searches have distinct
statuses. The search is finite and can miss feasible configurations or
alternate branches. [Search and diagnostics](/internals/solver/#search)

Degrees of freedom come from an estimate of the rank of the hard equality
Jacobian at the selected geometry. Inequalities can restrict the direction
of motion without changing that count. At a singular point the estimate
can differ from the actual motion. [Local diagnostics](/internals/solver/#diagnostics)

## Profiles and exports

The bracket’s line endpoints already share names, so topology can
trace a closed outer boundary. The circle is nested immediately
inside it and becomes a hole. Construction geometry remains in the
constraint system and stays out of profile boundaries.

The exporter projects from the y-up sketch plane into drawing
coordinates, lays out dimension annotations, and clips hatching to
the selected region. CAD sketch JSON preserves connectivity and
coordinates for an adapter. SVG and DXF draw paths and annotations.
[Topology rules](/internals/solver/#topology)

## Preview and incremental work

The native editor solves on a background worker and accepts results for
the current source revision. Render-only edits can reuse coordinates
and profile topology. A drag can use dependency-scoped refits and reuse
results for unaffected components. Read the [measured workloads](/internals/performance/)
and the [incremental solving decision](/internals/decisions/0012-incremental-solving/).

## Contribute

Start with the [architecture decisions](/internals/decisions/) and
[roadmap](/internals/roadmap/). Coordinated drawing views, a CAD
application adapter, and taper measurement are deferred. The contribution
guide in the repository explains package boundaries and quality checks.
[Repository instructions](https://github.com/hugoferreira/geomera/blob/main/AGENTS.md)
