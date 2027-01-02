# Editor performance

Profile source edits, canvas gestures, and idle time separately. Source edits can
trigger highlighting and a background solve. Canvas gestures can use a temporary
source revision. An unchanged source needs neither a new solve nor new syntax
tokens for lines already in the highlight cache.

## Measured workloads

These macOS measurements use the median of five runs of each synthetic workload,
with the Geomera crate built at optimization level 3 in the test profile. The
timings cover the named operation. They do not measure input-to-display latency.

| Workload | Before | After |
| --- | ---: | ---: |
| Highlight 20,000 redraws of 60 lines, with a small edit every tenth redraw | 385.1 ms | 48.2 ms |
| Calculate visible bounds 200 times for 3,000 points and 2,999 segments | 578.3 ms | 3.5 ms |

Releasing a dragged point reuses the accepted draft result when it matches the
committed source. A regression test checks that release schedules no second
preview job in that case. A stationary hold creates no draft. The source
highlight cache retains up to 512 lines and 128 KiB of source text, plus
highlight runs and cache metadata.

## Syntax highlighting and completion

Compared with `1b25530` on ARM64 macOS. These are medians of five runs
with Geomera compiled at optimization level 3. Each highlighting workload
uses a 1,100-line mixed sketch corpus and a 48-line viewport. The completion
comparison also compiles egui-pop-editors at level 3 and queries four
prefixes in a 900-declaration sketch.

| Workload | Before | After |
| --- | ---: | ---: |
| Tokenize and classify 330,000 lines | 165.8 ms | 70.1 ms |
| Highlight 25,000 cached redraws | 38.9 ms | 19.9 ms |
| Highlight 24,000 scrolling viewports | 121.9 ms | 57.4 ms |
| Highlight 20,000 redraws with one edit every four frames | 53.4 ms | 33.2 ms |
| Rank 1,600 completion requests | 1,103.8 ms | 216.8 ms |

macOS `sample` showed allocation and resizing in the old token buffers.
Typical lines now use inline token, span, and run storage. The lexer scans
ASCII identifiers and punctuation as bytes and handles Unicode spacing
without changing byte spans. A row cache compares visible line text
directly, with two generations of content-keyed runs for scrolling and
row shifts. Completion filters words before allocating and ranking the
matches. Both builds returned the same number of suggestions per run.

Instruments' CPU Counters template captured identical fixed-work runs of
both highlighters. The table reports wall time from the separate timing
probe. It excludes layout, GPU rendering, and background solving.

### Grammar-aware completion

The completion index belongs to the library's source analysis. It tracks
declarations, named parameters, and indentation scopes in unfinished source.
Completion uses those facts and the operand rules to find legal spellings.
The geometry solver checks whether a completed sketch's constraints have a
solution. The editor supplies the earliest edited row and adapts the library's
results to the dropdown.

A CPU sample of the original release build spent about two-thirds of the
benchmark thread's samples in declaration scans, including tokenization and
rebuilding the name table. It also showed formatting of candidates that the
prefix would reject.
The indexed build reuses the rows before an edit and any unchanged rows whose
incoming scope still matches. It rebuilds the declaration lookup when the
indexed declarations change and checks prefixes before formatting properties.

These are medians of five runs on ARM64 macOS, with 800 editor completion
requests per run. The mixed sketch has 216 lines. The 1,109-line stress sketch
deliberately exceeds the solver's declaration limits to exercise large
unfinished documents. The probe covers declaration operands, tangency,
point references, midpoint arguments, and rigid members. Typing timings
include editing a midpoint argument, and declaration-edit timings include
renaming an early point. The result counts matched in every workload.
The timings exclude rendering and background solving.

| Workload | Before | Indexed |
| --- | ---: | ---: |
| Mixed, unchanged | 26.31 ms | 3.03 ms |
| Mixed, typing | 33.42 ms | 6.43 ms |
| Mixed, declaration edit | 30.19 ms | 10.97 ms |
| Stress, unchanged | 219.06 ms | 18.83 ms |
| Stress, typing | 248.35 ms | 20.83 ms |
| Stress, declaration edit | 221.97 ms | 66.62 ms |

Run the timing probe with
`cargo test --locked --release --features editor --bin geomera-editor completion_workloads -- --ignored --nocapture`.

#### Native keystroke to dropdown

