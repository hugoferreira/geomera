mod canvas;
mod highlight;
mod links;

use eframe::egui::{self, Stroke, Vec2};
use egui_pop_core::theme::{self, ThemeSpec, Tokens};
use egui_pop_editors::markers::{Diagnostic as SourceDiagnostic, Severity};
use egui_pop_editors::{CodeEditor, EditorState, Signal};
use geomera::{Diagnostic, Geometry, SolveReport, SourceEntity, SourceMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(160);

type Preview = Result<(SolveReport, SourceMap), Diagnostic>;

struct Editor {
    source: EditorState,
    path: Option<PathBuf>,
    disk_source: String,
    file_error: Option<String>,
    preview: Option<(u64, Preview)>,
    saved_revision: u64,
    pending: Option<Instant>,
    worker: Option<Receiver<(u64, Preview)>>,
    branch: usize,
    view: canvas::View,
}

impl Editor {
    fn new(source: String, path: Option<PathBuf>, ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        theme::install(ctx, &ThemeSpec::new("one-dark-pro"));
        let editor = EditorState::new("sketch-source", &source)
            .indent_with("    ")
            .highlighter(Box::new(highlight::SketchHighlighter));
        Self {
            saved_revision: editor.version(),
            disk_source: source,
            source: editor,
            path,
            file_error: None,
            preview: None,
            pending: Some(Instant::now()),
            worker: None,
            branch: 0,
            view: canvas::View::default(),
        }
    }

    fn poll_preview(&mut self, ctx: &egui::Context) {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok((revision, result)) => {
                    self.worker = None;
                    if revision == self.source.version() {
                        if let Ok((report, _)) = &result {
                            self.branch = self.branch.min(report.alternatives.len());
                        } else {
                            self.branch = 0;
                        }
                        self.publish_preview(revision, result);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.publish_preview(
                        self.source.version(),
                        Err(Diagnostic {
                            code: "preview_failed",
                            line: None,
                            message: "Preview worker stopped. Edit the source to retry.".into(),
                        }),
                    );
                }
            }
        }
        if let Some(deadline) = self.pending {
            if self.worker.is_some() {
                return;
            }
            if let Some(delay) = deadline.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(delay);
                return;
            }
            let (send, receive) = mpsc::channel();
            let ctx = ctx.clone();
            let source = self.source.text();
            let revision = self.source.version();
            self.worker = Some(receive);
            self.pending = None;
            std::thread::spawn(move || {
                let preview = geomera::parse_with_source_map(&source)
                    .map(|(sketch, map)| (geomera::solve(&sketch), map));
                let _ = send.send((revision, preview));
                ctx.request_repaint();
            });
        }
    }

    fn publish_preview(&mut self, revision: u64, preview: Preview) {
        let (diagnostics, severity) = match &preview {
            Ok((report, _)) if report.status.is_feasible() => {
                (&report.diagnostics[..], Severity::Warning)
            }
            Ok((report, _)) => (&report.diagnostics[..], Severity::Error),
            Err(diagnostic) => (std::slice::from_ref(diagnostic), Severity::Error),
        };
        let markers = diagnostics
            .iter()
            .filter_map(|diagnostic| {
                let line = diagnostic.line?.checked_sub(1)?;
                Some(SourceDiagnostic::new(line, severity, &diagnostic.message).source("Geomera"))
            })
            .collect();
        let _ = self.source.set_diagnostics(None, markers);
        self.preview = Some((revision, preview));
    }

    fn current_report(&self) -> Option<&SolveReport> {
        let (_, preview) = self.preview.as_ref()?;
        preview.as_ref().ok().map(|(report, _)| report)
    }

    fn current_source_map(&self) -> Option<&SourceMap> {
        let (revision, preview) = self.preview.as_ref()?;
        if *revision != self.source.version() {
            return None;
        }
        preview.as_ref().ok().map(|(_, map)| map)
    }

    fn reveal_entity(&self, entity: SourceEntity) {
        if let Some(span) = self
            .current_source_map()
            .and_then(|map| map.declaration(entity))
        {
            links::reveal(&self.source, span);
        }
    }

    fn geometry(&self) -> Option<&Geometry> {
        Self::branch_geometry(self.current_report()?, self.branch)
    }

    fn branch_geometry(report: &SolveReport, branch: usize) -> Option<&Geometry> {
        match branch {
            0 => report.geometry.as_ref(),
            branch => report.alternatives.get(branch - 1),
        }
    }

    fn busy(&self) -> bool {
        self.pending.is_some() || self.worker.is_some()
    }

    fn save(&mut self) {
        let Some(path) = &self.path else { return };
        if self.saved_revision == self.source.version() {
            return;
        }
        let text = self.source.text();
        let source = if self.disk_source.contains("\r\n")
            && self.disk_source.matches("\r\n").count() == self.disk_source.matches('\n').count()
        {
            text.replace('\n', "\r\n")
        } else {
            text
        };
        let result = std::fs::read_to_string(path).and_then(|current| {
            if current != self.disk_source {
                return Err(std::io::Error::other(
                    "The file changed on disk. Copy your source before reopening it.",
                ));
            }
            if source == current {
                return Ok(());
            }
            std::fs::write(path, &source)
        });
        match result {
            Ok(()) => {
                self.disk_source = source;
                self.saved_revision = self.source.version();
                self.source.mark_saved();
                self.file_error = None;
            }
            Err(error) => self.file_error = Some(format!("{}: {error}", path.display())),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let tokens = Tokens::of(ui.ctx());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 11.0;
            let (mark, painter) = ui.allocate_painter(Vec2::splat(22.0), egui::Sense::hover());
            let rect = mark.rect;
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
            painter.circle_filled(rect.center(), 2.0, tokens.accent.default);
            ui.label(egui::RichText::new("Geomera").size(18.0).strong());
            ui.separator();
            let filename = self
                .path
                .as_ref()
                .and_then(|path| path.file_name())
                .map_or_else(|| "Bracket example".into(), |name| name.to_string_lossy());
            ui.label(egui::RichText::new(filename).color(tokens.text.muted));
            let modified = self.path.is_some() && self.saved_revision != self.source.version();
            if modified {
                ui.colored_label(tokens.status.warning, "Unsaved");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let export_ready = !self.busy() && self.geometry().is_some();
                ui.add_enabled_ui(export_ready, |ui| {
                    ui.menu_button("Export", |ui| {
                        if let Some(geometry) = self.geometry() {
                            if ui.button("Copy SVG").clicked() {
                                ui.ctx().copy_text(geomera::render_svg(geometry));
                                ui.close();
                            }
                            if ui.button("Copy DXF").clicked() {
                                ui.ctx().copy_text(geomera::render_dxf(geometry));
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Copy the selected branch as SVG or DXF");
                });
                if self.path.is_some()
                    && ui
                        .add_enabled(modified, egui::Button::new("Save source"))
                        .clicked()
                {
                    self.save();
                }
            });
        });
        if let Some(error) = &self.file_error {
            ui.colored_label(tokens.status.danger, error);
        }
    }

    fn source_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Sketch source");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Copy source").clicked() {
                    ui.ctx().copy_text(self.source.text());
                }
            });
        });
        ui.add_space(10.0);
        let output = CodeEditor::new()
            .label("Sketch source")
            .height(ui.available_height() - 56.0)
            .show(ui, &self.source);
        for signal in output.signals {
            match signal {
                Signal::Changed { .. } => {
                    let _ = self.source.set_diagnostics(None, Vec::new());
                    self.pending = Some(Instant::now() + DEBOUNCE);
                    ui.ctx().request_repaint_after(DEBOUNCE);
                }
                Signal::Saved { .. } => self.save(),
                _ => {}
            }
        }
    }

    fn status_panel(&self, ui: &mut egui::Ui) {
        let tokens = Tokens::of(ui.ctx());
        if self.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Solving…");
            });
            return;
        }
        match &self.preview {
            Some((_, Ok((report, _)))) => {
                let (status, color) = match report.status {
                    geomera::SolveStatus::Solved => ("Solved", tokens.status.success),
                    geomera::SolveStatus::Underdetermined => {
                        ("Underdetermined", tokens.status.warning)
                    }
                    geomera::SolveStatus::Inconsistent => ("Inconsistent", tokens.status.danger),
                    geomera::SolveStatus::Unresolved => ("Unresolved", tokens.status.danger),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(status).color(color).strong());
                    if let Some(degrees) = report.degrees_of_freedom {
                        ui.separator();
                        ui.label(format!("{degrees} degrees of freedom"));
                    }
                    if let Some(geometry) = self.geometry() {
                        ui.separator();
                        let profiles = geometry.profiles.len();
                        let holes: usize = geometry
                            .profiles
                            .iter()
                            .map(|profile| profile.holes.len())
                            .sum();
                        ui.label(format!(
                            "{profiles} {} · {holes} {}",
                            if profiles == 1 { "profile" } else { "profiles" },
                            if holes == 1 { "hole" } else { "holes" },
                        ));
                    }
                });
                if !report.diagnostics.is_empty() {
                    ui.add_space(5.0);
                    let diagnostic_color = if report.status.is_feasible() {
                        tokens.status.warning
                    } else {
                        tokens.status.danger
                    };
                    egui::ScrollArea::vertical()
                        .max_height(82.0)
                        .show(ui, |ui| {
                            for diagnostic in &report.diagnostics {
                                ui.colored_label(diagnostic_color, diagnostic.to_string());
                            }
                        });
                }
            }
            Some((_, Err(error))) => {
                ui.colored_label(tokens.status.danger, error.to_string());
            }
            None => {}
        }
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        let tokens = Tokens::of(ui.ctx());
        egui::Panel::bottom("solve-status")
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface.panel)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .corner_radius(6),
            )
            .show(ui, |ui| self.status_panel(ui));
        ui.horizontal(|ui| {
            ui.heading("Geometry");
            let branch_count = self
                .current_report()
                .map_or(0, |report| report.alternatives.len() + 1);
            if branch_count > 1 {
                egui::ComboBox::from_id_salt("branch")
                    .selected_text(format!("Branch {} of {branch_count}", self.branch + 1))
                    .show_ui(ui, |ui| {
                        for branch in 0..branch_count {
                            ui.selectable_value(
                                &mut self.branch,
                                branch,
                                format!("Branch {}", branch + 1),
                            );
                        }
                    });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Fit")
                    .on_hover_text("Fit the entire sketch")
                    .clicked()
                {
                    self.view = canvas::View::default();
                }
                if ui.button("+").on_hover_text("Zoom in").clicked() {
                    self.view.zoom_by(1.25);
                }
                ui.label(
                    egui::RichText::new(format!("{}%", self.view.zoom_percent()))
                        .monospace()
                        .color(tokens.text.muted),
                )
                .on_hover_text("Drag the canvas to pan. Scroll to zoom around the pointer.");
                if ui.button("−").on_hover_text("Zoom out").clicked() {
                    self.view.zoom_by(0.8);
                }
            });
        });
        ui.add_space(10.0);
        let source_map = self.current_source_map();
        let interactive = source_map.is_some();
        let selection = source_map.and_then(|map| links::selected_entity(&self.source, map));
        // Borrow the preview separately so the view can keep its pan and zoom state.
        let geometry = self.preview.as_ref().and_then(|(_, preview)| {
            let (report, _) = preview.as_ref().ok()?;
            Self::branch_geometry(report, self.branch)
        });
        if let Some(entity) = self.view.show(ui, geometry, selection, interactive) {
            self.reveal_entity(entity);
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.poll_preview(ui.ctx());
        if ui.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::S,
            ))
        }) {
            self.save();
        }
        let tokens = Tokens::of(ui.ctx());
        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface.panel)
                    .inner_margin(egui::Margin::symmetric(16, 11)),
            )
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("source")
            .default_size(372.0)
            .min_size(278.0)
            .resizable(true)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface.panel)
                    .inner_margin(14.0),
            )
            .show(ui, |ui| self.source_panel(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface.canvas)
                    .inner_margin(14.0),
            )
            .show(ui, |ui| self.preview_panel(ui));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().map(PathBuf::from);
    if args.next().is_some() {
        return Err("usage: geomera-editor [SKETCH.geom]".into());
    }
    let source = path
        .as_ref()
        .map_or_else(|| Ok(geomera::BRACKET.to_owned()), std::fs::read_to_string)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([820.0, 510.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Geomera",
        options,
        Box::new(move |creation| Ok(Box::new(Editor::new(source, path, &creation.egui_ctx)))),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn editing_clears_diagnostics_and_queues_a_new_solve() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new("sketch example\n    broken\n".into(), None, &ctx);
        editor.pending = None;
        editor.publish_preview(
            editor.source.version(),
            Err(geomera::parse(&editor.source.text()).unwrap_err()),
        );
        assert_eq!(editor.source.diagnostics()[0].line, 1);

        let (send, receive) = mpsc::channel();
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        send.send((editor.source.version(), Ok((geomera::solve(&sketch), map))))
            .unwrap();
        editor.worker = Some(receive);
        editor.source.request_focus();
        ctx.run_ui(egui::RawInput::default(), |ui| editor.source_panel(ui))
            .textures_delta
            .clear();
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Text("!".into())],
                ..Default::default()
            },
            |ui| editor.source_panel(ui),
        )
        .textures_delta
        .clear();

        assert!(editor.source.text().starts_with("!sketch"));
        assert!(editor.source.diagnostics().is_empty());
        assert!(editor.pending.is_some());
        editor.poll_preview(&ctx);
        assert!(matches!(editor.preview, Some((_, Err(_)))));
    }

    #[test]
    fn linking_uses_the_same_source_revision_as_the_displayed_geometry() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        editor.publish_preview(editor.source.version(), Ok((geomera::solve(&sketch), map)));

        editor.reveal_entity(SourceEntity::Point(1));
        assert_eq!(editor.source.selected_text(), "B");
        assert!(editor.current_source_map().is_some());

        let changed = geomera::BRACKET.replace("point A, B", "point A, X");
        editor.source.set_text(None, &changed, "test").unwrap();
        let selection = editor.source.selection();
        assert!(editor.geometry().is_some());
        assert!(editor.current_source_map().is_none());
        editor.reveal_entity(SourceEntity::Point(2));
        assert_eq!(editor.source.selection(), selection);
    }

    #[test]
    fn saving_preserves_crlf_and_refuses_external_changes() {
        let ctx = egui::Context::default();
        let path =
            std::env::temp_dir().join(format!("geomera-save-test-{}.geom", std::process::id()));
        let original = "sketch first\r\n";
        std::fs::File::create_new(&path)
            .unwrap()
            .write_all(original.as_bytes())
            .unwrap();
        let mut editor = Editor::new(original.into(), Some(path.clone()), &ctx);

        editor
            .source
            .set_text(None, "sketch second\n", "test")
            .unwrap();
        editor.save();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "sketch second\r\n");
        assert_eq!(editor.saved_revision, editor.source.version());

        std::fs::write(&path, "sketch external\r\n").unwrap();
        editor
            .source
            .set_text(None, "sketch third\n", "test")
            .unwrap();
        editor.save();
        let on_disk = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(on_disk, "sketch external\r\n");
        assert!(editor.file_error.is_some());
        assert_ne!(editor.saved_revision, editor.source.version());
    }
}
