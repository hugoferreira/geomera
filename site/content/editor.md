editor/
Editor
development
Native editor
Edit sketch source and act directly on the same solved geometry.

The editor below follows the development version. For the downloadable
v0.1.0 app, use the [release’s editor guide](/releases/v0.1.0/usage/#desktop-editor).

## See the workspace

{{editor-screenshot}}

Use the source pane to author constraints and the preview to inspect
their result. Edits schedule a solve in the background. The status shows
the current result or source diagnostic. If the current source cannot
solve, the editor keeps the last solved preview visible. Exports follow
the current feasible branch.

## Open, save, and navigate

On macOS, use **File → Open** (⌘O), **New Sketch** (⌘N),
**Save** (⌘S), or **Save As** (⇧⌘S). On other platforms use Ctrl+S to
save from either pane. The app asks before replacing unsaved source.
Drag the preview to pan and scroll to zoom around the pointer. Use
**Fit Sketch to View** (⌘0 on macOS) to restore the viewport. On a
narrow window switch between **Source** and **Preview**. On macOS,
⌘1 and ⌘2 select those views.

## Edit geometry and dimensions

Select a point or path in the preview to find its declaration. Click a
dimension label with a unique numeric driving target, then type to update
it in source. Labels for solved reference measurements point back to the
render row or entity. Edit named parameters in source.

Drag a movable point with the primary button. The editor updates its
position target or writes a position preference for a free coordinate.
Escape cancels the gesture and one undo reverses a completed drag.
The following repository recordings use the release-era editor and
show how a canvas edit updates geometry.

{{clip slotted-flange-drag}}

[Open the flange sketch](/examples/slotted-flange/) ·
[Canvas close-up](/media/slotted-flange-drag-detail.mp4)

{{clip hatched-spline-drag}}

{{spline-screenshot}}

[Open the rational spline](/examples/rational-quarter-circle/)

## Write with completion and illustrated help

Press Ctrl+Space to open completion, the arrow keys to select, and Tab
or Enter to accept. At `line AB =`, completion offers eligible point
names. At `on P`, it offers applicable paths and axes. After a dot,
it offers properties such as `.center` and `.length` for the
entity at the cursor. Hover over a keyword or property to see its
syntax and a small drawing. Open **Diagnostics** in the status bar
to follow a source location, or click the degrees-of-freedom count
to inspect local motion.

## Inspect constraints, grids, and branches

Turn on **Constraints** to see canvas markers. Use kind and mode filters
to inspect the relations that matter. Click a marker to select the
source statement and highlight its operands.

The **Grid** menu controls lines, points, and opacity. A grid declaration
sets the sketch grid’s spacing and shape. **Snap while dragging** rounds
an editable drag target. A `snap` row under `constrain` requires grid
membership in the solve. Use `construction on` under `render` to see
construction entities. Use the **Solution** selector to choose a
sampled branch for [a linkage](/examples/linkage-branches/).

## Copy or export

Open the overlapping-sheets menu for **Copy sketch source**,
**Copy drawing as SVG**, or **Copy drawing as DXF**. The drawing uses
the selected branch. For repeatable exports and CAD sketch JSON,
use the [CLI guide](/integrations/#cli).

| Action | Shortcut |
| --- | --- |
| Save | ⌘S on macOS, Ctrl+S elsewhere |
| Find in source | ⌘F on macOS, Ctrl+F elsewhere |
| Complete an operand | Ctrl+Space, then Tab or Enter |
| Fit sketch to view | ⌘0 on macOS |
| Focus source or preview | ⌘1 or ⌘2 on macOS |
| Cancel a drag | Escape |

[Editor usage reference](/integrations/usage/#desktop-editor) ·
[Editor performance and measurements](/internals/performance/)
