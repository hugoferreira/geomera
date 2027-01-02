# Verification of constant expressions and point initializers

## Differential results

The baseline is `f38e238737b4452ae01ac8269c56aefa54876d23`. It was built
before parser changes. The timings isolate the language implementation
through `3dd647b`. The differential checks also passed at integrated
revision `2d4277f`, which includes concurrent editor and solver changes.
Each original example was compared with its current source, including
the two same-row rewrites in [triangular grid](../../../examples/triangular-grid.geom)
and [rational quarter circle](../../../examples/rational-quarter-circle.geom).

| Check | Result |
| --- | --- |
| Solve JSON and CLI diagnostics | Byte identical for 32 sketches. Status, local degrees of freedom, constraints, sampled branches, coordinates, curves, profiles, holes, measurements and annotations matched. |
| SVG, DXF and CAD sketch JSON | Byte identical for all 36 sampled branches in each format, including typed relations in CAD sketch JSON. |
| Source maps | Identical for all 32 sketches across entity lookup, selected constraint ranges, dimension sources, coordinate targets, soft origins, and insertion sites. |
| New gallery sketch | The parametric plate solved with zero local degrees of freedom, one sampled branch, and a hatched rectangular profile with a bore. |
| Synthetic intersection | Named initialization, a dashed construction guide, a preference, and a disabled placement retained both line–circle hits and a shared source row for the two incidence relations. |

The two source rewrites preserve row order and line numbers. Their grid
and spline settings can change token widths without affecting the measured
source map. An optional refactor that moves a point placement into its
declaration gives the relation the declaration's source line.

The [comparison program](../../../scripts/language-values/compare.py) takes
the baseline and current local CLIs. It extracts the original gallery
from Git and compares stdout and stderr. Run it at a checkout containing
this document.

```sh
python3 scripts/language-values/compare.py "$baseline_cli" "$current_cli"
```

The [Rust probe](../../../scripts/language-values/performance.rs) accepts
a directory of sketches. Build it once against the baseline library and
once against the current library with the same compiler and optimization
level. Build each library with `cargo build --locked --release --lib`.
Pass Cargo's release `libgeomera.rlib` to `rustc --extern geomera=PATH`,
its dependency artifact directories with `-L dependency=PATH`, and
`--edition 2024 -O`. Use a directory with the original 32 sources for
both timing runs. Use `--source-maps` after the directory to emit the
source range comparison. Supply the original gallery to the baseline
probe and its corresponding current sources to the current probe.

## Performance

Measurements use the release compiler on Apple silicon and the same
32 source inputs for both builds. A sample is the mean time per complete
gallery pass over 1,000 or 1,200 iterations. Each run reports the median of
nine samples. Completion measures queries against an already populated
index at positions immediately following an assignment or contact clause.
Parsing with source maps includes parsing. The timings exclude solving,
rendering, and editor presentation.

| Workload | Baseline | Current |
| --- | ---: | ---: |
| Parse | 204.4–204.6 μs | 204.5–205.5 μs |
| Parse with source map | 266.7–268.7 μs | 265.2–266.3 μs |
| Indexed completion | 425.8–427.2 μs | 431.9–434.8 μs |

Ranges show the two run medians for each build. Parsing stayed within
about one percent and indexed completion was about two percent slower
on this workload.

The independent review found that an early implementation rescanned the
unconsumed row for each spline coefficient. The final scalar reader
interprets connector tokens only as it consumes them. Coefficient
validation stops at the applicable count limit. In a release CLI process
probe on a roughly 60 KiB invalid knot list, rejection took about 6 ms at
baseline and 5.5 ms after the change, including process startup. This check
exercises the failure mode independently of the representative gallery.

## Interfaces and tooling

- At the integrated revision, all three Rust test configurations passed
  with 589 default, 578 library-only, and 707 all-features tests. The
  existing timing probes
  remained ignored. Formatting, strict all-targets Clippy, and the editor
  compilation check passed.
- Native editor tests exercised an actual drag edit across a mixed
  expression and literal tuple, replacing just the literal and retaining
  the expression and trailing comment. Existing tests exercised driving
  dimension selection, source edits, undo, and incremental preview.
- Both website layouts passed link and anchor checking across 77 generated
  pages. The site CLI, MCP, Rust and full-sketch checks passed with the
  development CLI and the local v0.1.0 release CLI.
- The WebAssembly check compared status, local freedom, branch counts,
  and highlights for all 33 gallery sketches. It compared SVG element
  sequences and dimension labels on all 37 sampled branches. It also
  checks malformed source and a unit error in the plate. In the browser
  playground, changing the width from 8 cm to 10 cm regenerated
  the drawing and kept the sketch solved with zero local degrees of freedom.
- In the native editor, the plate opened with one profile, one hole,
  80 × 40 mm dimensions, a 10 mm bore, and a 4 mm grid. Changing the width
  from 8 cm to 10 cm updated those values to 100 × 50 mm, a 12.5 mm bore,
  and a 5 mm grid. Undo restored the source and preview.

The test suite includes generated integer coordinate expressions, invalid
typed values, incomplete arithmetic, contextual option words, mixed
units, parameter references declared later, affine targets and source
protection. The second pass also checked named circle dimensions keep
automatic placement, point names can match constructor keywords, and
completion accepts syntactically valid quantities before evaluating their
units.
