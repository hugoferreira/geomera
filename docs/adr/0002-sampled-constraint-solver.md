# 0002 Sampled constraint solver

## Status

Accepted by implementation.

## Context

The initial sketch language needs equality constraints, a lower bound, soft
constraints, and enough diagnostic information to explain the bracket and
similar sketches.

## Decision

Translate relations to a graph over scalar parameters and solve through a
small Rust nonlinear least-squares backend. Check hard constraints at the end
of search, rank feasible candidates by preference cost, and estimate local
degrees of freedom through the hard equality Jacobian. Reserve
`inconsistent` for directly detected contradictions.

## Consequences

The first version requires no foreign solver or platform-specific linking.
The search and rank estimate are local. A future backend comparison can use
libslvs as a CAD-specific reference, alongside PlaneGCS, the Zoo constraint
solver, and a general nonlinear least-squares backend such as Ceres.
[libslvs library interface](https://solvespace.com/library.pl)

## Verification

The [sketch tests](../../tests/sketch.rs) exercise the supplied bracket,
reflections, hard bounds with preferences, redundancy, and unsuccessful
search. A larger reference corpus and backend comparison remain pending.
