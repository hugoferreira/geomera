# 0009 Reuse egui widgets and techniques

## Status

Accepted.

The source survey is complete. The first workspace test adaptation is
implemented for completion suggestions. It verifies painted bounds
separately from the area that accepts a click.

## Context

Geomera already has a working One Dark workspace, a resizable Source pane,
and headless editor tests. The next editor features need accessible controls,
reliable canvas gestures, and source-owned edit transactions. Several
sibling projects have working implementations for these problems. Their
egui versions, theme APIs, and licensing metadata differ. The
[egui reuse survey](../editor-reuse-survey.md) records the code inspected,
the selected pieces, and their integration requirements.

## Decision

Start from existing implementations when building editor widgets. Use
`egui-pop-editors` and One Dark tokens as the existing foundation. Adopt a
small proven widget through a version-compatible dependency when it fits.
Otherwise adapt a specific implementation or reimplement its technique
against Geomera's types. Keep these adaptations inside the desktop editor.
[ADR 0005](0005-egui-pop-source-editor.md)

Use the following references for the next editor work.

- **Icon controls and glyph review.** Adapt Agentic IRC's labeled control
  states and production-painter glyph sheet to Geomera's icon catalog.
  [ADR 0008](0008-editor-icon-design-system.md)
- **Workspace and widget testing.** Use Craft Anything's named splitter,
  aligned control rows, and accessibility checks. Extend Geomera's
  existing headless tests with Defuser's technique of clicking semantic
  control bounds and asserting layout and hit areas.
- **Canvas edits.** Use Logicraft's gesture lifecycle as the model for
  storing a drag separately from the committed document. Apply the final
  edit through `EditorState` as one undoable operation. Use Logicraft's
  property-row layout when a driving dimension needs a labeled field.
  [ADR 0007](0007-linked-source-and-canvas-editing.md)
- **Viewport input.** Use SiLogic's anchor-preservation test for scroll
  zoom, and Glyph's gesture capture when supporting pinch zoom. They
  inform the existing Geomera transform and pointer state.

Record the donor revision and file for each adopted excerpt, and carry the
source and asset notices that apply. Check the manifest and file provenance
before importing code. Keep egui types compatible with the editor's pinned
dependency stack. Keep sibling checkouts out of Geomera's build inputs.

## Consequences

Small adaptations can retain the behavior that has already been exercised
while keeping Geomera's theme, solution revisions, and source ownership
consistent. Geomera will maintain the adapted portions locally. SiLogic's
use of `logicraft-ui` demonstrates shared controls across applications.
Adopting that crate today would require resolving both its egui 0.36.2 pin
and its declared license terms. The selected layout and editing techniques
can be applied with the current editor dependencies.

## Verification

The survey identifies checked-in source and existing donor tests where
available. The seven Geomera editor tests passed at the start of the survey.
The donor tests were inspected. Each adaptation needs a Geomera regression
test for the behavior it carries over. Cover accessible names at desktop and
narrow widths, one undo step per completed direct edit, cancellation against
the active source revision, and pointer or pinch anchor invariance.

The [completion tests](../../src/bin/geomera-editor/completion_menu.rs) use
the installed One Dark theme. They check the label and its kind inside a
full-width row, click beyond the label to accept it in the source editor,
and exercise a narrow scrolling popup with long labels and changing height.
The tests follow the frame and hit-area technique documented for Defuser in
the [reuse survey](../editor-reuse-survey.md#selected-implementations).
