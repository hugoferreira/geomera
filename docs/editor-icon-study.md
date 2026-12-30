# Editor icon study

Open the study in the native editor from the repository root.

```sh
cargo run --locked --features editor --bin geomera-editor -- --icon-study
```

The study uses the production painter on the One Dark toolbar and canvas
surfaces. The toolbar sample can be hovered and focused. It includes a
selected Constraints control and a disabled Save control. The catalog
shows each glyph at its regular 18-point size and enlarged to 36 points
so stroke alignment and spacing are visible.

The [Agentic IRC catalog](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons.rs)
informed the shared painter, the separation of the glyph from its hit
target, and the labels on icon-only controls. Geomera uses one 24-unit
drawing grid and 28 × 26 point toolbar targets.

| Control | Visual choice | State shown in the toolbar |
| --- | --- | --- |
| Zoom | Magnifier with plus or minus. A bare plus or minus has fewer strokes, while the lens identifies the operation on its own. | Percentage in text. |
| Fit sketch | Frame corners around an outline. This separates fit from entering fullscreen or resetting zoom. | Tooltip names the affected sketch. |
| Grid | Lines, a dot array, or a crossed grid. The visual state follows the chosen menu item. | Tooltip names the grid mode. |
| Constraints | Sliders for visibility and filters. The active control uses the accent color. | The menu shows the active relation and strength filters. |
| Branch | Text and a dropdown. A branching glyph communicates the concept, while the index and total communicate which solution is displayed. | Current index and total in text. |
| Copy and Save | Overlapping sheets and disk outlines. These stay together at the right end of the toolbar. | Copy confirmation and unsaved status in text. |

The document title anchors the left end of the toolbar. Preview controls
sit together beside the document actions. In split view both panes start
under the toolbar. Compact windows keep source and preview tabs for
navigation.

[Editor icon design system](adr/0008-editor-icon-design-system.md)
