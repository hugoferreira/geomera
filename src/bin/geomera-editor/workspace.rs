use super::{Editor, canvas};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};
use egui_pop_core::theme::Tokens;
use geomera::{Diagnostic, SolveStatus};
use std::time::{Duration, Instant};

const SPLIT_MIN_WIDTH: f32 = 760.0;
const SOURCE_MIN_WIDTH: f32 = 260.0;
const PREVIEW_MIN_WIDTH: f32 = 352.0;
const CONTROL_HEIGHT: f32 = 26.0;
const COPY_FEEDBACK: Duration = Duration::from_secs(2);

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
}

impl Editor {
    pub(super) fn show_workspace(&mut self, ui: &mut Ui) {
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
        egui::Panel::top("document-bar")
            .frame(bar_frame(&tokens))
            .show(ui, |ui| self.document_bar(ui, &tokens));

        egui::Panel::bottom("workspace-status")
            .frame(bar_frame(&tokens))
            .show(ui, |ui| self.workspace_status(ui, &tokens));
        if self.workspace.diagnostics_open && self.diagnostic_count() > 0 {
            egui::Panel::bottom("diagnostics")
                .frame(bar_frame(&tokens))
                .show(ui, |ui| self.diagnostics_panel(ui, &tokens));
        }

        if split {
            egui::Panel::left("source")
                .default_size(420.0)
                .size_range(SOURCE_MIN_WIDTH..=width - PREVIEW_MIN_WIDTH)
                .resizable(true)
                .frame(pane_frame(&tokens, Pane::Source))
                .show(ui, |ui| {
                    self.workspace_pane(ui, &tokens, Pane::Source, true)
                });
        }
        let pane = if split {
            Pane::Preview
        } else {
            self.workspace.active_pane
        };
        egui::CentralPanel::default()
            .frame(pane_frame(&tokens, pane))
            .show(ui, |ui| self.workspace_pane(ui, &tokens, pane, split));
    }

