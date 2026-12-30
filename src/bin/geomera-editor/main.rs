use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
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
    source: String,
    path: Option<PathBuf>,
    disk_source: String,
    file_error: Option<String>,
    preview: Option<Preview>,
    revision: usize,
    pending: Option<Instant>,
    worker: Option<Receiver<(usize, Preview)>>,
    branch: usize,
    zoom: f32,
    pan: Vec2,
}

impl Editor {
    fn new(source: String, path: Option<PathBuf>, ctx: &egui::Context) -> Self {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = PAPER;
        visuals.override_text_color = Some(INK);
        visuals.extreme_bg_color = Color32::WHITE;
        ctx.set_visuals(visuals);
        Self {
            disk_source: source.clone(),
            source,
            path,
            file_error: None,
            preview: None,
            revision: 0,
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
                    if revision == self.revision {
                        if let Ok(report) = &result {
                            self.branch = self.branch.min(report.alternatives.len());
                        } else {
                            self.branch = 0;
                        }
                        self.preview = Some(result);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.preview = Some(Err(Diagnostic {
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
            let source = self.source.clone();
            let revision = self.revision;
            self.worker = Some(receive);
            self.pending = None;
            std::thread::spawn(move || {
                let preview = geomera::parse(&source).map(|sketch| geomera::solve(&sketch));
                let _ = send.send((revision, preview));
                ctx.request_repaint();
            });
        }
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
        if let Some(path) = &self.path
            && self.disk_source != self.source
        {
            let result = std::fs::read_to_string(path).and_then(|current| {
                if current != self.disk_source {
                    return Err(std::io::Error::other(
                        "The file changed on disk. Copy your source before reopening it.",
                    ));
                }
                std::fs::write(path, &self.source)
            });
            match result {
                Ok(()) => {
                    self.disk_source.clone_from(&self.source);
                    self.file_error = None;
                }
                Err(error) => self.file_error = Some(format!("{}: {error}", path.display())),
            }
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
            if self.path.is_some() && self.disk_source != self.source {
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
                    ui.ctx().copy_text(self.source.clone());
                }
            });
        });
        if let Some(error) = &self.file_error {
            ui.colored_label(ALERT, error);
        }
    }

    fn source_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Sketch source");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{} lines", self.source.lines().count()))
                        .color(MUTED),
                );
            });
        });
        ui.add_space(8.0);
        let height = ui.available_height();
        let width = ui.available_width();
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let response = ui.add_sized(
                    [width, height],
                    egui::TextEdit::multiline(&mut self.source)
                        .font(egui::TextStyle::Monospace)
                        .code_editor()
                        .desired_width(width)
                        .layouter(&mut |ui, buffer, _| {
                            let mut job = egui::text::LayoutJob::default();
                            for line in buffer.as_str().split_inclusive('\n') {
                                let token = line.split_whitespace().next().unwrap_or_default();
                                let color = if token.starts_with('#') {
                                    MUTED
                                } else if matches!(
                                    token,
                                    "sketch"
                                        | "units"
                                        | "point"
                                        | "line"
                                        | "circle"
                                        | "constrain"
                                        | "render"
                                        | "construction"
                                ) {
                                    TEAL
                                } else {
                                    INK
                                };
                                job.append(
                                    line,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: FontId::monospace(14.0),
                                        color,
                                        ..Default::default()
                                    },
                                );
                            }
                            ui.fonts_mut(|fonts| fonts.layout_job(job))
                        }),
                );
                if response.changed() {
                    self.revision += 1;
                    self.pending = Some(Instant::now() + DEBOUNCE);
                    ui.ctx().request_repaint_after(DEBOUNCE);
                }
            });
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
