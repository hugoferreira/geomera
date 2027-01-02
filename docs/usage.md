# Using Geomera

## Install Geomera

On Apple silicon, download the ZIP from the [latest GitHub release](https://github.com/hugoferreira/geomera/releases/latest).
Extract it and open **Geomera.app** to try the built-in bracket. The same
folder contains the `geomera` CLI and an **Examples** directory. From that
folder, run `./geomera solve Examples/bracket.geom` to inspect a sketch, or
`./geomera mcp` to start the stdio server.

For a source build, install Rust 1.95 or later and check out the repository.
Run the commands from the directory containing `Cargo.toml`. Use
`cargo build --locked --bin geomera` to get a CLI binary in `target/debug`.
For help with the binary, run `geomera --help`, `geomera solve --help`, or
`geomera export --help`.

## Inspect a solve

```sh
cargo run --locked -- solve examples/bracket.geom
cat examples/bracket.geom | cargo run --locked -- solve - --json
```

`solve --json` emits one object on stdout. It contains numeric
`schema_version: 1`, a boolean `ok`, and either a `report` or an `error`.
The report contains `status`, `degrees_of_freedom` (integer or null),
`max_residual` (number or null when no numerical search ran), `diagnostics`,
`geometry` (object or null), and `alternatives` (array of geometry objects).
Each diagnostic and error contains `code`, `line` (one-based or null), and
`message`. Consumers can ignore unknown fields.

## Export a sketch

```sh
cargo run --locked -- export examples/bracket.geom --format dxf > bracket.dxf
cargo run --locked -- export examples/bracket.geom --format cad-json --branch 2 > bracket.json
```

Exports go to stdout and diagnostics go to stderr. Use `-` as the input
path to supply sketch source through a pipe. Commands take one sketch per
invocation and run without prompts. SVG is the default export format.

| Format | Contents |
| --- | --- |
| `svg` | A standalone image with lines, circles, arc paths, isolated points, and optional dimension labels. |
| `dxf` | A text drawing with model units, line, circle, and arc entities, isolated points, and optional text labels. Construction entities use a separate layer. |
| `cad-json` | A versioned Geomera interchange object with `schema_version`, `branch`, `sketch` (typed IR), and `geometry`. Geometry includes y-up coordinates, connectivity and profile nesting. The sketch retains the input relations. Import into a particular CAD application requires an adapter. |

Line and arc point references and profile boundary members in CAD sketch JSON use zero-based
indices into their respective geometry arrays. The typed IR stores separate
point, line, circle, and arc arrays in declaration order, and its constraint operands
refer to entries by index. Branch zero selects the preferred geometry.
Positive indices select from the alternatives in report order.

Explicit dimension rows include a `driver` in both the sketch and solved
geometry when exactly one dimensional constraint matches. Its one-based
`constraint_line` identifies the constraint by its `line` field. `soft`
identifies preferences. `literal` holds a numeric target as written, in
sketch units or clockwise-positive degrees. Expression targets use the
linked constraint. Reference measurements and ambiguous matches omit
`driver`.
A diameter drawn across a section stores `format: "diameter_span"` alongside
the underlying aligned or projected measure. Projected spans retain their
ordered operands and axis.

An explicit linear dimension row with a fixed placement also stores its
perpendicular `offset` in sketch units alongside `side`. SVG and DXF
exports report unresolved dimension placements and fixed label collisions
on CLI stderr or in the MCP diagnostics content.

Centerlines and center marks use a dedicated drafting group in SVG and
the `DRAFTING` layer in DXF. CAD sketch JSON retains the typed
`drafting_annotations` with their source lines and solved feature
references.

An arc records the point indices `start`, `end`, and `center`. A solved arc
also records `radius` in sketch units and signed `sweep` in y-up radians.
Numeric angle and sweep operands in the typed IR use y-up degrees.
Both export forms use positive values for counterclockwise turns. The arc
declaration leaves direction to the constraints and the solved sweep.
Profiles that include arcs use a boundary with `kind: "path"` and an ordered
`edges` array. Each edge refers to a line or arc by index and records whether
traversal reverses its declared direction. Sketches without arcs omit the
`arcs` arrays. See the [rounded slot](../examples/rounded-slot.geom).

When explicit hard coincidence joins named points, `geometry.point_vertices`
maps each original point index to its profile vertex index. It is omitted
when every point is its own vertex. New planar constraints use the `planar`
tag with a nested relation and typed operands. Existing tags retain their
operand formats.
When a relation selects one arc's supporting circle, its round-curve
operand can have kind `supporting_arc`. A line's infinite support uses
kind `line` where a bounded segment would use `segment`.

A line or arc declared with `---` uses a dashed line style in SVG and DXF. Its
typed IR and solved records carry `"style": "dashed"` in CAD sketch
JSON. An omitted `style` field uses the default stroke.

| CLI exit status | Meaning |
| --- | --- |
| 0 | Feasible result, including an underdetermined sketch. |
| 1 | I/O or serialization failure. |
| 2 | Invalid command or arguments. |
| 3 | Sketch source failed validation. |
| 4 | No feasible geometry was found, or an export branch was unavailable. |

## Desktop editor

To run from source, use one of these commands.

```sh
cargo run --locked --features editor --bin geomera-editor
cargo run --locked --features editor --bin geomera-editor -- examples/bracket.geom
```

The first command opens the built-in bracket. The second opens a local sketch
file and enables **Save** when the source changes. Use Ctrl+S, or Command+S
on macOS, to save from either pane. If a file changed on disk, the editor keeps
the source in memory and shows the conflict in **Diagnostics**.

### macOS menus

Use **File → Open** (Command+O) to load a sketch, **File → New Sketch**
(Command+N) to start another, or **File → Save As** (Shift+Command+S) to
save a separate copy. If the current sketch has unsaved changes, the editor
asks whether to save before replacing it or closing the window.
Use Command+1 for **Show Source**, Command+2 for **Show Preview**, and
Command+0 for **Fit Sketch to View**. **View → Toggle Diagnostics** opens
or closes the diagnostics panel. **Geomera → About Geomera** shows the
version and opens the bundled license.

### Write and inspect sketch source

Editing the source updates the preview in the background. While a solve is
pending, or while the source has no solution, the canvas keeps the last
solved drawing visible. The status bar shows the current solve or diagnostics.
Canvas edits and drawing exports become available when the current source
solves again. On a narrow window,
switch between **Source** and **Preview** using the workspace tabs. On a wider
window, drag the divider to resize the panes. Use Ctrl+F, or Command+F on macOS,
to find text in **Source**, which also supports replace, undo, and folding by
indentation. Type a keyword prefix for suggestions or press Ctrl+Space
to open the completion list. Use the wheel or scrollbar to browse, the
arrow keys or Page Up and Page Down to select, and Tab or Enter to accept.
In geometry declarations, `line AB =` offers named points. After
`arc Cap = A -- B around`, the list offers named points distinct from
both endpoints. Conic and spline declarations offer the appropriate
points, guide paths, and keywords as you enter each operand.
After a point reference and `=`, the list offers point placement syntax and
references from the sketch. In `midpoint(`, choose a point reference to start
the two-point form or a circular arc for the single-argument form. After the
comma, the list offers point references and shows the two-point syntax.
After a constraint keyword and a space, suggestions can narrow by operand.
`parallel` and `perpendicular` offer lines, while `on A` offers paths, applicable
`.support` references, and the sketch axes. Operand suggestions are also
available for `horizontal`, `vertical`, `collinear`, `before`, and `length`.
For `tangent AB`, the list offers circles, arcs, and curves that can use an
explicit contact point. It also suggests qualifiers such as `left`, `external`,
or `at` where they apply. Other forms include `gap`, `along`, `continue`,
`symmetric`, `smooth`, `refract`, `snap`, distance and angle operands, fixed
geometry, rigid groups, and derived points. Value positions offer named
parameters where the grammar accepts them.
Type a dot after an entity name for property completions. Hover over a
declaration keyword, constraint, property, `origin`, or a sketch axis for
contextual help. The illustrations show which geometry is involved. Point
and path references use their declaration colors, and `.x` and `.y` match
the corresponding sketch axis colors. Open **Diagnostics** in the status
bar for explanations and links to affected source lines. Click the
degrees-of-freedom count to see which points, circle sizes or centers,
and arc sweeps can still vary near the current solution. Some movements
are linked.

### Work on the canvas

Use **Grid** in the top toolbar to show **Lines**, **Points**, or **Off**.
**Grid opacity** starts at 50% and applies to lines and points for the current
editor session. At 0%, only the axes remain. The grid is anchored at the sketch
origin. A [grid declaration](language.md#grid) sets the shape and spacing for
that sketch. Otherwise, choose **Square**, **Triangular**, or **Hexagonal**
under **Shape** to use an adaptive grid.
Enable **Snap while dragging** to move an editable point target to the nearest
eligible grid site. This also works with the grid hidden. The spacing stays
fixed during a drag and appears in the canvas legend. Snap settings do not add
constraints to the sketch. **Off** hides the grid and axes while
keeping the pointer coordinates visible. Drag to pan, scroll to zoom around
the pointer, or use the zoom controls and **Fit sketch to view**. When the same constraints
allow several configurations, the **Solution** selector switches between the ones the
solver found. The overlapping-sheets icon opens a clipboard menu with
**Copy sketch source**, **Copy drawing as SVG**, and **Copy drawing as DXF**.
Both drawing formats use the solution displayed on the canvas.

Click a point or the stroke of a line, arc, or circle in **Preview** to show
its name on the canvas and select its declaration in **Source**. Point
handles take priority over strokes. Click again
to cycle through overlapping entities. Select an entity name or an endpoint
reference in a declaration to highlight its geometry. Click a dimension
label with a unique numeric target, then type to replace the selected
number in **Source**. A reference label selects its render row or entity
declaration. Place the source cursor on a linked target or render row to
highlight both the dimension and its geometry.

Hover over a movable point until the cursor shows an open hand, then drag
with the primary button. Try the [drag-point example](../examples/drag-point.geom).
Its free endpoint moves horizontally while the origin stays fixed. When a
free coordinate has no target, the editor adds a `prefer` row for that
coordinate so the sketch keeps its existing hard constraints. A unique
numeric target such as `A = (5, 10)` can still be edited by dragging its point.
This also works on a point initializer. In `point A = (width / 2, 20)`,
dragging can change the second coordinate. Edit `width` or the coordinate
expression in source to change the first coordinate.
Escape cancels the drag, and one undo reverses a completed drag.
The view stays in place after release. Use **Fit sketch to view** to recenter.
When the preview already has a solve for the final drag position, the editor
keeps that drawing as it commits the edit. If the solve is still pending,
the target marker remains visible until the result arrives.
If several statements set the same coordinate, right-click the point to
inspect them.

Use **Constraints** beside the grid control to show constraint markers.
Filter by relation type or by hard and soft mode. Hover over a marker to
see its constraint type and source line. Click it to select the statement
in the editor and highlight the geometry it constrains. A blue outline
marks the selected icon. Selecting a statement in the editor can also
highlight its geometry when markers are filtered or hidden. Markers sit
beside a visible operand. The canvas reports markers that lack space at
the current zoom.

When dimensions do not fit in the preview, the canvas counts the hidden
annotations. Automatic linear dimensions can move to the other side of
their span. Explicit sides stay fixed. Exports use drawing-space layout.

[Section hatching](language.md#section-hatching) appears behind the profile
outlines. The preview omits hatching when its spacing falls below three
logical points. SVG and DXF use the spacing in the sketch source.

The [icon study](editor-icon-study.md) shows the toolbar and constraint
glyphs together at two sizes.

## MCP server

Build `geomera` and configure your MCP client to start it with `mcp` as the
only argument. A typical stdio configuration looks like this.

```json
{
  "mcpServers": {
    "geomera": {
      "command": "/absolute/path/to/geomera/target/debug/geomera",
      "args": ["mcp"]
    }
  }
}
```

| Tool | Arguments | Result |
| --- | --- | --- |
| `solve_sketch` | `source` string | Versioned solve JSON as text content. |
| `export_sketch` | `source` string, `format` (`svg`, `dxf`, `cad-json`), optional `branch` integer | The requested artifact as text content. |

When hatch diagnostics apply to the selected branch, `export_sketch`
returns them as a second text item in JSON. The artifact stays in the
first text item.

Both tools accept source directly and make no filesystem or network calls.
Sketch errors set `isError` and return JSON diagnostics. The server uses
newline-delimited JSON-RPC over stdio and supports MCP initialization for
`2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`.
[Model Context Protocol stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)

## Rust library

Add the local package to the consuming project's dependencies and turn off
the CLI feature if the project only embeds the library.

```toml
geomera = { path = "../geomera", default-features = false }
```

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sketch = geomera::parse(geomera::BRACKET)?;
    let report = geomera::solve(&sketch);
    if let Some(geometry) = &report.geometry {
        std::fs::write("bracket.svg", geomera::render_svg(geometry))?;
    }
    Ok(())
}
```

For a source editor, build a `CompletionIndex` from sketch source and use
`replace_suffix` from the earliest edited line before querying completions.
Pass the index and the zero-based row to `CompletionQuery::complete`.
The index works with unfinished source. Use
`source_highlights_with_entity_kinds` for typed declarations and references,
and `SourceHighlight::bytes()` to retrieve each line-relative byte range.
See the [Rust upgrade notes](releases/v0.2.0.md#rust-library-and-automation).
