# egui reuse survey

This survey screened Cargo manifests under `~/Development` for egui and
eframe. Ten projects besides Geomera had relevant manifests. The survey
grouped nested crates by project and excluded vendored frameworks,
archived copies, scratch checkouts, and generated build trees from the
candidate list. The findings are based on source and test inspection.

## Selected implementations

| Priority | Donor and source | Reuse in Geomera |
| --- | --- | --- |
| Icon milestone | **Agentic IRC** `8e793a24`, `Icon::control` and `Control` in [`icons.rs`](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons.rs) and [`glyph_inspector`](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/icons/inspector.rs) | Adapt the stable widget ID, accessible name and selected state, focus ring, and independent paint bounds. Render a catalog sheet with the same painter as the live editor. Keep Geomera's toolbar groups and One Dark tokens. |
| Workspace | **Craft Anything** `1b08a293`, [`name_resize_handle`, `control_line`, and `row_from`](https://github.com/storytold/craft-anything/blob/1b08a293b8555c410e042890ef94f8342b6d776c/crates/ui-egui/src/widgets.rs) | Adapt the splitter-name helper to Geomera's `source` panel. Check the handle exists before attaching its role and name. Set row height before the first control so the pane headers and mixed controls share a baseline. |
| Workspace and overlays | **Craft Anything** `1b08a293`, [`accessible_names.rs`](https://github.com/storytold/craft-anything/blob/1b08a293b8555c410e042890ef94f8342b6d776c/crates/ui-egui/tests/accessible_names.rs), [`responsive_settings.rs`](https://github.com/storytold/craft-anything/blob/1b08a293b8555c410e042890ef94f8342b6d776c/crates/ui-egui/tests/responsive_settings.rs) | Add an accessibility-tree check for unnamed focus stops and explicit roles. Test resizing while a control has focus or a draft is active. Port the tests' assertions to Geomera's harness. Craft Anything uses a patched egui build. |
| Canvas edits | **Logicraft** `19aa37f`, `src/workbench/canvas/mod.rs`, `src/workbench/canvas/tests.rs`, `src/workbench/history.rs` | Reimplement the drag lifecycle locally. Capture the press and selected identities, maintain provisional motion, and commit at release. Test no-op and cancelled drags and count undo entries. Use Geomera's numeric source ranges and existing editor history in place of circuit edits. |
| Dimension controls | **Logicraft** `19aa37f`, `crates/logicraft-ui/src/properties.rs` (`Property::show`, `Property::number`, `control_style`) and `segments.rs` | Adapt the layout for label alignment, measured values and driving targets. Keep the literal edit as text until Geomera can validate and commit it. Use the selected-state pattern for a small set of mutually exclusive filter modes. |
| Canvas input | **SiLogic** `245f1f74`, [`Navigation::zoom` and `wheel_zoom_keeps_anchor_and_coalesces_history`](https://github.com/hugoferreira/silogic/blob/245f1f74a2ce4f1e34ea2782fa37a1c51a543088/src/waveform.rs) | Use the anchor-invariance test to check both axes of Geomera's viewport. Keep gesture state separate from document edits. SiLogic also provides a real example of cross-project widget reuse through `silogic-controls`. [Dependency pin and notices](https://github.com/hugoferreira/silogic/blob/245f1f74a2ce4f1e34ea2782fa37a1c51a543088/licenses/logicraft-ui/NOTICE.md) |
| Touch input | **Glyph** `288ad71c`, [Array inspector gesture handling](https://github.com/hugoferreira/Glyph/blob/288ad71c8e672cb55eceda8d73e248fe2a490e79/src/workspace/inspector/array.rs) and [moving-center pinch test](https://github.com/hugoferreira/Glyph/blob/288ad71c8e672cb55eceda8d73e248fe2a490e79/src/workspace/tests.rs) | Reimplement pinch capture when it starts inside the canvas, preserve the world point under the moving centroid, and hold off one-finger dragging until the touches lift. Apply the technique to Geomera's existing canvas transform. |
| Editor test harness | **Defuser** `f4156dd2`, [`Bench::frame`, `Bench::tap`, and `small_controls_have_finger_sized_hit_areas`](https://github.com/hugoferreira/defuser/blob/f4156dd216acfd02a83514e6c63e0f9c0abd8b38/crates/defuse-app/src/ui_tests.rs) | Adapt the harness pattern for tapping by accessible name, stepping press and release through separate frames, and checking that the hit area extends past a small glyph. Use separate assertions for visual bounds and accessible bounds. |
| Native file actions | **Agentic IRC** `8e793a24`, [`Pending` picker and test injection](https://github.com/hugoferreira/airc/blob/8e793a24479496156f4b9b4dd14eb6f84db99b69/crates/gui/src/picker.rs) | Keep for a future Open or Save As action. Adapt the async chooser, poll results on the UI thread, and inject a deterministic choice in tests. Check macOS behavior and update a document only after a successful choice. |

In the installed egui 0.37.0 source, the panel resize handle uses the
panel's scoped ID with the `__resize` suffix, as the Craft Anything helper
expects. That is an implementation detail. Test it across egui upgrades and
check that the editor build enables the required accessibility integration.

## References with no current port

| Project | What was inspected | Assessment |
| --- | --- | --- |
| **Symmetria** `6782e78b` | `crates/desktop/src/layout.rs`, `keyboard.rs`, and `window.rs` | Shared keyboard layout coordinates drive paint and hit testing. Geomera already shares its canvas transform between these paths. The calculator's controls and raster texture are domain-specific. |
| **CCNand-rs** `46c54cc2` | `crates/tool/src/cmd/macplus_gui.rs` | The eframe 0.37 shell translates host input for an emulator and updates a frame texture. Useful as a host or texture reference if Geomera adds raster previews. |
| **RV Workstation** `00a9f2f1` | [`Host::update_texture`](https://github.com/hugoferreira/rv-workstation/blob/00a9f2f1f209905229d9a59818348ddcdfb7c254/src/window.rs) in `picotron-redux/picotron/app` | Uploads changed rows and falls back to a full update after a missed generation. Keep the technique in reserve for a profiled raster use case. |
| **Fleet** | Local `src/bin/macos/menu.rs` and `app.rs` | The native status item sends actions back to an egui context. The files were uncommitted in the surveyed checkout, and Geomera has no status-item workflow. |

## Compatibility notes

Geomera uses eframe and egui 0.37. Agentic IRC, Glyph, Defuser, and Symmetria
use the 0.38 series. Craft Anything uses a patched 0.37 tree. Logicraft's
reusable UI crate and its SiLogic consumer use 0.36.2. SiLogic pins the
crate to a Git revision and records the source's declared
`MIT AND GPL-2.0-or-later` terms. These versions favor adapting small pieces
to Geomera's current API. Glyph's checkout did not establish an application
code license, so its selected item is a behavioral reference.

Agentic IRC declares MIT. Craft Anything and Defuser declare
`MIT OR Apache-2.0`. Verify the specific file and any assets again when
adopting an excerpt. See [ADR 0009](adr/0009-reuse-egui-widgets-and-techniques.md)
for the reuse rules.
