# Solver and topology

The parser resolves names to a typed sketch. The constraint graph derives
each relation's parameter columns from its typed operands. Intrinsic curve
dependencies also include the inputs used by geometry validity checks.
The solver produces feasible geometry and diagnostics. Topology is derived
from the geometry before it reaches an exporter or the editor.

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
distinct positions. Circular arcs follow the right-hand rule by default.
A hard sweep or sign-selecting sweep bound can select clockwise travel.
Guide and symmetry relations transfer direction to related arcs. The solver
seeds each arc in its selected direction. Bounded arc incidence and contact
also check that the relevant point falls within the sweep.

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
| `unresolved` | The search failed to find feasible, nondegenerate geometry. Residual diagnostics identify unsatisfied continuous relations where available, and `grid_search` identifies a failed bounded lattice search. |

Degrees of freedom are estimated from the rank of the hard equality Jacobian
at the selected geometry. Soft constraints and inequalities do not reduce the
reported count. An active inequality can restrict motion to one side. Singular
configurations can make the rank estimate differ from the actual freedom.
The diagnostic `redundant` identifies a repeated hard relation.
A `branch_selection` diagnostic means that another sweep through the same
arc endpoints satisfies the other hard constraints. The marked constraint
rules it out, even though it adds no independent local equality.
When testing an explicit sweep constraint, the solver can refit coupled
geometry around the complementary sweep. The editor and CLI text output
omit branch selections. They remain available in structured solve reports.
`locally_dependent` means only that the constraint adds no independent
equality at the selected geometry in source order. It may still restrict the
geometry through a branch or a bound.
With [grid constraints](language.md#grid), degrees of freedom describe
continuous motion for the selected sites. Other feasible site assignments can
appear as separate solution branches.

## Topology

The library uses shared endpoint identities and explicit hard coincidence to
find closed chains of paths. Distinct entities retain their source identities.
Coincident endpoint classes use the earliest declared point as the boundary
vertex. Two endpoints that merely solve to the same coordinates remain distinct.
A component with open ends or branches can still be drawn, with a diagnostic
and no boundary from that component. Closed paths can form boundaries on their
own. Touching or intersecting boundaries, self-intersecting chains, and zero-area
loops produce diagnostics.

Nesting alternates between profile and hole. A boundary inside a hole starts
a new profile. Construction paths are excluded from topology even when visible.
Profiles express connectivity and containment for downstream CAD
consumers. SVG and DXF draw the individual entities and dimension labels.


## Preview performance

The desktop editor dispatches edits on the next frame. It cancels an
obsolete solve at the next refinement iteration or branch boundary and
keeps the latest queued revision. It rebuilds source ranges for each
revision. Comment edits with unchanged constraint and arc line numbers
can share the previous report. Changes to render rows reuse coordinates
and profile topology and refresh the affected annotations. Changes to solve
inputs run the sampled search.

Each constraint stores the sorted indices of the parameters it reads.
Finite differences write one compact Jacobian block per constraint and
accumulate it directly into contiguous normal equations. The solver
reuses its probe, matrix, right-hand side, and candidate buffers across
iterations and branch attempts. Small residual blocks store up to four
rows inline. Larger constraints spill to a heap buffer. During full solves,
the constraint graph bounds pivot searches and row updates to the columns
that can share nonzero entries. Independent components retain the same
elimination order. Singular or nonfinite steps retry without those bounds.

Release median solve times on the Apple Silicon development machine,
with parsing and drawing measured separately.

| Workload | Before | After |
| --- | ---: | ---: |
| Bracket | 1.54 ms | 0.66 ms |
| Rounded slot | 4.32 ms | 2.56 ms |
| Hatched section | 0.164 ms | 0.144 ms |
| Array of 16 independently constrained segments | 4.62 ms | 3.27 ms |

Instruments CPU Counters recorded 19.04 billion main-thread cycles before
and 11.23 billion after for 1,400 rounded-slot solves with identical inputs,
a 41% reduction. This measures solver CPU work. The editor's former 160 ms
debounce was outside these timings.
