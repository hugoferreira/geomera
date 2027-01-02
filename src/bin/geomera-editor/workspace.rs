use super::{Editor, canvas, feedback, icons::Icon, links};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Ui, Vec2};
use egui_pop_core::theme::Tokens;
use geomera::{Diagnostic, SolveStatus};
use std::time::{Duration, Instant};

const SPLIT_MIN_WIDTH: f32 = 760.0;
const SOURCE_MIN_WIDTH: f32 = 260.0;
const PREVIEW_MIN_WIDTH: f32 = 352.0;
const SPLIT_INSET: i8 = 3;
const CONTROL_HEIGHT: f32 = 26.0;
const COPY_FEEDBACK: Duration = Duration::from_secs(2);
const MACOS_TOOLBAR_INSET: i8 = 84;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pane {
    #[default]
    Source,
    Preview,
}

#[derive(Default)]
pub(super) struct Workspace {
    active_pane: Pane,
    diagnostics_open: bool,
    copied: Option<(&'static str, Instant)>,
}

impl Workspace {
    pub(super) fn reveal_source(&mut self) {
        self.active_pane = Pane::Source;
    }

    pub(super) fn show_diagnostics(&mut self) {
        self.diagnostics_open = true;
    }

    pub(super) fn preview_visible(&self, width: f32) -> bool {
        width >= SPLIT_MIN_WIDTH || self.active_pane == Pane::Preview
    }

    #[cfg(target_os = "macos")]
    pub(super) fn reveal_preview(&mut self) {
        self.active_pane = Pane::Preview;
    }

