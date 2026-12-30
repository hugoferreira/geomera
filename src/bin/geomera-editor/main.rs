mod highlight;

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use egui_pop_editors::markers::{Diagnostic as SourceDiagnostic, Severity};
use egui_pop_editors::{CodeEditor, EditorState, Signal};
use geomera::{Diagnostic, Geometry, SolveReport};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const INK: Color32 = Color32::from_rgb(31, 53, 63);
const TEAL: Color32 = Color32::from_rgb(17, 108, 112);
const MUTED: Color32 = Color32::from_rgb(76, 99, 107);
const PAPER: Color32 = Color32::from_rgb(248, 251, 250);
const RULE: Color32 = Color32::from_rgb(217, 229, 226);
const ALERT: Color32 = Color32::from_rgb(154, 63, 35);
const DEBOUNCE: Duration = Duration::from_millis(160);

type Preview = Result<SolveReport, Diagnostic>;

struct Editor {
    source: EditorState,
    path: Option<PathBuf>,
    disk_source: String,
    file_error: Option<String>,
    preview: Option<Preview>,
    saved_revision: u64,
    pending: Option<Instant>,
    worker: Option<Receiver<(u64, Preview)>>,
    branch: usize,
    zoom: f32,
    pan: Vec2,
}

impl Editor {
    fn new(source: String, path: Option<PathBuf>, ctx: &egui::Context) -> Self {
        use egui_pop_core::theme::{self, ThemeSpec};
        theme::install(ctx, &ThemeSpec::new("pop-light"));
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = PAPER;
        visuals.override_text_color = Some(INK);
        visuals.extreme_bg_color = Color32::WHITE;
        ctx.set_visuals(visuals);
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
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }

    fn poll_preview(&mut self, ctx: &egui::Context) {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok((revision, result)) => {
                    self.worker = None;
                    if revision == self.source.version() {
                        if let Ok(report) = &result {
                            self.branch = self.branch.min(report.alternatives.len());
                        } else {
                            self.branch = 0;
                        }
                        self.publish_preview(result);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.publish_preview(Err(Diagnostic {
                        code: "preview_failed",
                        line: None,
                        message: "Preview worker stopped. Edit the source to retry.".into(),
                    }));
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
                let preview = geomera::parse(&source).map(|sketch| geomera::solve(&sketch));
                let _ = send.send((revision, preview));
                ctx.request_repaint();
            });
        }
    }

    fn publish_preview(&mut self, preview: Preview) {
        let (diagnostics, severity) = match &preview {
            Ok(report) if report.status.is_feasible() => {
                (&report.diagnostics[..], Severity::Warning)
            }
            Ok(report) => (&report.diagnostics[..], Severity::Error),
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
        self.preview = Some(preview);
    }

    fn current_report(&self) -> Option<&SolveReport> {
        self.preview.as_ref()?.as_ref().ok()
    }

    fn geometry(&self) -> Option<&Geometry> {
        let report = self.current_report()?;
        match self.branch {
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
        ui.horizontal(|ui| {
            ui.heading("Geomera");
            ui.separator();
            let filename = self
                .path
                .as_ref()
                .and_then(|path| path.file_name())
                .map_or_else(|| "Bracket example".into(), |name| name.to_string_lossy());
            ui.label(egui::RichText::new(filename).color(MUTED));
            if self.path.is_some() && self.saved_revision != self.source.version() {
                ui.label(egui::RichText::new("Unsaved").color(ALERT));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let export_ready = !self.busy() && self.geometry().is_some();
                if ui
                    .add_enabled(export_ready, egui::Button::new("Copy DXF"))
                    .clicked()
                    && let Some(geometry) = self.geometry()
                {
                    ui.ctx().copy_text(geomera::render_dxf(geometry));
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("Copy SVG"))
                    .clicked()
                    && let Some(geometry) = self.geometry()
                {
                    ui.ctx().copy_text(geomera::render_svg(geometry));
                }
                if self.path.is_some() && ui.button("Save source").clicked() {
                    self.save();
                }
                if ui.button("Copy source").clicked() {
                    ui.ctx().copy_text(self.source.text());
                }
            });
        });
        if let Some(error) = &self.file_error {
            ui.colored_label(ALERT, error);
        }
    }

    fn source_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Sketch source");
        ui.add_space(8.0);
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
        if self.busy() {
            ui.label("Solving…");
            return;
        }
        match &self.preview {
            Some(Ok(report)) => {
                let color = if report.status.is_feasible() {
                    TEAL
                } else {
                    ALERT
                };
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        color,
                        egui::RichText::new(report.status.to_string()).strong(),
                    );
                    if let Some(degrees) = report.degrees_of_freedom {
                        ui.label(format!("{degrees} degrees of freedom"));
                    }
                    if let Some(geometry) = self.geometry() {
                        let profiles = geometry.profiles.len();
                        let holes: usize = geometry
                            .profiles
                            .iter()
                            .map(|profile| profile.holes.len())
                            .sum();
                        ui.label(format!(
                            "{profiles} {} · {holes} {} · {}",
                            if profiles == 1 { "profile" } else { "profiles" },
                            if holes == 1 { "hole" } else { "holes" },
                            geometry.units
                        ));
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(86.0)
                    .show(ui, |ui| {
                        for diagnostic in &report.diagnostics {
                            ui.colored_label(
                                if report.status.is_feasible() {
                                    MUTED
                                } else {
                                    ALERT
                                },
                                diagnostic.to_string(),
                            );
                        }
                    });
            }
            Some(Err(error)) => {
                ui.colored_label(ALERT, error.to_string());
            }
            None => {}
        }
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Geometry");
            let branch_count = self
                .current_report()
                .map_or(0, |report| report.alternatives.len() + 1);
            if branch_count > 1 {
                egui::ComboBox::from_id_salt("branch")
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
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Fit").clicked() {
                    self.zoom = 1.0;
                    self.pan = Vec2::ZERO;
                }
                ui.label(egui::RichText::new("Drag to pan · Scroll to zoom").color(MUTED));
            });
        });
        ui.add_space(8.0);
        let height = (ui.available_height() - 88.0).max(100.0);
        let (response, painter) =
            ui.allocate_painter(Vec2::new(ui.available_width(), height), egui::Sense::drag());
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let zoom = (self.zoom * (scroll * 0.006).exp()).clamp(0.1, 30.0);
                if let Some(pointer) = response.hover_pos() {
                    self.pan +=
                        (pointer - response.rect.center() - self.pan) * (1.0 - zoom / self.zoom);
                }
                self.zoom = zoom;
            }
        }
        draw_canvas(
            &painter,
            response.rect,
            self.geometry(),
            self.zoom,
            self.pan,
        );
        ui.add_space(10.0);
        self.status_panel(ui);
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
        egui::Panel::top("toolbar")
            .frame(egui::Frame::new().fill(PAPER).inner_margin(14.0))
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("source")
            .default_size(380.0)
            .min_size(240.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(PAPER).inner_margin(14.0))
            .show(ui, |ui| self.source_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(PAPER).inner_margin(14.0))
            .show(ui, |ui| self.preview_panel(ui));
    }
}

