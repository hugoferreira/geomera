# Solver and topology

The parser resolves names to a typed sketch. The constraint graph associates
each relation with the coordinate or radius parameters it reads. The solver
produces feasible geometry and diagnostics. Topology is derived from the
geometry before it reaches an exporter or the editor.

## Search

The solver normalizes coordinates by the median stated hard dimension. When
the source has no hard dimension, it uses the median radius inferred from
fixed arc centers and endpoints, or 20 sketch units if none are available.
It uses damped nonlinear
least squares with local finite differences and up to eight deterministic
initial configurations. A candidate must pass each hard constraint within
a normalized residual of `1e-9`. Parallel and perpendicular residuals use
normalized directions. Zero-length lines and zero-radius circles are rejected.
An arc adds a sweep parameter and intrinsic hard equalities for the radius
at both endpoints and the turn between them. Its three points must occupy
distinct positions. Search seeds include both sweep directions when the source
leaves the direction open. Bounded arc incidence and contact also check that
the relevant direction falls within the chosen sweep.

For soft constraints, the solver tries progressively smaller preference weights,
then repairs the candidate against hard constraints. It ranks feasible candidates
by preference cost. Ties retain discovery order. A fully constrained sketch can
have several sampled solution branches, such as the four reflections of the
bracket around its anchored corner. Branch indices refer to a single solve
result and may change as the source changes.

Search is local and finite. It can miss feasible configurations, alternate
branches, or the global minimum of the preference cost. The parser limits
source to 64 KiB, entities and constraints to 192 each, and geometric
parameters to 96.

## Diagnostics

| Solve status | Meaning |
| --- | --- |
| `solved` | Feasible geometry with zero estimated local degrees of freedom. |
| `underdetermined` | Feasible geometry with at least one estimated local degree of freedom. |
| `inconsistent` | Directly conflicting hard constraints were found, such as two different lengths for the same line. |
| `unresolved` | The numerical search failed to find feasible, nondegenerate geometry. Residual diagnostics identify unsatisfied relations from the best candidate where available. |

Degrees of freedom are estimated from the rank of the hard equality Jacobian
at the selected geometry. Soft constraints and inequalities do not reduce the
reported count. An active inequality can restrict motion to one side. Singular
configurations can make the rank estimate differ from the actual freedom.
A redundant constraint diagnostic means the constraint added no independent
row at the selected geometry in source order.

## Topology

The library uses shared endpoint identities and explicit hard coincidence to
find closed chains of lines and circular arcs. Distinct entities retain their source identities.
Coincident endpoint classes use the earliest declared point as the boundary
vertex. Two endpoints that merely solve to the same coordinates remain distinct.
A component with open ends or branches can still be drawn, with a diagnostic
and no boundary from that component. Circles are closed boundaries. Touching or
intersecting boundaries, self-intersecting chains, and zero-area loops produce
diagnostics.

Nesting alternates between profile and hole. A boundary inside a hole starts
a new profile. Construction lines, circles, and arcs are excluded from topology even
when visible. Profiles express connectivity and containment for downstream CAD
consumers. SVG and DXF draw the individual entities and dimension labels.


## Preview performance

The desktop editor dispatches edits on the next frame and keeps only the
latest queued revision while a solve runs. It rebuilds source ranges for
each revision. Comment edits with unchanged source line numbers can share
the previous report. Changes to render rows reuse coordinates and profile
topology and refresh the affected annotations. Changes to solve inputs
run the sampled search.

Each constraint stores the sorted indices of the parameters it reads.
Finite differences write one compact Jacobian block per constraint and
accumulate it directly into contiguous normal equations. The solver
reuses its probe, matrix, right-hand side, and candidate buffers across
iterations and branch attempts.

A single-process benchmark on the Apple Silicon development machine
measured 1.81 ms before and 0.99 ms after for the bracket and 4.24 ms before
and 3.34 ms after for the rounded slot. These are release median solve
times with parsing and drawing outside the timed section. Instruments
CPU Counters recorded 19.04 billion main-thread cycles before and
14.74 billion after for 1,400 rounded-slot solves with the same inputs.