An instrumented release build at `724fdb7` ran on an Apple M1 Pro with
macOS 27.3.1. The [five-panel fixture](../tests/fixtures/drag/trimmed_grid_retry.geom)
has 75 lines, five trimmed splines with hatched profiles, and grid and clearance
constraints. Each trial restored the valid sketch, placed the caret at the start of
`Guide0` in `on P0 Guide0 at 0.125`, and sent a native `g` key event.
The dropdown offered ten suggestions, with `Guide0` first.

Two runs interleaved 66 idle and 66 busy trials in total, after one setup
keystroke. Busy trials started a fresh solve on the ordinary preview worker.
The trace confirmed that `solve_until` was active at key delivery and when the
first visible dropdown row was built in all 66 busy trials. The source edit
cancelled the superseded solve through the ordinary cancellation path, and the
worker had stopped by the time Metal presented the dropdown. Idle trials
waited until the preview worker finished.

The trace joins the AppKit event timestamp, native dispatch, egui input,
completion query and item construction, first visible row, and the drawable's
Metal presentation timestamp. Timing begins at the synthetic native key event
and ends at display presentation as reported by Metal. Hardware keyboard
latency and physical display response are outside the measurement. The table
uses milliseconds and the nearest-rank 95th percentile.

| Interval | Idle median | Idle p95 | Busy median | Busy p95 |
| --- | ---: | ---: | ---: | ---: |
| AppKit event to dropdown presentation | 31.61 | 40.85 | 32.37 | 38.44 |
| Native dispatch to egui input | 0.92 | 7.22 | 3.03 | 8.50 |
| Completion query and item construction | 0.026 | 0.042 | 0.027 | 0.041 |
| Drawable submission to presentation | 21.36 | 24.90 | 21.95 | 24.88 |

The longest measured event-to-presentation interval was 49.35 ms when
idle and 49.19 ms with a solve in progress. The busy median was 0.76 ms
higher for this keystroke. In the two runs, the busy median exceeded the idle
median by 1.30 and 1.28 ms, respectively, while the idle median varied by
4.87 ms between runs. Drawable submission to presentation accounted for most
of the median latency.

## Metadata edits

In an ARM64 macOS release build, a library probe alternated the original
[slotted flange](../examples/slotted-flange.geom) with a metadata-only edit
for 300 revisions per run. Each number is the median of five runs. Both paths
include parsing. The reuse path starts with a populated `PreviewSolver`.
These timings cover library work and exclude editor rendering and source-map
construction.

| Edit | Parse and full solve | Parse and reuse |
| --- | ---: | ---: |
| Consistently rename one mounting hole | 1,605.7 ms | 4.8 ms |
| Insert a comment before the sketch | 1,607.6 ms | 4.5 ms |

## Independent circle size edits

The same release-build probe alternated the [bracket](../examples/bracket.geom)
between a 10 mm and an 18 mm hole diameter for 300 revisions per run.
The median of five runs was **181.1 ms** for parsing and full solves and
**3.8 ms** for parsing and incremental updates. The dimensions keep the
solver normalization scale fixed in this workload. Incremental time includes
checking the retained branches and rebuilding profile topology.

## Independent edits in a sketch with hard grid constraints

An ARM64 macOS release probe alternated the X and Y coordinates of a fixed
point independent of a 10-unit horizontal rail. The rail's free endpoint
was constrained to a triangular grid with spacing 5. Both solves
published the two rail branches with the endpoint at exactly −10 or 10.
Each median covers five runs of 200 revisions and includes parsing.

| Path | Time per 200 revisions |
| --- | ---: |
| Fresh solve on each edit | 73.1 ms |
| Incremental preview retaining the rail's lattice sites | 3.2 ms |

The incremental path resolves the edited point and validates both assembled
branches.

## Searching for new grid sites

An ARM64 macOS release probe used two and six independent rail assemblies on a
square grid with spacing 5. Each assembly had four points and seven constraint
statements. Two anchors defined a vertical construction datum. A signed
offset from the datum located the end of a horizontal rail. A perpendicular
rise ended at Y = 5. The rail and rise endpoints were both snapped. The probe
alternated the driving offset of the first rail between −10 and −15 while
holding the other offsets at −10. The assemblies started at X coordinates
spaced 30 units apart.

Both preview paths included parsing, source maps, and point mobility.
Each timed edit checked solved status, zero degrees of freedom, and the
expected exact positions of all snapped endpoints. Measurements are medians
of five runs, after an initial solve, with the two paths alternating order.