fn draw_canvas(
    painter: &egui::Painter,
    rect: Rect,
    geometry: Option<&Geometry>,
    zoom: f32,
    pan: Vec2,
) {
    painter.rect_filled(rect, 7.0, Color32::from_rgb(235, 244, 241));
    let painter = painter.with_clip_rect(rect);
    let grid = 24.0;
    let mut x = rect.left() + pan.x.rem_euclid(grid);
    while x < rect.right() {
        painter.vline(x, rect.y_range(), Stroke::new(1.0, RULE));
        x += grid;
    }
    let mut y = rect.top() + pan.y.rem_euclid(grid);
    while y < rect.bottom() {
        painter.hline(rect.x_range(), y, Stroke::new(1.0, RULE));
        y += grid;
    }
    let Some(geometry) = geometry else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No solved geometry",
            FontId::proportional(16.0),
            MUTED,
        );
        return;
    };
    let bounds = geomera::view_bounds(geometry);
    let span_x = (bounds.max.x - bounds.min.x).max(1e-6);
    let span_y = (bounds.max.y - bounds.min.y).max(1e-6);
    let scale = ((f64::from(rect.width()) * 0.68 / span_x)
        .min(f64::from(rect.height()) * 0.68 / span_y))
        * f64::from(zoom);
    let center = rect.center() + pan;
    let position = |p: geomera::Position| {
        Pos2::new(
            center.x + ((p.x - (bounds.min.x + bounds.max.x) / 2.0) * scale) as f32,
            center.y - ((p.y - (bounds.min.y + bounds.max.y) / 2.0) * scale) as f32,
        )
    };
    let stroke = |construction| {
        if construction {
            Stroke::new(1.4, MUTED)
        } else {
            Stroke::new(2.4, TEAL)
        }
    };
    for line in geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction)
    {
        let a = position(geometry.points[line.start].position);
        let b = position(geometry.points[line.end].position);
        if line.construction {
            painter.extend(egui::Shape::dashed_line(&[a, b], stroke(true), 5.0, 4.0));
        } else {
            painter.line_segment([a, b], stroke(false));
            painter.circle_filled(a, 2.8, TEAL);
            painter.circle_filled(b, 2.8, TEAL);
        }
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        painter.circle_stroke(
            position(circle.center),
            (circle.radius * scale) as f32,
            stroke(circle.construction),
        );
    }
    for (index, point) in geometry.points.iter().enumerate() {
        if geomera::visible_isolated_point(geometry, index) {
            painter.circle_filled(
                position(point.position),
                3.0,
                stroke(point.construction).color,
            );
        }
    }
    for (anchor, label) in geomera::dimensions(geometry, 12.0 / scale) {
        painter.text(
            position(anchor),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::monospace(12.0),
            INK,
        );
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
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([760.0, 500.0]),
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
        editor.publish_preview(Err(geomera::parse(&editor.source.text()).unwrap_err()));
        assert_eq!(editor.source.diagnostics()[0].line, 1);

        let (send, receive) = mpsc::channel();
        send.send((
            editor.source.version(),
            Ok(geomera::solve(&geomera::parse(geomera::BRACKET).unwrap())),
        ))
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
        assert!(matches!(editor.preview, Some(Err(_))));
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