    #[cfg(target_os = "macos")]
    pub(super) fn toggle_diagnostics(&mut self) {
        self.diagnostics_open = !self.diagnostics_open;
    }
}

impl Editor {
    pub(super) fn show_workspace(&mut self, ui: &mut Ui) -> egui::Rect {
        if ui.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::S,
            ))
        }) {
            self.save();
        }
        let tokens = Tokens::of(ui.ctx());
        let width = ui.available_width();
        let split = width >= SPLIT_MIN_WIDTH;
        let preview_visible = self.workspace.preview_visible(width);
        let mut toolbar_frame = bar_frame(&tokens);
        if cfg!(target_os = "macos") {
            toolbar_frame.inner_margin.left = MACOS_TOOLBAR_INSET;
        }
        let toolbar = egui::Panel::top("document-bar")
            .show_separator_line(false)
            .frame(toolbar_frame)
            .show(ui, |ui| self.document_bar(ui, &tokens, preview_visible));

        let diagnostics = self.diagnostic_count();
        egui::Panel::bottom("workspace-status")
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(tokens.surface.canvas)
                    .inner_margin(Margin::symmetric(18, 2)),
            )
            .show(ui, |ui| self.workspace_status(ui, &tokens, diagnostics));
        if self.workspace.diagnostics_open && (diagnostics > 0 || self.free_motion().is_some()) {
            egui::Panel::bottom("diagnostics")
                .frame(bar_frame(&tokens))
                .show(ui, |ui| self.diagnostics_panel(ui, &tokens));
        }

        let grip_center = split.then(|| {
            egui::Panel::left("source")
                .default_size(420.0)
                .size_range(SOURCE_MIN_WIDTH..=width - PREVIEW_MIN_WIDTH)
                .resizable(true)
                .show_separator_line(false)
                .frame(pane_frame(&tokens, Pane::Source, split))
                .show(ui, |ui| self.workspace_pane(ui, Pane::Source, split))
                .response
                .rect
                .right_center()
        });
        let pane = if split {
            Pane::Preview
        } else {
            self.workspace.active_pane
        };
        egui::CentralPanel::default()
            .frame(pane_frame(&tokens, pane, split))
            .show(ui, |ui| self.workspace_pane(ui, pane, split));
        if let Some(center) = grip_center {
            for dy in [-4.0, 0.0, 4.0] {
                ui.painter()
                    .circle_filled(center + egui::vec2(0.0, dy), 1.25, tokens.text.muted);
            }
        }
        toolbar.response.rect
    }

    fn document_bar(&mut self, ui: &mut Ui, tokens: &Tokens, preview_visible: bool) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            ui.spacing_mut().item_spacing.x = 6.0;
            let modified = self.saved_revision != self.source.version();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.path.is_some()
                    && Icon::Save
                        .button(ui, tokens, "Save source (Ctrl+S / ⌘S)", modified, modified)
                        .clicked()
                {
                    self.save();
                }
                self.copy_menu(ui, tokens);
                if preview_visible {
                    ui.separator();
                    self.preview_controls(ui, tokens);
                }
                if cfg!(target_os = "macos") {
                    let available = ui.available_rect_before_wrap();
                    let handle = ui.interact(
                        available.with_max_y(available.top() + CONTROL_HEIGHT),
                        ui.scope_id().with("window-drag"),
                        egui::Sense::drag(),
                    );
                    if handle.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (response, painter) =
                        ui.allocate_painter(Vec2::splat(Icon::TOOL_SIZE), egui::Sense::hover());
                    Icon::Brand.paint(&painter, response.rect, tokens.accent.default);
                    let filename = self
                        .path
                        .as_ref()
                        .and_then(|path| path.file_name())
                        .map_or_else(|| self.untitled_name.into(), |name| name.to_string_lossy());
                    let name_width = (ui.available_width() - if modified { 68.0 } else { 0.0 })
                        .clamp(0.0, 420.0);
                    let name = ui
                        .scope(|ui| {
                            ui.set_max_width(name_width);
                            ui.add(egui::Label::new(RichText::new(filename).strong()).truncate())
                        })
                        .inner;
                    if let Some(path) = &self.path {
                        name.on_hover_text(path.display().to_string());
                    }
                    if modified {
                        ui.label(
                            RichText::new("Unsaved")
                                .small()
                                .color(tokens.status.warning),
                        );
                    }
                });
            });
        });
    }

    fn copy_menu(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let export_ready = !self.busy() && self.current_geometry().is_some();
        let feedback = self
            .workspace
            .copied
            .filter(|(_, until)| *until > Instant::now());
        let label = feedback.map_or("Copy sketch source or drawing", |(message, _)| message);
        let menu = Icon::Copy.menu(ui, tokens, label, feedback.is_some(), |ui| {
            ui.set_min_width(166.0);
            if ui.button("Copy sketch source").clicked() {
                ui.ctx().copy_text(self.source.text());
                ui.close();
                return Some("Sketch source copied");
            }
            ui.separator();
            let svg = ui.add_enabled(export_ready, egui::Button::new("Copy drawing as SVG"));
            let dxf = ui.add_enabled(export_ready, egui::Button::new("Copy drawing as DXF"));
            if let Some(geometry) = self.current_geometry() {
                if svg.clicked() {
                    ui.ctx().copy_text(geomera::render_svg(geometry));
                    ui.close();
                    return Some("Drawing copied as SVG");
                }
                if dxf.clicked() {
                    ui.ctx().copy_text(geomera::render_dxf(geometry));
                    ui.close();
                    return Some("Drawing copied as DXF");
                }
            }
            None
        });
        if let Some(message) = menu.flatten() {
            self.workspace.copied = Some((message, Instant::now() + COPY_FEEDBACK));
            ui.ctx().request_repaint_after(COPY_FEEDBACK);
        }
    }

    fn workspace_pane(&mut self, ui: &mut Ui, pane: Pane, split: bool) {
        let mut active = pane;
        if !split {
            ui.horizontal(|ui| {
                ui.set_min_height(CONTROL_HEIGHT);
                ui.selectable_value(&mut active, Pane::Source, "Source");
                ui.selectable_value(&mut active, Pane::Preview, "Preview");
            });
            self.workspace.active_pane = active;
            ui.add_space(8.0);
        }
        match active {
            Pane::Source => self.source_panel(ui),
            Pane::Preview => self.preview_panel(ui),
        }
    }

    fn preview_controls(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let has_geometry = self.geometry().is_some();
        if Icon::Fit
            .button(ui, tokens, "Fit sketch to view", has_geometry, false)
            .clicked()
        {
            self.view.fit();
        }
        if Icon::ZoomIn
            .button(ui, tokens, "Zoom in", has_geometry, false)
            .clicked()
        {
            self.view.zoom_by(1.25);
        }
        ui.add_sized(
            [43.0, CONTROL_HEIGHT],
            egui::Label::new(
                RichText::new(format!("{}%", self.view.zoom_percent()))
                    .small()
                    .monospace()
                    .color(tokens.text.muted),
            ),
        )
        .on_hover_text("Scroll to zoom around the pointer. Drag to pan.");
        if Icon::ZoomOut
            .button(ui, tokens, "Zoom out", has_geometry, false)
            .clicked()
        {
            self.view.zoom_by(0.8);
        }
        let grid = match self.view.grid {
            canvas::GridMode::Lines => Icon::GridLines,
            canvas::GridMode::Points => Icon::GridPoints,
            canvas::GridMode::Off => Icon::GridOff,
        };
        let grid_button = grid.button(
            ui,
            tokens,
            &format!("Grid: {}", self.view.grid.label()),
            true,
            false,
        );
        let source_grid = self.geometry().and_then(|geometry| geometry.grid);
        egui::Popup::menu(&grid_button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                for mode in canvas::GridMode::ALL {
                    if ui
                        .selectable_value(&mut self.view.grid, mode, mode.label())
                        .clicked()
                    {
                        ui.close();
                    }
                }
                ui.separator();
                if let Some(grid) = source_grid {
                    ui.label(format!("{} grid from source", grid.shape().label()));
                } else {
                    ui.menu_button(format!("Shape: {}", self.view.grid_shape.label()), |ui| {
                        for shape in geomera::GridShape::ALL {
                            if ui
                                .selectable_value(&mut self.view.grid_shape, shape, shape.label())
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    });
                }
                ui.checkbox(&mut self.view.snap_while_dragging, "Snap while dragging");
                ui.add_enabled_ui(self.view.grid != canvas::GridMode::Off, |ui| {
                    let label = ui.label("Grid opacity");
                    ui.add(egui::Slider::new(&mut self.view.grid_opacity, 0..=100).suffix("%"))
                        .labelled_by(label.id);
                });
            });
        let constraints = Self::source_map_at(self.preview.as_ref(), self.source.version())
            .map_or(&[][..], geomera::SourceMap::constraints);
        self.view.constraints.menu(ui, tokens, constraints);
        let branch_count = self
            .current_report()
            .map_or(0, |report| report.alternatives.len() + 1);
        if branch_count > 1 {
            let previous = self.branch;
            ui.add_enabled_ui(!self.busy(), |ui| {
                egui::ComboBox::from_id_salt("solution")
                    .width(112.0)
                    .selected_text(format!("Solution {} / {branch_count}", self.branch + 1))
                    .show_ui(ui, |ui| {
                        for branch in 0..branch_count {
                            ui.selectable_value(
                                &mut self.branch,
                                branch,
                                format!("Solution {}", branch + 1),
                            );
                        }
                    })
                    .response
                    .on_hover_text("The same constraints can allow several shapes or orientations. Choose which solution to display.");
            });
            if previous != self.branch {
                self.branch_chosen = true;
                self.view.cancel_point_drag(ui.ctx());
                self.update_source_diagnostics();
            }
        }
    }

    fn diagnostic_count(&self) -> usize {
        usize::from(self.file_error.is_some()) + self.preview_diagnostics().count()
    }

    fn preview_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        let (report, problem) = match self.status_preview() {
            Some((Ok((report, _)), branch)) => (Some((report, branch)), None),
            Some((Err(problem), _)) => (None, Some(problem)),
            None => (None, None),
        };
        report
            .into_iter()
            .flat_map(|(report, branch)| report.diagnostics_for_branch(branch))
            .filter(|item| !matches!(item.code, "underdetermined" | "branch_selection"))
            .chain(problem)
    }

    fn preview_pending(&self) -> bool {
        self.pending || self.worker.is_some() || self.drag.as_ref().is_some_and(|drag| drag.pending)
    }

    fn status_preview(&self) -> Option<(&super::Preview, usize)> {
        if self.preview_pending() {
            return None;
        }
        if let Some(drag) = &self.drag {
            let (revision, preview) = drag.preview.as_ref()?;
            return (*revision == drag.edit.draft.version()).then_some((preview, drag.branch));
        }
        let (revision, preview) = self.preview.as_ref()?;
        (*revision == self.source.version()).then_some((preview, self.branch))
    }

    fn workspace_status(&mut self, ui: &mut Ui, tokens: &Tokens, diagnostics: usize) {
        ui.horizontal(|ui| {
            ui.set_min_height(24.0);
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if diagnostics > 0 {
                    let label = format!("Diagnostics ({diagnostics})");
                    if ui
                        .add(
                            egui::Button::new(label)
                                .selected(self.workspace.diagnostics_open)
                                .frame_when_inactive(false),
                        )
                        .on_hover_text("Show solver and file messages")
                        .clicked()
                    {
                        self.workspace.diagnostics_open = !self.workspace.diagnostics_open;
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.solve_status(ui, tokens);
                });
            });
        });
    }

    fn free_motion(&self) -> Option<(usize, &geomera::Geometry, &geomera::SourceMap)> {
        let Some((Ok((report, map)), branch)) = self.status_preview() else {
            return None;
        };
        let count = report.degrees_of_freedom.filter(|&count| count > 0)?;
        Some((count, report.branch_geometry(branch)?, map))
    }

    fn solve_status(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let preview = self.status_preview();
        let showing_last =
            self.drag.is_none() && self.geometry().is_some() && self.current_geometry().is_none();
        if preview.is_none() && self.busy() {
            ui.label(if self.preview_pending() {
                "Solving…"
            } else {
                "Dragging…"
            });
            if showing_last {
                ui.weak("Last solved drawing");
            }
            return;
        }
        let (report, branch) = match preview {
            Some((Ok((report, _)), branch)) => (report, branch),
            Some((Err(diagnostic), _)) => {
                ui.label(RichText::new("Source error").color(tokens.status.danger))
                    .on_hover_text(diagnostic.to_string());
                if showing_last {
                    ui.weak("Last solved drawing");
                }
                return;
            }
            None => return,
        };
        let (label, color) = match report.status {
            SolveStatus::Solved => ("Solved", tokens.status.success),
            SolveStatus::Underdetermined => ("Can still move", tokens.status.warning),
            SolveStatus::Inconsistent => ("Constraints conflict", tokens.status.danger),
            SolveStatus::Unresolved => ("No solution found", tokens.status.danger),
        };
        ui.label(RichText::new(label).strong().color(color));
        if showing_last {
            ui.weak("Last solved drawing");
        }
        let show_movement = self.free_motion().is_some_and(|(count, geometry, map)| {
            let title = if count == 1 { "1 degree of freedom".into() } else { format!("{count} degrees of freedom") };
            ui.add(egui::Button::new(title).frame_when_inactive(false))
                .on_hover_ui(|ui| {
                    ui.set_max_width(350.0);
                    ui.label("Each degree of freedom is one independent way the sketch can vary near this solution. The solver counts motions allowed by equality constraints. Limits can restrict them further.");
                    for detail in feedback::movement_details(geometry, map).iter().take(4) {
                        ui.label(detail);
                    }
                    ui.weak("Click to see what can move.");
                }).clicked()
        });
        if let Some(geometry) = report.branch_geometry(branch) {
            let profiles = geometry.profiles.len();
            let holes: usize = geometry
                .profiles
                .iter()
                .map(|profile| profile.holes.len())
                .sum();
            let profile_label = if profiles == 1 { "profile" } else { "profiles" };
            let hole_label = if holes == 1 { "hole" } else { "holes" };
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{profiles} {profile_label}  ·  {holes} {hole_label}"
                    ))
                    .color(tokens.text.muted),
                )
                .truncate(),
            );
        }
        if show_movement {
            self.workspace.diagnostics_open = !self.workspace.diagnostics_open;
        }
    }

    fn diagnostics_panel(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let mut jump = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height(148.0)
            .show(ui, |ui| {
                if let Some((count, geometry, map)) = self.free_motion() {
                    let title = if count == 1 {
                        "1 degree of freedom".into()
                    } else {
                        format!("{count} degrees of freedom")
                    };
                    ui.strong(title);
                    ui.label(
                        "These local motions may be linked. Limits can restrict them further.",
                    );
                    for detail in feedback::movement_details(geometry, map) {
                        ui.label(detail);
                    }
                }
                if let Some(error) = &self.file_error {
                    ui.colored_label(tokens.status.danger, error);
                }
                let color = if matches!(
                    self.status_preview(),
                    Some((Ok((report, _)), _)) if report.status.is_feasible()
                ) {
                    tokens.status.warning
                } else {
                    tokens.status.danger
                };
                for diagnostic in self.preview_diagnostics() {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(line) = diagnostic.line
                            && let Some(index) = line.checked_sub(1)
                            && ui.link(format!("Line {line}")).clicked()
                        {
                            jump = Some(index);
                        }
                        ui.colored_label(color, &diagnostic.message);
                    });
                    if let Some(hint) = feedback::hint(diagnostic) {
                        ui.weak(hint);
                    }
                    if diagnostic.code == "invalid_source"
                        && let Some(line) = diagnostic.line.and_then(|line| line.checked_sub(1))
                    {
                        let source = self
                            .drag
                            .as_ref()
                            .map_or(&self.source, |drag| &drag.edit.draft);
                        let text = source.lines(line, line + 1);
                        let first = text.len() - text.trim_start().len();
                        if let Some(help) = geomera::source_keyword_help(&text, first) {
                            ui.label(RichText::new(help.example).monospace().weak());
                        }
                    }
                }
            });
        if let Some(line) = jump {
            let source = self
                .drag
                .as_ref()
                .map_or(&self.source, |drag| &drag.edit.draft);
            let text = source.lines(line, line + 1);
            let end = text.split('#').next().unwrap_or_default().trim_end().len();
            let start = end.saturating_sub(text[..end].trim_start().len());
            links::reveal(
                source,
                &geomera::SourceSpan {
                    line,
                    bytes: start..end,
                },
            );
            self.workspace.reveal_source();
            source.request_focus();
        }
    }
}

