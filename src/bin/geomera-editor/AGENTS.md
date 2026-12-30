# Desktop editor

This directory owns the egui source editor and geometry preview.

- Solve off the UI thread and discard results from older source revisions.
- Use the library for geometry, annotations, and export.
- Run `cargo check --features editor --bin geomera-editor`. On a desktop,
  open the bracket and change a dimension to check the preview.
