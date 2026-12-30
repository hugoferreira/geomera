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
highlight cache retains up to 512 lines and 128 KiB of source text.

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
