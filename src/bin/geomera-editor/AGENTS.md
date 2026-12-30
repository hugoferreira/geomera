# Desktop editor

This directory owns the egui source editor and geometry preview.

- Solve off the UI thread and discard results from older source revisions.
- Use `EditorState` as the source buffer and clear its gutter diagnostics when the source changes.
  Keep file writes in Geomera. See [ADR 0005](../../../docs/adr/0005-egui-pop-source-editor.md).
- Use the library for geometry, annotations, and export.
- Use the installed One Dark theme tokens for editor chrome and canvas colors.
  Keep the grid, pointer coordinates, and geometry on the same view transform.
- Run `cargo check --features editor --bin geomera-editor`. On a desktop,
  open the bracket and change a dimension to check the preview.
