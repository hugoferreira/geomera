# Roadmap

1. Build a reproducible sketch corpus before changing solver backends. Include
   singular configurations, inequalities, repeated constraints, and known
   branch counts. Use it to measure accuracy, diagnostics, and latency.
2. Evaluate a general-purpose or CAD-specific solver against that corpus.
   Add circular arcs and extend planar relations and profile topology to
   support arc boundaries. See the remaining scope in
   [ADR 0006](adr/0006-planar-sketch-constraint-coverage.md).
3. Validate a first CAD adapter by importing the bracket, editing a dimension
   in the destination application, and checking its behavior after re-solving.
4. Explore Markdown embedding using the same source and SVG output. Add
   direct geometry manipulation when source updates can preserve constraints
   and sketch intent.

See [ADR 0002](adr/0002-sampled-constraint-solver.md) for the current solver
boundary and backend alternatives, and [ADR 0003](adr/0003-profile-topology-and-cad-exchange.md)
for the current topology and exchange formats.
