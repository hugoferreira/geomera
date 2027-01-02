# 0007 Linked source and canvas editing

## Status

Proposed.

Clicking points, lines, arcs, and circles reveals their declaration names
and shows the selected name beside the visible geometry.
Selecting declaration names and point references in line and arc declarations
highlights the matching geometry. Clicking a dimension label reveals its
unique target, explicit render row, or entity declaration. Moving the
source cursor onto a linked target or render row highlights the dimension
and its operands. Clicking an editable target focuses its selected number
in the source editor. Selecting a constraint statement highlights its
operands. The preview can show clickable constraint markers and filter them
by kind or by hard and soft mode. The source map identifies absolute
coordinate targets by point and axis, including competing targets on the
same axis. Point dragging edits unique targets with live source and solve
feedback. Escape cancels the edit and release records one undo entry.

## Context

The desktop editor solves sketch source in the background and displays the
selected solution branch in a passive preview. Canvas
dimension labels currently show computed measurements, so the label needs
a source link to identify an editable driving dimension.
[Editor and preview architecture](0004-local-mcp-and-editor-interfaces.md) ·
[Source editor](0005-egui-pop-source-editor.md) ·
[Render options](../language.md#rendering)

## Decision

Keep sketch source in `EditorState` as the single editable document. The
canvas reads geometry from the selected solution branch and sends explicit
text edits back through the source editor. Use the existing sketch syntax
and keep the edits local to the values the author chose.
[Sketch language design principles](../language.md#design-principles)

### Selection and overlays

Have the library's parser associate typed entities, point references,
constraints, and numeric operands with exact source ranges as it resolves
them. The desktop editor uses those ranges and the solve result from the
same source revision. It converts byte ranges to editor cursor positions,
including after multibyte text. The map belongs to the preview and needs
no change to exported CAD sketch JSON.

- Clicking a point or a visible line, arc, or circle stroke highlights the
  entity and reveals its declaration name. Point handles take priority over
  strokes. Repeated clicks cycle through overlapping entities. Clicking a
  driving-dimension label or a constraint icon reveals the corresponding
  value or statement. Keep pointer selection distinct from panning and
  make coincident point identities selectable.
- Moving the cursor in the source highlights the entity or point reference
  under it. A dimension value highlights its annotation and the measured
  geometry. A constraint keyword or statement selection highlights the
  constraint and its operands. Use the most specific mapped range under
  the cursor, and clear the canvas highlight when the cursor moves outside
  mapped text.
- Derive constraint icons from the typed relations and solved operands.
  Give each icon a readable name and an action to reveal its statement.
  Provide an all-constraints toggle and filters by relation kind and
  hard or soft constraint. Filters control the canvas overlay. Source
  selection can still highlight the operands of a filtered constraint.
  Keep overlapping annotations individually selectable.
  [Icon design system](0008-editor-icon-design-system.md)

Source links use typed source identities, including for coincident points
that share a profile vertex. Keep the last solved drawing visible while
the source is being solved or has no feasible geometry. The status bar
identifies the retained drawing and reports diagnostics for the current
source. Canvas edits and drawing exports require matching source ranges
and feasible geometry.

### Direct edits

- Show a grab cursor over a point with a movable coordinate or an
  unambiguous numeric position target. Edit existing numeric targets in
  place and preserve their hard or soft mode. For coordinates without a
  target, use the local hard-equality mobility from the current solve to
  decide which axes can receive new position preferences. Add those
  preferences with the existing `prefer` syntax. The `origin` keyword
  and rigid group reference coordinates stay intact. Show the current
  solved position or diagnostics alongside the requested position.
  Where several constraints supply a target for the same axis, surface
  the ambiguity and link to their source.
- Activate a driving-dimension label to focus its literal target in the
  source editor. Typing replaces the selected number in place, using
  the relation's existing units and sign convention. Expression targets
  and reference dimensions open their source for inspection. Where several
  constraints measure the same geometry, let the author choose the
  specific dimension.
- Make each completed drag one source undo operation. Escape restores
  the text from the start of a drag. Focused dimension edits use the
  editor's normal history. Preserve surrounding formatting and comments
  when replacing a selected value. Invalid or infeasible edits remain in
  the source buffer with diagnostics and undo.

Run drag and dimension solves off the UI thread. Coalesce drag updates and
track the gesture's numeric ranges through its own replacements so the
pointer can keep moving while the solver runs. Invalidate the gesture if
an unrelated edit changes its source revision. Publish results only for
the active document and current revision. A result requested during a
drag also carries its gesture identity. Canvas edits use the normal
dirty status and save workflow.

[ADR 0013](0013-grid-constraints-and-editor-snapping.md) proposes optional
grid snapping for numeric drag targets and a separate sketch constraint.

## Consequences

The parser supplies source identity and edit ranges. The desktop editor
owns hit testing, viewport integration, filtering, and source edit transactions.
The [graphical dimensions ADR](0010-graphical-dimensions.md) defines shared
dimension layout.
Precision of the source map determines which interactions are available.
The editor displays provisional replacements in a temporary read-only
buffer during the gesture. The committed source keeps its edit history.
On release the editor applies the changed numeric spans as one edit.
Solves for that provisional buffer carry both the gesture identity and
its revision. A stationary hold leaves the buffer and worker untouched.
Release reuses the accepted result when its draft matches the committed
edit.
Changing a value re-solves its relations, so moving one point or editing one
dimension can move other geometry. A drag gives authors direct access to
position targets already recorded in the sketch.

## Verification

Parser and editor tests check exact declaration and endpoint spans, distinct
coincident point identities, and revision checks for canvas selection. Canvas
tests exercise clicks on lines, arcs, and circles, point priority, overlap
cycling, and visibility at several zoom levels. Dimension tests check
literal, expression, and reference labels, along with exact source ranges
and ambiguous target handling. The editor test types over a focused literal,
checks the re-solved geometry, and undoes the edit. Drag tests exercise
provisional text, Escape, one-step undo and redo, an ambiguous axis, and
results from an earlier gesture.

- Select the middle point of `point A, B, C` on the canvas and verify that
  only `B` is highlighted in source. Move the cursor over a point reference,
  a dimension value, and a constraint keyword and check their corresponding
  canvas highlights. Repeat near a multibyte comment and with distinct
  coincident points.
- Drag a point with `A = (5, 10)` and with a single-axis assignment such as
  `A.x = 5`. Confirm that only eligible numbers change during the gesture.
  Open the [drag-point example](../../examples/drag-point.geom) and check
  that the free endpoint gets a grab cursor and adds a horizontal position
  preference. Check Escape, one-step undo and redo, ambiguous targets,
  and a subsequent save through the normal editor command.
- Open the bracket and edit `AB.length = 80` through its canvas label.
  Check that the literal changes and the new solve updates the drawing.
  Check a signed dimension, invalid input, an infeasible edit that
  publishes diagnostics, and a computed label that reveals its source.
  [Bracket example](../../examples/bracket.geom)
- Toggle constraint icons and filter by relation kind and hard or soft
  mode. Select a filtered constraint from source and verify its operand
  highlight. Check overlapping icons and dimension labels at several zoom
  levels.
- Interleave an in-flight solve with a drag, a text edit, an undo, and
  a document change. Verify that results and edit ranges from older
  revisions cannot affect the active document. Run
  `cargo test --locked --all-features` and exercise the interactions
  in the desktop editor.