| Assemblies | Constraint statements | Site groups searched, fresh → scoped | Fresh per edit | Scoped per edit | Edits per run |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 14 | 4 → 2 | 2.32 ms | 0.61 ms | 50 |
| 6 | 42 | 12 → 2 | 12.89 ms | 0.86 ms | 20 |

The edited assembly accounts for eight active scalars in both workloads.
The probe measures preview work through the library and excludes UI scheduling
and drawing.

### Refinement with pinned coordinates

A four-second CPU sample of the six-assembly release probe at `f75ce2c`
identified matrix elimination, finite-difference Jacobian construction,
and rank analysis among the most sampled functions. Fresh and scoped
refinement now share the same active-column mapping and skip infeasible
site proposals before iterating when a hard constraint reads only fixed
coordinates. Published rank and mobility still account for hard equality rows,
including the pins.

The pinned normal matrix for the six-assembly probe has 24 instead of 48
rows in a fresh solve, and 4 instead of 8 in a scoped solve. The relaxed
search still includes the coordinates that will be pinned. Both release
builds ran the same correctness checks and preview stages described above.

| Constraint statements | Fresh before | Fresh after | Scoped before | Scoped after | Edits per run |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 14 | 2.30 ms | 1.40 ms | 0.61 ms | 0.43 ms | 150 |
| 42 | 12.86 ms | 7.80 ms | 0.87 ms | 0.54 ms | 120 |

Times are medians per edit across five runs on ARM64 macOS.

### Reusing equality rank and mobility

The release probe extended the six rail assemblies to 54 constraint
statements by adding a circle in each assembly. A midpoint constraint
linked its center to the rail anchor and the perpendicular rise endpoint.
The probe alternated one signed rail offset and checked the exact grid
coordinates, circle centers, point mobility, and zero degrees of freedom
after every edit. The regression test also exercises a free axis and
diagnostic remapping. Each median covers five runs of 100 edits on ARM64
macOS through parsing, source mapping, solving, and mobility publication.

| Solver build | Fresh preview per edit | Scoped preview per edit |
| --- | ---: | ---: |
| Before component rank reuse (`b9a651d`) | 12.34 ms | 0.76 ms |
| With component rank reuse | 12.37 ms | 0.55 ms |

The first scoped edit builds the cache. Following edits can retain rank and
mobility for the five unchanged assemblies while checking the current
geometry and source diagnostics.

## Retaining profiles after a construction edit

An ARM64 macOS release probe assembled a sketch with a hatched plate,
24 circular holes, and an independent construction segment after moving
the segment's endpoint. Both paths assembled the same solved geometry and
checked the profile and hatch counts. The timings are medians of five runs
of 2,500 assemblies and exclude parsing and constraint solving.

| Derived work | Time per 2,500 assemblies |
| --- | ---: |
| Rebuild profiles and resolve hatching | 82.5 ms |
| Compare boundary inputs and reuse profiles and hatch resolution | 2.8 ms |

The reuse path checks the assembled boundaries and retains their existing
profile and hatch data. Hatch strokes are still clipped when rendered.

The same sketch also exercised the library work done by the preview worker.
The probe alternated the construction endpoint between `(12, 80)` and
`(16, 80)` and checked the new endpoint, solved status, degrees of freedom,
and profile and hatch counts on each edit. Both paths built the source map
and attached point mobility. These medians cover five runs of 500 edits on
ARM64 macOS at commit `ba40cc1`, in a release build.

| Preview path | Time per 500 edits | Time per edit |
| --- | ---: | ---: |
| Fresh solve for each edit | 2,493.4 ms | 4.99 ms |
| Retained preview solver | 302.5 ms | 0.60 ms |

The retained path includes both scoped solving and derived-result reuse.
The probe excludes UI scheduling, drawing, and GPU work.

## Native profiling

Use the built-in bracket example and compare builds with the same Cargo profile
and window conditions. On macOS, use `sample` to inspect active stacks and
`ps -o time,%cpu,rss -p <pid>` at both ends of an idle interval. Instruments'
CPU Counters template can capture hardware counters separately. Compare physical
footprint across fresh launches and repeat measurements before attributing a
change to the editor.

Over one five-second bracket idle comparison, cumulative CPU time increased by
0.01 s in the baseline and by 0.00 s in the updated build at `ps` precision.
Both displayed 0.0% CPU. Pending solves now wake the UI on completion or failure
without a repeating status animation. Native memory samples varied between runs,
so they did not establish an overall footprint reduction.