    fn document_bar(&mut self, ui: &mut Ui, tokens: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            ui.spacing_mut().item_spacing.x = 10.0;
            let modified = self.path.is_some() && self.saved_revision != self.source.version();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.path.is_some() {
                    let save = if modified {
                        egui::Button::new(RichText::new("Save").color(tokens.text.on_accent))
                            .fill(tokens.accent.default)
                    } else {
                        egui::Button::new("Save")
                    };
                    if ui
                        .add_enabled(modified, save.min_size(Vec2::new(64.0, CONTROL_HEIGHT)))
                        .on_hover_text("Save source  ·  Ctrl+S / ⌘S")
                        .clicked()
                    {
                        self.save();
                    }
                }
                self.copy_menu(ui);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (response, painter) =
                        ui.allocate_painter(Vec2::splat(18.0), egui::Sense::hover());
                    let rect = response.rect;
                    let corners = [
                        (0.5, 0.10),
                        (0.89, 0.34),
                        (0.89, 0.72),
                        (0.5, 0.93),
                        (0.11, 0.72),
                        (0.11, 0.34),
                    ]
                    .map(|(x, y)| rect.lerp_inside(Vec2::new(x, y)));
                    painter.add(egui::Shape::closed_line(
                        corners.to_vec(),
                        Stroke::new(1.5, tokens.accent.default),
                    ));
                    painter.line_segment(
                        [corners[4], corners[1]],
                        Stroke::new(1.1, tokens.accent.default),
                    );
                    painter.circle_filled(rect.center(), 1.8, tokens.accent.default);
                    let filename = self
                        .path
                        .as_ref()
                        .and_then(|path| path.file_name())
                        .map_or_else(|| "Bracket example".into(), |name| name.to_string_lossy());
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

    fn copy_menu(&mut self, ui: &mut Ui) {
        let export_ready = !self.busy() && self.geometry().is_some();
        let feedback = self
            .workspace
            .copied
            .filter(|(_, until)| *until > Instant::now());
        let label = if feedback.is_some() { "Copied" } else { "Copy" };
        let (button, menu) = egui::containers::menu::MenuButton::from_button(
            egui::Button::new(label).min_size(Vec2::new(68.0, CONTROL_HEIGHT)),
        )
        .ui(ui, |ui| {
            ui.set_min_width(166.0);
            if ui.button("Sketch source").clicked() {
                ui.ctx().copy_text(self.source.text());
                ui.close();
                return Some("Sketch source copied");
            }
            ui.separator();
            let svg = ui.add_enabled(export_ready, egui::Button::new("Preview as SVG"));
            let dxf = ui.add_enabled(export_ready, egui::Button::new("Preview as DXF"));
            if let Some(geometry) = self.geometry() {
                if svg.clicked() {
                    ui.ctx().copy_text(geomera::render_svg(geometry));
                    ui.close();
                    return Some("SVG copied");
                }
                if dxf.clicked() {
                    ui.ctx().copy_text(geomera::render_dxf(geometry));
                    ui.close();
                    return Some("DXF copied");
                }
            }
            None
        });
        button.on_hover_text(feedback.map_or(
            "Copy source or the selected preview branch",
            |(message, _)| message,
        ));
        if let Some(message) = menu.and_then(|menu| menu.inner) {
            self.workspace.copied = Some((message, Instant::now() + COPY_FEEDBACK));
            ui.ctx().request_repaint_after(COPY_FEEDBACK);
        }
    }

    fn workspace_pane(&mut self, ui: &mut Ui, tokens: &Tokens, pane: Pane, split: bool) {
        let mut active = pane;
        if !split || pane == Pane::Preview {
            ui.horizontal(|ui| {
                ui.set_min_height(CONTROL_HEIGHT);
                if split {
                    ui.label(RichText::new("Preview").strong().color(tokens.text.strong));
                } else {
                    ui.selectable_value(&mut active, Pane::Source, "Source");
                    ui.selectable_value(&mut active, Pane::Preview, "Preview");
                    self.workspace.active_pane = active;
                }
                if active == Pane::Preview {
                    ui.with_layout(
                        Layout::right_to_left(Align::Center).with_main_wrap(true),
                        |ui| {
                            self.preview_controls(ui, tokens);
                        },
                    );
                }
            });
            ui.add_space(8.0);
        }
        match active {
            Pane::Source => self.source_panel(ui),
            Pane::Preview => self.preview_panel(ui),
        }
    }

    fn preview_controls(&mut self, ui: &mut Ui, tokens: &Tokens) {
        ui.spacing_mut().item_spacing.x = 6.0;
        let has_geometry = self.geometry().is_some();
        ui.add_enabled_ui(has_geometry, |ui| {
            if ui
                .add(egui::Button::new("Fit").frame_when_inactive(false))
                .on_hover_text("Fit the entire sketch")
                .clicked()
            {
                self.view.fit();
            }
            Frame::new()
                .inner_margin(Margin::symmetric(5, 2))
                .corner_radius(4)
                .stroke(Stroke::new(1.0, tokens.border.default))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if ui
                        .add(egui::Button::new("+").frame_when_inactive(false))
                        .on_hover_text("Zoom in")
                        .clicked()
                    {
                        self.view.zoom_by(1.25);
                    }
                    ui.add_sized(
                        [43.0, 19.0],
                        egui::Label::new(
                            RichText::new(format!("{}%", self.view.zoom_percent()))
                                .small()
                                .monospace()
                                .color(tokens.text.muted),
                        ),
                    )
                    .on_hover_text("Scroll to zoom around the pointer. Drag to pan.");
                    if ui
                        .add(egui::Button::new("−").frame_when_inactive(false))
                        .on_hover_text("Zoom out")
                        .clicked()
                    {
                        self.view.zoom_by(0.8);
                    }
                });
        });
        egui::ComboBox::from_id_salt("grid")
            .width(88.0)
            .selected_text(format!("Grid: {}", self.view.grid.label()))
            .show_ui(ui, |ui| {
                for mode in canvas::GridMode::ALL {
                    ui.selectable_value(&mut self.view.grid, mode, mode.label());
                }
            })
            .response
            .on_hover_text("Grid display");
        let constraints = Self::source_map_at(self.preview.as_ref(), self.source.version())
            .map_or(&[][..], geomera::SourceMap::constraints);
        self.view.constraints.menu(ui, tokens, constraints);
        let branch_count = self
            .current_report()
            .map_or(0, |report| report.alternatives.len() + 1);
        if branch_count > 1 {
            let previous = self.branch;
            ui.add_enabled_ui(!self.busy(), |ui| {
                egui::ComboBox::from_id_salt("branch")
                    .width(96.0)
                    .selected_text(format!("Branch {} / {branch_count}", self.branch + 1))
                    .show_ui(ui, |ui| {
                        for branch in 0..branch_count {
                            ui.selectable_value(
                                &mut self.branch,
                                branch,
                                format!("Branch {}", branch + 1),
                            );
                        }
                    });
            });
            if previous != self.branch {
                self.update_source_diagnostics();
            }
        }
    }

    fn diagnostic_count(&self) -> usize {
        usize::from(self.file_error.is_some()) + self.preview_diagnostics().len()
    }

    fn preview_diagnostics(&self) -> Vec<&Diagnostic> {
        if self.busy() {
            return Vec::new();
        }
        match &self.preview {
            Some((_, Ok((report, _)))) => report.diagnostics_for_branch(self.branch).collect(),
            Some((_, Err(problem))) => vec![problem],
            None => Vec::new(),
        }
    }

    fn workspace_status(&mut self, ui: &mut Ui, tokens: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(24.0);
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let diagnostics = self.diagnostic_count();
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
                let cursor = self.source.selection().head;
                ui.label(
                    RichText::new(format!("Ln {}, Col {}", cursor.line + 1, cursor.col + 1))
                        .small()
                        .monospace()
                        .color(tokens.text.muted),
                )
                .on_hover_text("Source cursor position");
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.solve_status(ui, tokens);
                });
            });
        });
    }

    fn solve_status(&self, ui: &mut Ui, tokens: &Tokens) {
        if self.busy() {
            ui.spinner();
            ui.label(RichText::new("Solving…").small());
            return;
        }
        let report = match &self.preview {
            Some((_, Ok((report, _)))) => report,
            Some((_, Err(diagnostic))) => {
                ui.label(
                    RichText::new("Source error")
                        .small()
                        .color(tokens.status.danger),
                )
                .on_hover_text(diagnostic.to_string());
                return;
            }
            None => return,
        };
        let (label, color) = match report.status {
            SolveStatus::Solved => ("Solved", tokens.status.success),
            SolveStatus::Underdetermined => ("Underdetermined", tokens.status.warning),
            SolveStatus::Inconsistent => ("Inconsistent", tokens.status.danger),
            SolveStatus::Unresolved => ("Unresolved", tokens.status.danger),
        };
        ui.label(RichText::new(label).small().strong().color(color));
        if let Some(degrees) = report.degrees_of_freedom {
            ui.label(RichText::new(format!("{degrees} DoF")).small())
                .on_hover_text("Degrees of freedom");
        }
        if let Some(geometry) = self.geometry() {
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
                    .small()
                    .color(tokens.text.muted),
                )
                .truncate(),
            );
        }
    }

    fn diagnostics_panel(&self, ui: &mut Ui, tokens: &Tokens) {
        ui.label(RichText::new("Diagnostics").strong());
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height(95.0)
            .show(ui, |ui| {
                if let Some(error) = &self.file_error {
                    ui.colored_label(tokens.status.danger, error);
                }
                let color = if self
                    .current_report()
                    .is_some_and(|r| r.status.is_feasible())
                {
                    tokens.status.warning
                } else {
                    tokens.status.danger
                };
                for diagnostic in self.preview_diagnostics() {
                    ui.colored_label(color, diagnostic.to_string());
                }
            });
    }
}

fn bar_frame(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface.panel)
        .inner_margin(Margin::symmetric(14, 7))
}

fn pane_frame(tokens: &Tokens, pane: Pane) -> Frame {
    Frame::new()
        .fill(match pane {
            Pane::Source => tokens.surface.panel,
            Pane::Preview => tokens.surface.canvas,
        })
        .inner_margin(Margin::symmetric(12, 10))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ctx.run_ui(input, |ui| editor.show_workspace(ui))
            .textures_delta
            .clear();

        let saved = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!(editor.workspace.active_pane == Pane::Preview);
        assert_eq!(saved, edited);
        assert_eq!(editor.saved_revision, editor.source.version());
    }
}
