# 0005 egui-pop source editor

## Status

Accepted by implementation.

## Context

The source pane needs code editing features such as folding, search, and
diagnostics tied to sketch source lines. The geometry preview solves source
revisions independently of the editing widget.

## Decision

Use the standalone `egui-pop-editors` `CodeEditor` and `EditorState` in the
desktop binary. Use a Geomera highlighter and four-space indentation. Geomera
owns file I/O and only publishes solver diagnostics for the current source
revision. The assist provider offers Geomera keywords alongside words from
the current document. Keyword, property, and unit completions use the parser's
spellings. Type a dot after an entity name to see property completions.
Keyword hover uses the same token roles as syntax highlighting. The widget
owns text editing, selection, navigation, and undo.
[egui-pop editor documentation](https://github.com/quazardous/egui-pop/blob/main/docs/editors.md)

The document and the provisional point-drag buffer share the same indentation,
highlighting, and pane configuration. The provisional buffer is read-only in
the widget and preserves the document's selection and folds when created.
The committed source owns undo and file saves.
[Source pane integration](../../src/bin/geomera-editor/source_editor.rs) ·
[Direct edits](0007-linked-source-and-canvas-editing.md#direct-edits)

Highlighting is local to each line. The editor reuses token runs for identical
line text, including when edits shift the line number, within a bounded
cache. The solver status waits for the worker's completion repaint.

## Consequences

The standalone widget fits the existing eframe application. Pin the
experimental editor crate and align eframe with its egui version so the widget
and application share a context and UI types. The dependency is enabled
through the existing `editor` feature.

## Verification

Run `cargo test --locked --all-features`. The editor tests exercise edit
signals, stale diagnostics, and saving local files with external changes.
Open the bracket in the desktop editor to check the source and geometry panes
together.
