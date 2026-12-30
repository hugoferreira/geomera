# 0008 Editor icon design system

## Status

Accepted.

The document toolbar and constraint overlay use the typed native glyph
catalog. The [icon study](../editor-icon-study.md) renders the production
glyphs at two sizes and includes an interactive toolbar sample.

## Context

The desktop workspace draws its brand mark inline and uses text for actions,
including zoom and fit. Linked source and canvas editing will add constraint
icons in the preview. These surfaces need a common visual language and
consistent interaction states. [Desktop workspace](../../src/bin/geomera-editor/workspace.rs) ·
[ADR 0007](0007-linked-source-and-canvas-editing.md#selection-and-overlays)

Agentic IRC defines icons in a typed catalog, draws them with egui on a shared
24-unit grid, and derives their tones from the active theme and surface. Its
shared controls provide accessible names and focus states. Its glyph inspector
renders the catalog at several sizes and in real interface layouts.
[Agentic IRC catalog and controls](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons.rs) ·
[Outlined painter](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons/outlined.rs) ·
[Glyph inspector](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons/inspector.rs)

See the [egui reuse survey](../editor-reuse-survey.md) for the selected icon
control and test adaptations.

## Decision

Give the desktop editor one typed icon catalog and one egui painter. Name
variants for their meaning, such as zoom in, fit view, or perpendicular. Keep
paths, sizing, and theme resolution in the icon system. The workspace owns
action placement and grouping. The canvas owns annotation placement and
selection. A typed relation selects its constraint icon through an explicit
presentation mapping.

- Draw glyphs on a 24-unit grid with shared stroke weight, padding, and
  optical alignment. Use native egui paths and shapes. Give all icons an
  outlined form. Use a second tone sparingly for fills or selected surfaces
  where it improves separation. Resolve ink, fill, and cutouts from the
  One Dark tokens and the surface behind the glyph.
- Use one control API for icon-only buttons and for icons next to labels.
  Give each interactive control a stable ID, an accessible action name, a
  matching tooltip when the label is hidden, and visible keyboard focus.
  Share hover, pressed, selected, and disabled styling. Size the hit target
  separately from the glyph and align controls in their existing groups.
  Keep text on commands whose meaning is unclear from the glyph alone.
- Use constraint icons as screen-space annotations so they stay legible
  while the sketch zooms. Give their names, selected state, and source
  navigation to the same accessibility and interaction model as toolbar
  controls. Use glyph shape and labels to convey meaning alongside color.
  Follow ADR 0007 for hit testing and overlaps.
- Generate a glyph sheet from the catalog and render it through the
  production painter. Show glyphs on the design grid, at their use sizes,
  and in representative toolbar and canvas layouts. Review icon changes
  on the sheet alongside their placement in the editor.

The editor owns the catalog. Its icons are presentation data and do not
appear in sketch source, CAD sketch JSON, or geometry exports. Keep the
catalog small by adding glyphs as a workspace control or constraint
annotation needs them.

## Consequences

Native vector painting gives the editor consistent icons across display
scales and avoids relying on font fallback for action glyphs. A shared catalog
also makes the icon-to-action mapping reviewable. Geomera will maintain its
geometry symbols and draw its own brand mark within the common system.

An external icon pack could cover common toolbar actions but would still
need adapter code and custom geometry symbols. Start with the native painter.
Use mesh caching only if profiling identifies tessellation as a material
cost in dense overlays.

## Verification

The icon study runs in the desktop editor. It shares the toolbar control
API and the glyph painter used by constraint markers.

- Render every catalog entry in a sheet at its actual use sizes at 1× and
  2×. Check optical alignment and contrast on toolbar and canvas surfaces
  across idle, hover, pressed, focused, selected, and disabled states.
- Exercise a grouped toolbar with pointer and keyboard. Verify action names
  and selected states through the accessibility tree. Check narrow-window
  alignment and focus visibility.
- Once ADR 0007 constraint overlays exist, verify that a representative
  icon identifies the same relation in the filter, on the canvas, and in
  its source link. Check zoom, coincident annotations, and keyboard access.