fn bar_frame(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface.panel)
        .inner_margin(Margin::symmetric(14, 7))
}

fn pane_frame(tokens: &Tokens, pane: Pane, split: bool) -> Frame {
    let mut margin = Margin {
        left: 6,
        right: 6,
        top: 0,
        bottom: 5,
    };
    if split {
        match pane {
            Pane::Source => margin.right = SPLIT_INSET,
            Pane::Preview => margin.left = SPLIT_INSET,
        }
    }
    Frame::new().fill(tokens.surface.panel).inner_margin(margin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_only_drag_draft_does_not_show_an_older_diagnostic() {
        use crate::point_drag::Precision;
        use crate::preview::PreviewOutput;
        use geomera::Position;
        use std::sync::Arc;

        let ctx = egui::Context::default();
        let text = "sketch drag\n    point A\n    constrain\n        A = (4, 5)\n";
        let mut editor = Editor::new(text.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(text).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.pending = false;
        let start = Position { x: 4.0, y: 5.0 };
        let precision = Precision::Pointer(2);
        editor.drag_point(
            &ctx,
            0,
            start,
            Position { x: 6.0, y: 5.0 },
            precision,
            false,
        );
        let drag = editor.drag.as_mut().unwrap();
        drag.pending = false;
        let request = drag.request();
        editor.accept_output(
            request,
            PreviewOutput::report(Err(Diagnostic {
                code: "invalid_source",
                line: Some(4),
                message: "Earlier draft failed to parse".into(),
            })),
        );
        assert_eq!(editor.preview_diagnostics().count(), 1);

        editor.drag_point(
            &ctx,
            0,
            start,
            Position { x: 7.0, y: 5.0 },
            precision,
            false,
        );
        let drag = editor.drag.as_mut().unwrap();
        drag.pending = false;
        let request = drag.request();
        let draft = geomera::parse(&drag.edit.draft.text()).unwrap();
        let drawing = Arc::new(geomera::solve(&draft).geometry.unwrap());
        editor.accept_output(request, PreviewOutput::Drawing(drawing));
        assert!(!editor.preview_pending());
        assert!(editor.preview_diagnostics().next().is_none());
        assert!(editor.status_preview().is_none());
    }

    #[test]
    fn waiting_for_a_solve_does_not_animate_the_status_bar() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
        let mut delay = Duration::ZERO;
        for _ in 0..5 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                editor.workspace_status(ui, &Tokens::of(&ctx), editor.diagnostic_count());
            });
            output.textures_delta.clear();
            delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(delay, Duration::MAX);
    }

    #[test]
    fn toolbar_clipboard_menu_names_each_payload() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 620.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let icon = egui::pos2(972.0, 20.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(Vec::new());
        frame(vec![egui::Event::PointerMoved(icon), button(icon, true)]);
        frame(vec![button(icon, false)]);
        let menu = frame(Vec::new());
        let label_position = |name| {
            menu.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("clipboard action missing: {name}"))
        };
        label_position("Copy drawing as SVG");
        label_position("Copy drawing as DXF");
        let source = label_position("Copy sketch source");
        frame(vec![
            egui::Event::PointerMoved(source),
            button(source, true),
        ]);
        let copied = frame(vec![button(source, false)]);
        assert!(copied.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == geomera::BRACKET)
        ));
    }

    #[rstest::rstest]
    #[case(geomera::BRACKET)]
    #[case("# A long source line that needs a horizontal scrollbar in the split pane. ".repeat(4))]
    fn split_pane_frames_share_vertical_bounds_and_corners(#[case] text: impl Into<String>) {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(text.into(), None, &ctx);
        editor.source.request_focus();
        let mut frame = |events| {
            let mut toolbar = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 620.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    toolbar = editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            (output, toolbar)
        };
        // The scroll area reserves room for a newly visible scrollbar on the next frame.
        frame(Vec::new());
        let (output, toolbar) = frame(Vec::new());
        let mut frames = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(frame)
                if frame.stroke.width > 0.0
                    && frame.stroke_kind == egui::StrokeKind::Inside
                    && frame.rect.width() > 200.0
                    && frame.rect.height() > 300.0 =>
            {
                Some(frame)
            }
            _ => None,
        });
        let source = frames.next().expect("source frame");
        let preview = frames.next().expect("preview frame");
        assert_eq!(preview.rect.left() - source.rect.right(), 6.0);
        assert_eq!(source.rect.y_range(), preview.rect.y_range());
        assert_eq!(source.corner_radius, preview.corner_radius);
        assert_eq!(source.rect.left() - toolbar.left(), 6.0);
        assert_eq!(toolbar.right() - preview.rect.right(), 6.0);
        assert_eq!(source.rect.top(), toolbar.bottom());
        assert!(frames.next().is_none());
        assert!(!output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::LineSegment { points: [start, end], .. }
                if start.y == end.y
                    && (end.y <= source.rect.top() || start.y >= source.rect.bottom())
                    && start.x <= source.rect.left() && end.x >= preview.rect.right()
        )));

        let tokens = Tokens::of(&ctx);
        assert_eq!(source.fill, tokens.surface.sunken);
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(fill) if fill.rect == preview.rect && fill.fill == source.fill
        )));
        let footer = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.x_range() == toolbar.x_range() && rect.rect.bottom() == 620.0 =>
                {
                    Some(rect)
                }
                _ => None,
            })
            .expect("status bar background");
        assert_eq!(footer.fill, tokens.surface.canvas);
        assert_eq!(footer.rect.height(), 28.0);
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(label) if label.galley.text() == "Solving…"
                && label.pos.x == footer.rect.left() + 18.0
        )));
        let [source_pane, _] = [(source, preview), (preview, source)].map(|(pane, neighbor)| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(fill)
                        if fill.fill == tokens.surface.panel
                            && fill
                                .rect
                                .contains_rect(pane.rect.expand2(egui::vec2(2.0, 0.0)))
                            && fill.rect.bottom() > pane.rect.bottom()
                            && !fill.rect.intersects(neighbor.rect) =>
                    {
                        Some(fill.rect)
                    }
                    _ => None,
                })
                .expect("outer pane fill")
        });

        let grip_x = source.rect.right() + 3.0;
        let grip_dots: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Circle(dot) if dot.center.x == grip_x => Some(dot.center.y),
                _ => None,
            })
            .collect();
        let center_y = source_pane.center().y;
        assert_eq!(grip_dots, [center_y - 4.0, center_y, center_y + 4.0]);
        assert!(!output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::LineSegment { points: [start, end], .. }
                if start.x == end.x && source.rect.right() < start.x
                    && start.x < preview.rect.left()
        )));

        let start = egui::pos2(grip_x, center_y);
        let end = start - egui::vec2(72.0, 0.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        frame(vec![egui::Event::PointerMoved(end)]);
        let (resized, _) = frame(vec![button(end, false)]);
        assert!(resized.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Circle(dot) if dot.center == end
        )));
    }

    #[test]
    fn save_shortcut_works_with_the_source_pane_hidden() {
        use std::io::Write;
        let file = std::env::temp_dir().join(format!(
            "geomera-workspace-save-{}.geom",
            std::process::id()
        ));
        let original = "sketch original\n";
        let edited = "sketch edited\n";
        std::fs::File::create_new(&file)
            .unwrap()
            .write_all(original.as_bytes())
            .unwrap();

        let ctx = egui::Context::default();
        let mut editor = Editor::new(original.into(), Some(file.clone()), &ctx);
        editor.source.set_text(None, edited, "test").unwrap();
        editor.workspace.active_pane = Pane::Preview;
        let screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(540.0, 390.0),
        ));
        let modifiers = egui::Modifiers::COMMAND;
        let input = egui::RawInput {
            screen_rect,
            events: vec![egui::Event::Key {
                key: egui::Key::S,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            editor.show_workspace(ui);
        })
        .textures_delta
        .clear();

        let saved = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!(editor.workspace.active_pane == Pane::Preview);
        assert_eq!(saved, edited);
        assert_eq!(editor.saved_revision, editor.source.version());
    }
}