### Editor memory and redraws

Release probes on an Apple M1 Pro opened the five-panel fixture in a
1,180 × 740 point window at 2× scale, exercised completion, and then
left the source pane focused. In one matched 12-second interval per
build, neither editor submitted a frame or accumulated CPU time at
`ps` precision. These are native process measurements and can vary
with memory pressure and compositor activity.

| Settled measurement | Before | After |
| --- | ---: | ---: |
| Resident memory at end of interval | 124.0 MiB | 96.1 MiB |
| Physical footprint | 82 MiB | 69 MiB |
| Peak physical footprint | 97 MiB | 88 MiB |
| Core Graphics image backing | 8,208 KiB | 2,064 KiB |

The bundled editor uses its multi-resolution macOS app icon.
The standalone editor retains the full bitmap for its fallback icon
and gives it a 256-point logical size. eframe skips its default icon
setup. The completion index derives each line's incoming state from
the preceding line and keeps 104 bytes of metadata per indexed line,
down from 160 on ARM64, excluding text and declaration allocations.
Opening another document releases the previous completion index.
The workspace counts diagnostics once per redraw without building a
temporary collection.

The five-panel keystroke rerun retained 86 baseline and 82 updated
samples after filtering for valid dropdown frames and the requested
solver state. The grammar query and item construction took 0.013 ms
at the median with a solve running in both builds. Event-to-presentation
medians were 41.2 and 41.7 ms when idle, and 46.8 and 56.4 ms with a
solve running. In the alternating short batches alone, the busy
medians were 62.9 and 59.4 ms. Presentation and input delivery varied
between batches, and these runs do not establish stable native tail
latency. The earlier buffer-count trial selected eframe's existing
low-latency surface configuration, so both sides already used two
drawables at the settled window size.

### Metal presentation during completion

On the same five-panel sketch, an ARM64 macOS release probe alternated
FIFO and immediate presentation in one native window. It recorded
AppKit dispatch, egui input, visible row construction, Metal drawable
acquisition, submission, and presentation. The modes each kept two
drawables at the settled window size. The comparison included 51 FIFO
and 48 immediate trials with the solver active at native key dispatch.
The other 52 trials per mode were idle. Four busy attempts lacked
solver overlap at native dispatch. Metal skipped the first dropdown
drawable in one immediate trial.

| Busy interval | FIFO median | FIFO p95 | Immediate median | Immediate p95 |
| --- | ---: | ---: | ---: | ---: |
| AppKit key event to presentation | 41.58 ms | 59.70 ms | 36.92 ms | 53.62 ms |
| Acquire drawable for the dropdown frame | 0.04 ms | 7.05 ms | 0.02 ms | 4.11 ms |
| Submit drawable to presentation | 23.50 ms | 36.06 ms | 16.70 ms | 30.37 ms |
| Completion query and item construction | 0.017 ms | 0.045 ms | 0.014 ms | 0.032 ms |

The largest busy FIFO trial took 100.13 ms, including 56.27 ms
from native dispatch to egui input. No drawable acquisition overlapped
that interval. The largest immediate trial took 72.92 ms. Idle median
event-to-presentation fell from 39.99 to 33.99 ms. The busy median
improved in three of four adjacent mode comparisons. The trace
distinguishes input scheduling from time spent waiting for the drawable
and its presentation.

Each mode submitted zero frames during a settled 12-second idle
sample at 0.0% CPU. RSS was 98.8 MiB with FIFO and 98.6 MiB with
immediate presentation. Physical footprint was 71 and 70 MiB,
respectively, including 27 MiB in IOSurfaces. The macOS editor now
requests WGPU's automatic no-vsync mode, which selects immediate
presentation on supported Metal surfaces and can fall back to FIFO.
Immediate presentation can show tearing during motion. The probe
measures presentation timing and does not assess physical scanout.

## Coupled conic and spline edits

A release-mode probe on ARM64 macOS alternated edits to a sketch with 22 hard
constraint statements, four closed profiles, and five conic or spline
declarations plus an ellipse guide. The ellipse trim shares its axis tips
with two lines and has a signed sweep. The rational spline has a bounded trim
with three constrained parameter points. Independent parabolic and
hyperbolic sections also have constrained endpoints and hatching.

Timings are medians of five runs of 40 edits, after warming the preview
session. The full preview column includes parsing, source maps, and mobility.
The solve column starts after parsing and includes mobility publication.
The regression tests separately compare the same edits against fresh solves,
including degrees of freedom, diagnostics, curve samples, profiles, and
hatching. They verify that unaffected coordinates are retained exactly.

| Edit | Fresh solve | Scoped solve | Fresh preview | Scoped preview |
| --- | ---: | ---: | ---: | ---: |
| Ellipse semimajor axis | 40.56 ms | 1.08 ms | 40.61 ms | 1.11 ms |
| Rational spline weight | 32.75 ms | 24.17 ms | 32.79 ms | 24.21 ms |

`cargo test --release --locked --lib coupled_curve_preview_timings -- --ignored --nocapture`
runs the probe. The measurements exclude UI scheduling and drawing.

### Dragging a conic point

The native measurements in this section describe earlier scheduling
strategies. See [editor solve scheduling](#editor-solve-scheduling)
for the current worker behavior.

The canvas paints the drag target in the same frame that handles pointer
movement. The curve and hatching follow the most recent feasible solve for
that gesture. The worker finishes one draft at a time and coalesces further
movement into the latest draft. Only an exact revision can publish source
diagnostics or be used as the committed solve on release. If the final
revision is still in flight, release keeps that solve and the target marker.

The editor regression draws the target at point B's requested position in
the elliptic-trim example with the solver held at the original geometry.
Separate tests cover superseded drafts, cancellation, and release while the
final solve is in flight.

A native ARM64 macOS debug build replayed pointer events through eframe's
`raw_input_hook` while dragging B in [Elliptic trim](../examples/elliptic-trim.geom).
The probe timed each event until the first native WGPU present call for
the frame containing the new ellipse and hatch strokes. This measures
application input through surface presentation. Display scanout is outside
the measurement.

Three runs per version each used 20 vertical moves followed by four moves
with three logical pixels of sideways offset. Curve and hatch painting
took about 0.06 ms per updated frame. Most of the latency came from
scheduling the solve and presenting its result. Starting the worker in the
input frame removes a wait for another redraw. Constraining B's edit to
the perpendicular axis, while the center and other tip are hard locked,
keeps sideways pointer motion from invalidating the ellipse.

| Native measurement | Before | After |
| --- | ---: | ---: |
| Input to present, median | 24.52 ms | 16.19 ms |
| Input to present, 95th percentile | 33.21 ms | 40.59 ms |
| Vertical moves presented within 16.67 ms | 0 / 60 | 53 / 60 |
| Sideways-offset sequences | Stalled at first offset in all three runs | 12 / 12 redrawn, 15.56–16.70 ms |

Tail latency remained variable across runs. The probe replayed input and
observed real native rendering without relying on wall-clock timings of
the desktop automation commands.

#### Same-frame ellipse redraw

A follow-up native trace timed worker dispatch, worker execution, canvas
painting, and WGPU presentation. Processing a draft in the worker took
0.77 ms at the median and 1.38 ms at the slowest in the five-run replay.
The old path presented the previous drawing once before the updated
curve on all 100 vertical samples. Even a fast worker therefore needed
a second frame.

For a small ellipse sketch with directly driven point coordinates and
sweeps, the editor now validates the draft and builds its outline and
hatching before painting the input frame. Hard constraints, geometry
validity, and equality rank are checked before publication. Drafts that
need numerical search still use the coalescing worker.

Five matched native runs per build used the same 20 vertical and four
sideways-offset moves per run. The baseline here was rerun at `2dec17d`.
Times run from replayed app input to WGPU presentation.

| Input | Baseline median | Baseline p95 | Same-frame median | Same-frame p95 | Within 16.67 ms, before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vertical | 16.16 ms | 19.55 ms | 7.78 ms | 8.55 ms | 90/100 → 100/100 |
| All moves | 16.18 ms | 18.21 ms | 7.82 ms | 10.59 ms | 110/120 → 115/120 |

Five moves near the transition to sideways offset still took
27.8–31.6 ms to present after the canvas had already produced the updated
curve and hatching. The table includes these samples.

#### Direct drags across geometry types

The in-frame direct solve validates small sketches whose scalar inputs
are fixed by hard point coordinates, circle sizes, or signed sweeps.
This admission rule includes lines, circles, circular arcs, conics, and
small untrimmed splines. It rebuilds the full profile and hatching from
the validated geometry. Grid search and expensive spline trims stay in
the worker.

The native WGPU replay moved point B in a hatched triangle, a closed
profile with a semicircular edge, and a rational quadratic spline whose
moving control changes the hatch boundary. These debug-build results
use three launches per fixture and compare the first 20 moves per
launch. Three updated frames across the corpus had no observed present
call during the corresponding input interval. They count as misses in
the one-frame column.

| Sketch | Worker p95 | Direct p95 among presented frames | Direct within 16.67 ms |
| --- | ---: | ---: | ---: |
| Hatched lines | 16.38 ms | 8.09 ms | 59/60 |
| Arc profile | 16.73 ms | 8.11 ms | 59/60 |
| Rational spline | 33.88 ms | 8.43 ms | 59/60 |

#### Coupled drag previews

When a draft needs numerical solving, the canvas can follow the previous
feasible configuration. It starts at the last drawn solution, pins
the directly driven scalars, and runs a bounded refinement over the free
columns. This path validates hard constraints and produces geometry,
profiles, and hatching. Release runs the usual solver for the committed
report and alternatives. Larger affected components and drafts that
run out of time or fail validation use the background worker.

Each fixture received 20 measured native pointer moves per launch across
three launches per build. The timing is from app input to WGPU present,
with the updated geometry painted in the presented frame.

| Coupled sketch | Constraint statements | Worker p95 | In-frame p95 | Within 16.67 ms, before → after |
| --- | ---: | ---: | ---: | ---: |
| [Hatched line profile](../tests/fixtures/drag/coupled_lines.geom) | 8 | 24.80 ms | 8.67 ms | 9/60 → 60/60 |
| [Arc center, sweep bound, and incidence](../tests/fixtures/drag/coupled_arc.geom) | 8 | 32.92 ms | 8.42 ms | 2/60 → 60/60 |
| [Arc, joined cubics, and derived points](../tests/fixtures/drag/coupled_mixed.geom) | 18 | 45.28 ms | 9.73 ms | 0/60 → 58/60 |

Both slower frames in the mixed sketch still painted the changed geometry
in the input frame. The maximum input-to-present latency was 30.35 ms.
The regression fixtures compare positions, sweeps, profiles, and clipped
hatch strokes against independent fresh solves.

#### Larger trimmed-spline drags

The [five-panel fixture](../tests/fixtures/drag/trimmed_panels.geom)
has 70 scalar parameters, five trimmed cubic splines, and 35 constraint
statements. Dragging a control changes the associated trim and its
hatching. The editor now refines only the connected panel, substitutes
explicit spline incidence where the controls are known, and retains
the other four panels' coordinates and curve shapes. The assembled
drawing still passes the full hard-constraint check.

On the same instrumented ARM64 macOS debug build, three runs of 20 moves
per path gave **174.55 ms p95** with the worker forced and **13.47 ms p95**
with scoped in-frame refinement. All 60 scoped samples presented
within 16.67 ms. The timing ends at WGPU presentation.


#### Dragging lattice-constrained frames

The [five-frame fixture](../tests/fixtures/drag/grid_frames.geom) has
55 scalar parameters, 50 constraint statements, and ten snapped
vertices. Moving B changes two sites on the first frame and moves the
center of its hole. The other four frames keep their exact sites.
A hard snap also restricts the point's drag target when the optional
canvas snap toggle is off.

The in-frame path refines the connected component continuously and
validates nearby lattice assignments, starting with the nearest. The
worker owns broader site search when the local budget runs out. Tests
compare the result with fresh square, triangular, and hexagonal solves
and verify rejection when a hard coordinate falls between sites.

Native replay measured 20 moves per run across three runs per path.
The triangular fixture uses the same five frames with the upper
edge on a triangular grid row.

| Lattice | Worker p95 | In-frame p95 | Within 16.67 ms, before → after |
| --- | ---: | ---: | ---: |
| Square | 24.91 ms | 10.92 ms | 47/60 → 58/60 |
| Triangular | 18.98 ms | 13.23 ms | 53/60 → 58/60 |

One square-grid frame had no observed present call during its input
interval and counts as a miss. The timings end at WGPU presentation.

#### When the nearest lattice row fails

The [mixed fixture](../tests/fixtures/drag/trimmed_grid_retry.geom)
has 74 scalar parameters, 42 constraint statements, and five hatched
trimmed-spline panels. The moved spline sets a clearance floor for
two snapped points joined by a horizontal line. In the replay the
nearest row is 1.5, below the floor. Both points must instead use row
2.0. A fresh unpinned solve confirmed that assignment and all five
profiles.

The in-frame retry filters out sites that would change a driven
coordinate. It rejects assignments that violate hard rows whose
inputs are already known, then validates an assembled candidate before
drawing it. The other four panels retain their curve shapes. If the
retry runs out of time or returns no valid assignment, the worker
still performs the broader search.

The native replay compared 20 moves with the retry disabled and 60
moves across three launches with it enabled. The nearest assignment
failed on every move. These timings go from app input to WGPU present
and exclude display scanout and sketch startup.

| Path | Median | p95 | Within 16.67 ms |
| --- | ---: | ---: | ---: |
| Nearest only, then worker search | 3.53 s | 4.03 s | 0/20 |
| Retry nearby assignments in-frame | 8.98 ms | 13.91 ms | 59/60 |

One move in the updated trace still dispatched to the worker and took
3.59 seconds to present.

## Cold solve with trimmed splines and grid constraints

A fresh release CLI process solved the
[mixed five-panel fixture](../tests/fixtures/drag/trimmed_grid_retry.geom)
and wrote its JSON report. The baseline at `214878f` had a median of
**2,539.9 ms** across seven runs on ARM64 macOS. An instrumented run
spent 2,182 ms in the continuous relaxation and 368 ms trying grid
assignments. A CPU sample concentrated in spline root isolation and
its allocations.

When both trim endpoints have hard constraints at explicit parameters
on the guide, the refinement can omit the duplicate trim-incidence
rows. It still checks the complete constraint graph, including trim
ambiguity, and uses that graph for rank and diagnostics. The median
fell to **258.2 ms**. The result retained five profiles and five hatch
regions, identical diagnostics, and the exact sites `(0, 2)` and
`(1, 2)`. The largest difference in the reported geometry was
1.3 × 10⁻¹² sketch units.

The grid search now checks linear hard rows whose coordinates are
already known from site pins and driven geometry. It keeps the proposal
order and budget and can retry the original search if the check leaves
no feasible result. In an instrumented release run this ruled out 15 of
16 assignments before numerical refinement. The assignment phase fell
from 211 ms after the trim change to 6.3 ms with the precheck.

An interleaved release comparison warmed each executable once, then
started a fresh CLI process for each of seven solves. Each execution
included parsing, solving, and JSON output.

| Build | Median |
| --- | ---: |
| Baseline (`214878f`) | 2,533.8 ms |
| Reduced trim refinement (`dcf5f89`) | 256.2 ms |
| Reduced trim refinement and grid precheck | 53.0 ms |

The final build matched the baseline's status, degrees of freedom,
diagnostics, five profiles, and two exact lattice sites. It also matched
all 27 SVG hatch strokes within 2.4 × 10⁻¹² sketch units.

## Editor solve scheduling

The editor sends initial solves, source edits, and drag drafts to a
background worker. Direct drag validation and bounded refinement run
there too. While the worker runs, the canvas keeps the most recent
geometry and draws the dragged point at the pointer target. Completion
wakes the UI and applies the result to the matching source revision or
active drag. The editor coalesces pointer updates to the latest pending
draft. Releasing a refined draft queues a full solve for its diagnostics
and solution choices.

When opening a document with a visible preview pane, the first UI pass
uses up to the remainder of a 2 ms budget to collect a fast worker result.
If it arrives, egui redraws the canvas, status, and source links together
in that frame. Longer solves continue on the worker and wake the editor
when they finish.

## Solver refactor performance check

On ARM64 macOS, the solver refactor was compared with `c48cf90` in
interleaved release runs. Cold CLI runs include parsing and JSON output,
with 15 fresh processes per build and sketch. Drag timings measure
the library solve of already parsed drafts, including derived geometry.
They report the median of seven runs of 1,200 edits and exclude UI
scheduling and presentation.

| Sketch | Cold median before → after | Drag p95 before → after |
| --- | ---: | ---: |
| Elliptic trim | 3.99 → 3.84 ms | 6.8 → 6.5 µs |
| Coupled arc and splines | 7.63 → 7.77 ms | 294 → 291 µs |
| Trimmed splines and lattice retry | 53.02 → 53.24 ms | 417 → 421 µs |

All seven fixtures produced identical JSON reports before and after.
For the three measured drag fixtures, the SVG output and the digests
of the drag geometry and clipped hatch strokes also matched.
