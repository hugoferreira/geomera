mod canvas;
mod completion_menu;
mod constraint_overlay;
mod feedback;
mod help;
mod highlight;
mod icon_study;
mod icons;
mod keyword_completion;
mod links;
#[cfg(target_os = "macos")]
mod native_menu;
mod point_drag;
mod preview;
mod source_editor;
mod workspace;

use eframe::egui;
use egui_pop_core::theme::{self, ThemeSpec};
use egui_pop_editors::markers::{Diagnostic as SourceDiagnostic, Severity};
use egui_pop_editors::{EditorState, Signal};
use geomera::{
    Diagnostic, Geometry, Position, PreviewSolver, SolveReport, SourceEntity, SourceMap,
};
use preview::{DragSolve, Preview, PreviewDrawing, PreviewJob, PreviewOutput, PreviewRequest};
use std::path::PathBuf;
use std::sync::{
    Arc,
    mpsc::{RecvTimeoutError, TryRecvError},
};
use std::time::{Duration, Instant};

// A fast initial solve can replace the loading frame within this UI budget.
const FIRST_PREVIEW_BUDGET: Duration = Duration::from_millis(2);

struct DragPreview {
    edit: point_drag::PointDrag,
    preview: Option<(u64, Preview)>,
    drawing: Option<PreviewDrawing>,
    pending: bool,
    point: usize,
    branch: usize,
}

impl DragPreview {
    fn request(&self) -> PreviewRequest {
        PreviewRequest::Drag {
            id: self.edit.id,
            revision: self.edit.draft.version(),
        }
    }
}

struct ReleasedDrag {
    revision: u64,
    point: usize,
    target: Position,
    drawing: Option<PreviewDrawing>,
}

struct Editor {
    source: EditorState,
    source_hover: help::SourceHover,
    completion: source_editor::CompletionSession,
    path: Option<PathBuf>,
    untitled_name: &'static str,
    disk_source: String,
    file_error: Option<String>,
    preview: Option<(u64, Preview)>,
    last_solved: Option<Arc<SolveReport>>,
    saved_revision: u64,
    pending: bool,
    worker: Option<PreviewJob>,
    preview_solver: PreviewSolver,
    drag: Option<DragPreview>,
    released_drag: Option<ReleasedDrag>,
    last_drag_id: u64,
    branch: usize,
    branch_chosen: bool,
    view: canvas::View,
    workspace: workspace::Workspace,
    #[cfg(target_os = "macos")]
    native_menu: Option<native_menu::Menu>,
}

fn editor_theme() -> ThemeSpec {
    ThemeSpec::new("one-dark-pro")
        .override_token("syntax.constant", "{gold.11}".into())
        .override_token("syntax.number", "#73c7b8".into())
        .override_token("syntax.type", "#c9a0dc".into())
        // Use the same theme tokens as the X and Y labels on the preview grid.
        .override_token("syntax.tag", "{danger}".into())
        .override_token("syntax.macro", "{success}".into())
        .override_token("editor-frame.rest.fill", "{surface.sunken}".into())
        .override_token("editor.gutter", "{surface.sunken}".into())
        .override_token("editor.line-number", "{gray.8}".into())
        .override_token("editor.line-number-active", "{gray.9}".into())
}

impl Editor {
    fn new(source: String, path: Option<PathBuf>, ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        theme::install(ctx, &editor_theme());
        let (editor, source_hover, completion) = source_editor::document(&source);
        Self {
            saved_revision: editor.version(),
            disk_source: source,
            source: editor,
            source_hover,
            completion,
            path,
            untitled_name: "Bracket example",
            file_error: None,
            preview: None,
            last_solved: None,
            pending: true,
            worker: None,
            preview_solver: PreviewSolver::default(),
            drag: None,
            released_drag: None,
            last_drag_id: 0,
            branch: 0,
            branch_chosen: false,
            view: canvas::View::default(),
            workspace: workspace::Workspace::default(),
            #[cfg(target_os = "macos")]
            native_menu: None,
        }
    }

    fn poll_preview(&mut self, ctx: &egui::Context) {
        if self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.edit.source_revision != self.source.version())
        {
            self.cancel_point_drag(ctx);
            self.queue_source_preview(ctx);
        }
        self.receive_preview(Duration::ZERO);
        self.start_preview(ctx);
    }

    fn receive_preview(&mut self, wait: Duration) {
        if let Some(worker) = &self.worker {
            let request = worker.request;
            let result = if wait.is_zero() {
                worker.result.try_recv()
            } else {
                worker
                    .result
                    .recv_timeout(wait)
                    .map_err(|error| match error {
                        RecvTimeoutError::Timeout => TryRecvError::Empty,
                        RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
                    })
            };
            match result {
                Ok((result, solver)) => {
                    self.worker = None;
                    self.preview_solver = solver;
                    if let Some(result) = result {
                        self.accept_output(request, result);
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.accept_output(
                        request,
                        PreviewOutput::report(Err(Diagnostic {
                            code: "preview_failed",
                            line: None,
                            message: "Preview worker stopped. Edit the source to retry.".into(),
                        })),
                    );
                }
            }
        }
    }

    fn start_preview(&mut self, ctx: &egui::Context) {
        if self.worker.is_some() {
            return;
        }
        let next = if let Some(drag) = &mut self.drag {
            std::mem::take(&mut drag.pending).then(|| {
                let hint = drag.drawing.clone().or_else(|| {
                    self.last_solved
                        .as_ref()
                        .map(|report| PreviewDrawing::Report(Arc::clone(report), self.branch))
                });
                (
                    drag.request(),
                    drag.edit.draft.text(),
                    Some(DragSolve {
                        point: drag.point,
                        hint,
                    }),
                )
            })
        } else {
            std::mem::take(&mut self.pending).then(|| {
                (
                    PreviewRequest::Source(self.source.version()),
                    self.source.text(),
                    None,
                )
            })
        };
        if let Some((request, source, drag)) = next {
            self.worker = Some(PreviewJob::start(
                request,
                source,
                drag,
                std::mem::take(&mut self.preview_solver),
                ctx.clone(),
            ));
        }
    }

    fn accept_output(&mut self, request: PreviewRequest, output: PreviewOutput) {
        match request {
            PreviewRequest::Source(revision) if revision == self.source.version() => match output {
                PreviewOutput::Report(result) => self.publish_preview(revision, *result),
                PreviewOutput::Drawing(drawing) => {
                    // Release committed the draft while its drawing was being refined.
                    if let Some(released) = &mut self.released_drag
                        && released.revision == revision
                    {
                        released.drawing = Some(PreviewDrawing::Continued(drawing));
                        self.pending = true;
                    }
                }
            },
            PreviewRequest::Drag { id, revision } => {
                if !self.drag.as_ref().is_some_and(|drag| {
                    drag.edit.id == id && drag.edit.source_revision == self.source.version()
                }) {
                    return;
                }
                let result = match output {
                    PreviewOutput::Report(result) => *result,
                    PreviewOutput::Drawing(drawing) => {
                        self.drag.as_mut().unwrap().drawing =
                            Some(PreviewDrawing::Continued(drawing));
                        return;
                    }
                };
                let branch = result
                    .as_ref()
                    .map_or(self.branch, |(report, _)| self.branch_for(report));
                let drag = self.drag.as_mut().unwrap();
                // Draw the latest feasible draft while coalescing pointer updates.
                // Source diagnostics need ranges for the exact draft revision.
                if let Ok((report, _)) = &result
                    && drawable_geometry(report, branch).is_some()
                {
                    drag.drawing = Some(PreviewDrawing::Report(Arc::clone(report), branch));
                }
                if drag.edit.draft.version() == revision {
                    Self::set_source_diagnostics(&drag.edit.draft, &result, branch);
                    drag.branch = branch;
                    drag.preview = Some((revision, result));
                }
            }
            _ => {}
        }
    }

    fn publish_preview(&mut self, revision: u64, preview: Preview) {
        if self
            .released_drag
            .as_ref()
            .is_some_and(|released| released.revision == revision)
        {
            self.released_drag = None;
        }
        if revision == self.source.version()
            && let Ok((report, _)) = &preview
            && drawable_geometry(report, 0).is_some()
        {
            self.branch_chosen |= self.branch != 0;
            self.branch = self.branch_for(report);
            self.last_solved = Some(Arc::clone(report));
        }
        self.preview = Some((revision, preview));
        self.update_source_diagnostics();
    }

    fn branch_for(&self, report: &SolveReport) -> usize {
        if !self.branch_chosen && self.branch == 0 {
            return 0;
        }
        self.geometry().map_or_else(
            || self.branch.min(report.alternatives.len()),
            |previous| links::continued_branch(previous, report, self.branch),
        )
    }

    fn update_source_diagnostics(&self) {
        let Some((revision, preview)) = &self.preview else {
            return;
        };
        if *revision != self.source.version() {
            return;
        }
        Self::set_source_diagnostics(&self.source, preview, self.branch);
    }

    fn set_source_diagnostics(source: &EditorState, preview: &Preview, branch: usize) {
        let (diagnostics, severity) = match preview {
            Ok((report, _)) => (
                report
                    .diagnostics_for_branch(branch.min(report.alternatives.len()))
                    .collect(),
                if report.status.is_feasible() {
                    Severity::Warning
                } else {
                    Severity::Error
                },
            ),
            Err(diagnostic) => (vec![diagnostic], Severity::Error),
        };
        let markers = diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.code != "branch_selection")
            .filter_map(|diagnostic| {
                let line = diagnostic.line?.checked_sub(1)?;
                let text = source.lines(line, line + 1);
                let code = text.split('#').next().unwrap_or_default().trim_end();
                let indent = code.len() - code.trim_start().len();
                let columns = code[..indent].chars().count()..code.chars().count();
                let severity = match diagnostic.code {
                    "locally_dependent" => Severity::Info,
                    _ => severity,
                };
                let marker =
                    SourceDiagnostic::new(line, severity, &diagnostic.message).source("Geomera");
                Some(if columns.is_empty() {
                    marker
                } else {
                    marker.columns(columns.start, columns.end)
                })
            })
            .collect();
        let _ = source.set_diagnostics(None, markers);
    }

    fn current_report(&self) -> Option<&SolveReport> {
        let (_, preview) = self.preview.as_ref()?;
        preview.as_ref().ok().map(|(report, _)| report.as_ref())
    }

    fn current_source_map(&self) -> Option<&SourceMap> {
        Self::source_map_at(self.preview.as_ref(), self.source.version())
    }

    fn source_map_at(preview: Option<&(u64, Preview)>, version: u64) -> Option<&SourceMap> {
        let (revision, preview) = preview?;
        if *revision != version {
            return None;
        }
        let (report, map) = preview.as_ref().ok()?;
        drawable_geometry(report, 0).map(|_| map)
    }

    fn reveal_constraint(&self, line: usize) {
        if let Some(source) = self.current_source_map().and_then(|map| {
            map.constraints()
                .iter()
                .find(|source| source.statement.line == line)
        }) {
            links::reveal(&self.source, &source.statement);
        }
    }

    fn reveal_entity(&self, entity: SourceEntity) {
        if let Some(span) = self
            .current_source_map()
            .and_then(|map| map.declaration(entity))
        {
            links::reveal(&self.source, span);
        }
    }

    fn reveal_dimension(&self, id: geomera::DimensionId) {
        let Some(map) = self.current_source_map() else {
            return;
        };
        let Some(dimension) = map.dimension(id) else {
            return;
        };
        let span = dimension
            .target
            .as_ref()
            .map(|target| &target.value)
            .or(dimension.annotation.as_ref())
            .or_else(|| match id {
                geomera::DimensionId::Automatic(entity) => map.declaration(entity),
                geomera::DimensionId::Annotation(_) => None,
            });
        if let Some(span) = span {
            links::reveal(&self.source, span);
            if dimension
                .target
                .as_ref()
                .is_some_and(|target| target.literal.is_some())
            {
                self.source.request_focus();
            }
        }
    }

    fn geometry(&self) -> Option<&Geometry> {
        self.last_solved.as_ref()?.branch_geometry(self.branch)
    }

    fn current_geometry(&self) -> Option<&Geometry> {
        let (revision, preview) = self.preview.as_ref()?;
        if *revision != self.source.version() {
            return None;
        }
        drawable_geometry(&preview.as_ref().ok()?.0, self.branch)
    }

    fn busy(&self) -> bool {
        self.pending || self.worker.is_some() || self.drag.is_some()
    }

    fn queue_source_preview(&mut self, ctx: &egui::Context) {
        self.released_drag = None;
        let _ = self.source.set_diagnostics(None, Vec::new());
        self.pending = true;
        self.cancel_preview_job(ctx);
    }

    fn cancel_preview_job(&self, ctx: &egui::Context) {
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        ctx.request_repaint();
    }

    fn cancel_point_drag(&mut self, ctx: &egui::Context) {
        self.view.cancel_point_drag(ctx);
        if let Some(drag) = self.drag.take()
            && let Some(worker) = &self.worker
            && matches!(worker.request, PreviewRequest::Drag { id, .. } if id == drag.edit.id)
        {
            worker.cancel();
        }
        ctx.request_repaint();
    }

    fn drag_point(
        &mut self,
        ctx: &egui::Context,
        point: usize,
        start: geomera::Position,
        target: geomera::Position,
        precision: point_drag::Precision,
        finished: bool,
    ) {
        if self.drag.is_none() {
            self.last_drag_id += 1;
            let edit = self.current_source_map().and_then(|map| {
                point_drag::PointDrag::new(
                    self.last_drag_id,
                    &self.source,
                    map,
                    point,
                    start,
                    precision,
                )
            });
            let Some(edit) = edit else {
                self.view.cancel_point_drag(ctx);
                return;
            };
            self.drag = Some(DragPreview {
                edit,
                preview: None,
                drawing: None,
                pending: false,
                point,
                branch: self.branch,
            });
        }
        let drag = self.drag.as_mut().unwrap();
        if drag.edit.source_revision != self.source.version() {
            self.cancel_point_drag(ctx);
            self.queue_source_preview(ctx);
            return;
        }
        if drag.edit.update(target) {
            drag.pending = true;
            let _ = drag.edit.draft.set_diagnostics(None, Vec::new());
        }
        if finished {
            let drag = self.drag.take().unwrap();
            let request = drag.request();
            let revision = drag.edit.draft.version();
            if drag.edit.finish(&self.source) {
                if let Some((solved_revision, preview)) = drag.preview
                    && solved_revision == revision
                    && preview
                        .as_ref()
                        .err()
                        .is_none_or(|problem| problem.code != "preview_failed")
                {
                    self.pending = false;
                    self.publish_preview(self.source.version(), preview);
                    ctx.request_repaint();
                } else {
                    let committed = self.source.version();
                    if let Some(worker) = &mut self.worker
                        && worker.request == request
                    {
                        // Its source text is now the committed source.
                        worker.request = PreviewRequest::Source(committed);
                        self.pending = false;
                        ctx.request_repaint();
                    } else {
                        self.queue_source_preview(ctx);
                    }
                    self.released_drag = Some(ReleasedDrag {
                        revision: committed,
                        point,
                        target,
                        drawing: drag.drawing,
                    });
                }
                self.source.request_focus();
            } else {
                self.cancel_preview_job(ctx);
            }
        }
    }

    fn save(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            #[cfg(target_os = "macos")]
            if self.native_menu.is_some() {
                return self.save_as();
            }
            return false;
        };
        if self.saved_revision == self.source.version() {
            return true;
        }
        self.write_source(path, true)
    }

    fn write_source(&mut self, path: PathBuf, check_disk: bool) -> bool {
        let text = self.source.text();
        let source = if self.disk_source.contains("\r\n")
            && self.disk_source.matches("\r\n").count() == self.disk_source.matches('\n').count()
        {
            text.replace('\n', "\r\n")
        } else {
            text
        };
        let result = (|| {
            if check_disk && std::fs::read_to_string(&path)? != self.disk_source {
                return Err(std::io::Error::other(
                    "The file changed on disk. Copy your source before reopening it.",
                ));
            }
            if check_disk && source == self.disk_source {
                return Ok(());
            }
            std::fs::write(&path, &source)
        })();
        match result {
            Ok(()) => {
                self.disk_source = source;
                self.path = Some(path);
                self.saved_revision = self.source.version();
                self.source.mark_saved();
                self.file_error = None;
                true
            }
            Err(error) => {
                self.report_file_error(&path, error);
                false
            }
        }
    }

    fn report_file_error(&mut self, path: &std::path::Path, error: std::io::Error) {
        self.file_error = Some(format!("{}: {error}", path.display()));
        self.workspace.show_diagnostics();
    }

    fn source_panel(&mut self, ui: &mut egui::Ui) {
        let source = self
            .drag
            .as_ref()
            .map_or(&self.source, |drag| &drag.edit.draft);
        let output = source_editor::show(ui, source, &mut self.completion, self.drag.is_none());
        if self.drag.is_none() {
            // Source help also applies to parsed constraints in an inconsistent sketch.
            let map = self
                .preview
                .as_ref()
                .filter(|(revision, _)| *revision == source.version())
                .and_then(|(_, preview)| preview.as_ref().ok())
                .map(|(_, map)| map);
            self.source_hover.show(&output.response, source, map);
        } else {
            self.source_hover.clear();
        }
        for signal in output.signals {
            match signal {
                Signal::Changed { .. } if self.drag.is_none() => {
                    self.queue_source_preview(ui.ctx())
                }
                Signal::Saved { .. } if self.drag.is_none() => {
                    self.save();
                }
                _ => {}
            }
        }
    }

    fn canvas_geometry<'a>(
        drag: Option<&'a DragPreview>,
        last_solved: Option<&'a SolveReport>,
        branch: usize,
    ) -> Option<&'a Geometry> {
        drag.and_then(|drag| drag.drawing.as_ref()?.geometry())
            .or_else(|| last_solved?.branch_geometry(branch))
    }

    fn canvas_selection<'a>(
        source: &EditorState,
        source_map: Option<&'a SourceMap>,
        drag: Option<&DragPreview>,
    ) -> links::CanvasSelection<'a> {
        if let Some(drag) = drag {
            links::CanvasSelection {
                entity: Some(SourceEntity::Point(drag.point)),
                ..Default::default()
            }
        } else {
            source_map.map_or_else(links::CanvasSelection::default, |map| {
                links::CanvasSelection::from_source(source, map)
            })
        }
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        let source_map = Self::source_map_at(self.preview.as_ref(), self.source.version());
        let selection = Self::canvas_selection(&self.source, source_map, self.drag.as_ref());
        let geometry =
            Self::canvas_geometry(self.drag.as_ref(), self.last_solved.as_deref(), self.branch);
        let frame = self
            .view
            .prepare(ui, geometry, &selection, source_map, self.source.version());
        let (source_map, selection, geometry) = if let Some(canvas::Pick::DragPoint {
            point,
            start,
            target,
            precision,
            finished,
        }) = frame.pick
        {
            drop(selection);
            self.drag_point(ui.ctx(), point, start, target, precision, finished);
            let source_map = Self::source_map_at(self.preview.as_ref(), self.source.version());
            let selection = Self::canvas_selection(&self.source, source_map, self.drag.as_ref());
            let geometry =
                Self::canvas_geometry(self.drag.as_ref(), self.last_solved.as_deref(), self.branch);
            (source_map, selection, geometry)
        } else {
            (source_map, selection, geometry)
        };
        let released = self
            .released_drag
            .as_ref()
            .filter(|released| released.revision == self.source.version());
        let released_point = released.map(|released| (released.point, released.target));
        let geometry = released
            .and_then(|released| released.drawing.as_ref()?.geometry())
            .or(geometry);
        let pick = self
            .view
            .paint(ui, frame, geometry, &selection, source_map, released_point);
        drop(selection);
        if let Some(pick) = pick {
            match pick {
                canvas::Pick::Entity(entity) => self.reveal_entity(entity),
                canvas::Pick::Dimension(id) => self.reveal_dimension(id),
                canvas::Pick::Constraint(line) => self.reveal_constraint(line),
                canvas::Pick::LockPoint(point) => {
                    if let (Some(map), Some(geometry)) = (source_map, geometry)
                        && self.drag.is_none()
                        && point_drag::lock_here(
                            &self.source,
                            map,
                            point,
                            geometry.points[point].position,
                        )
                    {
                        self.queue_source_preview(ui.ctx());
                    }
                    return;
                }
                canvas::Pick::DragPoint { .. } => return,
                canvas::Pick::CancelPointDrag => {
                    self.cancel_point_drag(ui.ctx());
                    return;
                }
            }
            self.workspace.reveal_source();
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for Editor {
    #[cfg(target_os = "macos")]
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|input| input.viewport().close_requested()) && !self.confirm_document_change()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.handle_native_menu(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let first_preview = (self.pending
            && self.worker.is_none()
            && self.preview.is_none()
            && self.last_solved.is_none()
            && self.drag.is_none()
            && self.workspace.preview_visible(ui.available_width()))
        .then(Instant::now);
        self.poll_preview(ui.ctx());
        let bar = self.show_workspace(ui);
        if let Some(started) = first_preview {
            self.receive_preview(FIRST_PREVIEW_BUDGET.saturating_sub(started.elapsed()));
            if self.preview.is_some() {
                // Rebuild the canvas, status and source links together.
                ui.ctx()
                    .request_discard("first preview finished during the opening frame");
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.native_menu {
            menu.refresh(self);
        }
        // Input handled during the canvas pass can start its worker now.
        self.start_preview(ui.ctx());
        if cfg!(target_os = "macos") {
            frame.set_traffic_lights_position(ui.ctx(), bar.y_range(), 12.0);
        }
    }
}

fn drawable_geometry(report: &SolveReport, branch: usize) -> Option<&Geometry> {
    report
        .branch_geometry(branch)
        .filter(|geometry| !geometry.points.is_empty() || !geometry.circles.is_empty())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().map(PathBuf::from);
    if args.next().is_some() {
        return Err("usage: geomera-editor [SKETCH.geom | --icon-study]".into());
    }
    if path.as_deref() == Some(std::path::Path::new("--icon-study")) {
        return icon_study::run();
    }
    let source = path
        .as_ref()
        .map_or_else(|| Ok(geomera::BRACKET.to_owned()), std::fs::read_to_string)?;
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1180.0, 740.0])
        .with_min_inner_size([540.0, 390.0]);
    #[cfg(target_os = "macos")]
    let viewport = viewport
        // Use the bundle icon or the fallback installed by the native menu.
        .with_icon(egui::IconData::default())
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false);
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if cfg!(target_os = "macos") {
        // Prefer immediate Metal presentation with eframe's existing
        // drawable budget and WGPU's FIFO fallback.
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        "Geomera",
        options,
        Box::new(move |creation| {
            let editor = Editor::new(source, path, &creation.egui_ctx);
            #[cfg(target_os = "macos")]
            let editor = editor.with_native_menu(&creation.egui_ctx);
            Ok(Box::new(editor))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use std::time::Duration;

    #[test]
    fn component_edits_keep_the_selected_orientation_of_an_independent_line() {
        let source = "sketch pair
    point A, B, C, D
    line AB = A -- B
    line CD = C -- D
    constrain
        A = origin
        C = (20, 0)
        horizontal AB
        horizontal CD
        AB.length = 1
        CD.length = 50
";
        let ctx = egui::Context::default();
        let mut editor = Editor::new(source.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(source).unwrap();
        let old = editor.preview_solver.solve(sketch);
        let branch = (1..=old.alternatives.len())
            .find(|&index| old.branch_geometry(index).unwrap().points[3].position.x > 20.0)
            .expect("a non-default branch points right");
        editor.publish_preview(editor.source.version(), Ok((old, map)));
        editor.branch = branch;
        editor.branch_chosen = true;
        let retained = editor.geometry().unwrap().points[3].position;
        let new = source.replace("AB.length = 1", "AB.length = 2");
        let revision = editor.source.set_text(None, &new, "test").unwrap();
        let (sketch, map) = geomera::parse_with_source_map(&new).unwrap();
        let mut updated = editor.preview_solver.solve(sketch);
        if updated.branch_geometry(branch).unwrap().points[3].position == retained {
            let updated = std::sync::Arc::make_mut(&mut updated);
            let different = updated
                .alternatives
                .iter()
                .position(|geometry| geometry.points[3].position != retained)
                .expect("both orientations remain available");
            updated.alternatives.swap(branch - 1, different);
        }
        assert_ne!(
            updated.branch_geometry(branch).unwrap().points[3].position,
            retained
        );
        editor.publish_preview(revision, Ok((updated, map)));
        assert_eq!(editor.geometry().unwrap().points[3].position, retained);
    }

    #[test]
    fn unavailable_geometry_keeps_the_last_selected_drawing_without_source_links() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.branch = 2;
        let old = editor.geometry().unwrap().points[1].position;

        for text in [
            "",
            "sketch empty\n",
            "sketch broken\n    not-a-declaration\n",
            "sketch inconsistent\n    point A\n    constrain\n        A = (0, 0)\n        A = (5, 0)\n",
        ] {
            let revision = editor.source.set_text(None, text, "test").unwrap();
            let result = geomera::parse_with_source_map(text)
                .map(|(sketch, map)| (geomera::solve(&sketch).into(), map));
            editor.accept_output(
                PreviewRequest::Source(revision),
                PreviewOutput::report(result),
            );
            assert_eq!(editor.geometry().unwrap().points[1].position, old, "{text}");
            assert!(editor.current_geometry().is_none());
            assert!(editor.current_source_map().is_none());
            assert_eq!(editor.branch, 2);
        }

        let text = "sketch recovered\n    point A\n    constrain\n        A = (7, 0)\n";
        let revision = editor.source.set_text(None, text, "test").unwrap();
        let (sketch, map) = geomera::parse_with_source_map(text).unwrap();
        editor.accept_output(
            PreviewRequest::Source(revision),
            PreviewOutput::report(Ok((geomera::solve(&sketch).into(), map))),
        );
        assert_eq!(editor.current_geometry().unwrap().name, "recovered");
        assert_eq!(editor.geometry().unwrap().name, "recovered");
        assert_eq!(editor.branch, 0);
    }

    #[test]
    fn pane_names_are_navigation_only_in_compact_windows() {
        let labels_at = |width| {
            let ctx = egui::Context::default();
            let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
            let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
            editor.publish_preview(
                editor.source.version(),
                Ok((geomera::solve(&sketch).into(), map)),
            );
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 620.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let wide = labels_at(1000.0);
        assert!(
            !wide
                .iter()
                .any(|label| matches!(label.as_str(), "Source" | "Preview"))
        );
        assert!(wide.iter().any(|label| label == "100%"));
        assert!(wide.iter().any(|label| label.starts_with("Solution 1 / ")));
        let compact = labels_at(590.0);
        assert!(compact.iter().any(|label| label == "Source"));
        assert!(compact.iter().any(|label| label == "Preview"));
    }

    #[rstest::rstest]
    #[case("    constrain", "constrain", &["Start a block of relationships"])]
    #[case("    line AB = A -- B", "line", &["Line", "Path declaration", "line Edge = A -- B", "A", "B"])]
    #[case("    circle H", "circle", &["Circle", "Path declaration", "circle H, J", "H.center", "H.radius"])]
    #[case("    point A, B, C, D", "point", &["Point declaration", "point A, B", "A", "B"])]
    #[case("        A = origin", "origin", &["Origin", "Built-in point reference", "distance(A, origin) = 10", "(0, 0)"])]
    #[case("        on A X", "X", &["X axis", "Built-in sketch axis", "projection(A, B, X) = 10", "(0, 0)"])]
    #[case("        on A Y", "Y", &["Y axis", "Built-in sketch axis", "projection(A, B, Y) = 10", "(0, 0)"])]
    #[case("        A = origin", "A", &["Fixed geometry", "Before", "After"])]
    #[case("        horizontal AB", "horizontal", &["Horizontal", "horizontal <segment>",
        "horizontal <point-ref> <point-ref>", "Before", "After"])]
    #[case("        H.center = midpoint(A, C)", ".", &["Point reference", ".center", "H.center = A", "on H.center X"])]
    #[case("        H.center = midpoint(A, C)", "center", &["Point reference", ".center", "H.center = A", "on H.center X"])]
    #[case("        H.center = midpoint(A, C)", "midpoint", &["Midpoint", "Before", "After"])]
    #[case("        H.diameter = 10", "diameter", &["Length measurement", ".diameter", "H.diameter = 10"])]
    #[case("        H.diameter = 10", "H", &["Diameter", "Before", "After"])]
    #[case("        H.radius = 5", "radius", &["Length measurement", ".radius", "Cap.radius = H.radius"])]
    #[case("        A = AB.start", "start", &["Point reference", ".start", "Edge.start"])]
    #[case("        B = AB.end", "end", &["Point reference", ".end", "Edge.end"])]
    #[case("        on A AB.support", "support", &["Supporting path", ".support", "Edge.support"])]
    fn resting_over_source_shows_the_expected_help(
        #[case] row: &str,
        #[case] token: &str,
        #[case] expected: &[&str],
    ) {
        let ctx = egui::Context::default();
        let source = if geomera::BRACKET.lines().any(|line| line == row) {
            geomera::BRACKET.into()
        } else {
            geomera::BRACKET.replace("    render", &format!("{row}\n    render"))
        };
        let (sketch, map) = geomera::parse_with_source_map(&source).unwrap();
        let mut editor = Editor::new(source, None, &ctx);
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        let mut frame = |time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 620.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| editor.source_panel(ui),
            );
            output.textures_delta.clear();
            output
        };
        let first = frame(0.0, Vec::new());
        let pointer = first
            .shapes
            .iter()
            .find_map(|clipped| {
                let egui::Shape::Text(text) = &clipped.shape else {
                    return None;
                };
                if text.galley.text() != row {
                    return None;
                }
                let cursor = egui::text::CCursor::new(row.find(token).unwrap() + token.len() / 2);
                Some(text.pos + text.galley.pos_from_cursor(cursor).center().to_vec2())
            })
            .expect("source row is painted");
        let press = |pressed| egui::Event::PointerButton {
            pos: pointer,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(0.1, vec![egui::Event::PointerMoved(pointer), press(true)]);
        frame(0.2, vec![press(false)]);
        let requested = frame(0.7, Vec::new());
        assert_eq!(
            requested.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            Duration::ZERO
        );
        frame(0.8, Vec::new()); // The tooltip area measures its size on its first pass.
        let tooltip = frame(0.9, Vec::new());
        let painted_text: Vec<_> = tooltip
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        for expected in expected {
            assert!(
                painted_text.iter().any(|text| text.contains(expected)),
                "{painted_text:?}"
            );
        }
        let moved = frame(1.0, vec![egui::Event::PointerGone]);
        assert!(!moved.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Text(text) => text.galley.text().contains(expected[0]),
            _ => false,
        }));
    }

    #[test]
    fn editing_clears_diagnostics_and_queues_a_new_solve() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new("sketch example\n    broken\n".into(), None, &ctx);
        editor.pending = false;
        editor.publish_preview(
            editor.source.version(),
            Err(geomera::parse(&editor.source.text()).unwrap_err()),
        );
        assert_eq!(editor.source.diagnostics()[0].line, 1);

        let (send, receive) = mpsc::channel();
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        send.send((
            Some(PreviewOutput::report(Ok((
                geomera::solve(&sketch).into(),
                map,
            )))),
            PreviewSolver::default(),
        ))
        .unwrap();
        let obsolete = Arc::new(AtomicBool::new(false));
        editor.worker = Some(PreviewJob {
            result: receive,
            obsolete: Arc::clone(&obsolete),
            request: PreviewRequest::Source(editor.source.version()),
        });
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
        assert!(editor.pending);
        assert!(obsolete.load(Ordering::Relaxed));
        editor.poll_preview(&ctx);
        assert!(matches!(editor.preview, Some((_, Err(_)))));
        assert!(
            editor.worker.is_some(),
            "the latest revision is dispatched immediately"
        );
        assert!(!editor.pending);
    }

    #[test]
    fn selecting_a_driving_dimension_focuses_its_literal_for_typing() {
        let ctx = egui::Context::default();
        let source = geomera::BRACKET.replace("H.diameter = 10", "H.diameter = 10 # bore");
        let mut editor = Editor::new(source.clone(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(&source).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.pending = false;
        editor.reveal_dimension(geomera::DimensionId::Automatic(SourceEntity::Circle(0)));
        assert_eq!(editor.source.selected_text(), "10");

        let mut frame = |events| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| editor.source_panel(ui),
            )
            .textures_delta
            .clear();
        };
        frame(Vec::new());
        frame(vec![egui::Event::Text("16".into())]);

        let edited = source.replace("H.diameter = 10", "H.diameter = 16");
        assert_eq!(editor.source.text(), edited);
        assert!(editor.pending);
        let solved = geomera::solve(&geomera::parse(&edited).unwrap())
            .geometry
            .unwrap();
        assert!((solved.circles[0].radius - 8.0).abs() < 1e-6);
        assert!(editor.source.undo(None, "test").unwrap().is_some());
        assert_eq!(editor.source.text(), source);
        assert!(!editor.source.can_undo());
    }

    #[test]
    fn releasing_a_solved_point_drag_reuses_its_report_and_ranges() {
        let ctx = egui::Context::default();
        let text = "sketch drag\n    point A\n    constrain\n        A = (4, 5)\n";
        let mut editor = Editor::new(text.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(text).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.pending = false;
        let start = geomera::Position { x: 4.0, y: 5.0 };
        let end = geomera::Position { x: 6.0, y: 5.0 };
        editor.drag_point(
            &ctx,
            0,
            start,
            end,
            point_drag::Precision::Pointer(2),
            false,
        );
        editor.poll_preview(&ctx);
        let worker = editor.worker.take().unwrap();
        let (result, solver) = worker.result.recv_timeout(Duration::from_secs(2)).unwrap();
        editor.preview_solver = solver;
        let PreviewOutput::Report(result) = result.unwrap() else {
            panic!("expected a full preview");
        };
        let expected = Arc::clone(&result.as_ref().as_ref().unwrap().0);
        editor.accept_output(worker.request, PreviewOutput::Report(result));
        editor.drag_point(&ctx, 0, start, end, point_drag::Precision::Pointer(2), true);
        assert!(
            !editor.pending,
            "the accepted draft already solved these exact edits"
        );
        let (_, preview) = editor.preview.as_ref().unwrap();
        let (report, map) = preview.as_ref().unwrap();
        assert!(Arc::ptr_eq(report, &expected));
        assert_eq!(editor.current_geometry().unwrap().points[0].position, end);
        let span = map.point_position(0).unwrap().x[0]
            .literal
            .as_ref()
            .unwrap();
        assert_eq!(
            &editor.source.lines(span.line, span.line + 1)[span.bytes.clone()],
            "6"
        );
    }

    #[test]
    fn releasing_during_refinement_keeps_the_drawing_and_queues_a_full_solve() {
        let ctx = egui::Context::default();
        let source = include_str!("../../../tests/fixtures/drag/coupled_arc.geom");
        let mut editor = Editor::new(source.into(), None, &ctx);
        let (sketch, mut map) = geomera::parse_with_source_map(source).unwrap();
        let report = editor.preview_solver.solve(sketch);
        editor.preview_solver.populate_source_mobility(&mut map);
        editor.publish_preview(editor.source.version(), Ok((report, map)));
        editor.pending = false;
        let start = editor.current_geometry().unwrap().points[2].position;
        let target = geomera::Position { x: 0.0, y: -1.5 };
        let precision = point_drag::Precision::Pointer(3);
        editor.drag_point(&ctx, 2, start, target, precision, false);
        // Hold the worker reply until after release so the ordering is deterministic.
        let drag = editor.drag.as_mut().unwrap();
        let request = drag.request();
        let sketch = geomera::parse(&drag.edit.draft.text()).unwrap();
        let drawing = editor
            .preview_solver
            .try_refine_drag(
                &sketch,
                editor
                    .last_solved
                    .as_ref()
                    .unwrap()
                    .geometry
                    .as_ref()
                    .unwrap(),
                2,
                || false,
            )
            .unwrap();
        assert!((drawing.points[2].position.y - target.y).abs() < 1e-8);
        assert!(!geomera::hatch_strokes(&drawing, 0.0).is_empty());
        assert_eq!(editor.source.text(), source);
        let (send, receive) = mpsc::channel();
        drag.pending = false;
        editor.worker = Some(PreviewJob {
            result: receive,
            obsolete: Arc::new(AtomicBool::new(false)),
            request,
        });
        editor.drag_point(&ctx, 2, start, target, precision, true);
        assert!(editor.drag.is_none());
        assert!(!editor.pending);
        assert_eq!(
            editor.worker.as_ref().unwrap().request,
            PreviewRequest::Source(editor.source.version())
        );

        send.send((
            Some(PreviewOutput::Drawing(Arc::new(drawing))),
            std::mem::take(&mut editor.preview_solver),
        ))
        .unwrap();
        editor.poll_preview(&ctx);
        assert!(editor.released_drag.as_ref().unwrap().drawing.is_some());
        let worker = editor.worker.take().unwrap();
        let (result, solver) = worker.result.recv_timeout(Duration::from_secs(2)).unwrap();
        editor.preview_solver = solver;
        editor.accept_output(worker.request, result.unwrap());
        assert!(editor.released_drag.is_none());
        assert!((editor.current_geometry().unwrap().points[2].position.y - target.y).abs() < 1e-8);
    }

    #[test]
    fn drag_keeps_a_completed_frame_while_coalescing_to_the_newest_request() {
        let ctx = egui::Context::default();
        let source = "sketch drag\n    point A\n    constrain\n        A = (4, 5)\n";
        let mut editor = Editor::new(source.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(source).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.pending = false;
        let start = geomera::Position { x: 4.0, y: 5.0 };
        editor.drag_point(
            &ctx,
            0,
            start,
            geomera::Position { x: 6.0, y: 5.0 },
            point_drag::Precision::Pointer(2),
            false,
        );
        editor.poll_preview(&ctx);
        let request = editor.worker.as_ref().unwrap().request;
        let newest = geomera::Position { x: 7.0, y: 5.0 };
        editor.drag_point(
            &ctx,
            0,
            start,
            newest,
            point_drag::Precision::Pointer(2),
            false,
        );
        let worker = editor.worker.take().unwrap();
        assert_eq!(worker.request, request);
        assert!(!worker.obsolete.load(std::sync::atomic::Ordering::Relaxed));
        let (result, solver) = worker.result.recv_timeout(Duration::from_secs(2)).unwrap();
        editor.preview_solver = solver;
        editor.accept_output(request, result.unwrap());
        let drag = editor.drag.as_ref().unwrap();
        assert!(drag.preview.is_none(), "older ranges cannot mark the draft");
        let geometry = drag.drawing.as_ref().unwrap().geometry().unwrap();
        assert_eq!(
            geometry.points[0].position,
            geomera::Position { x: 6.0, y: 5.0 },
        );

        editor.poll_preview(&ctx);
        editor.drag_point(
            &ctx,
            0,
            start,
            newest,
            point_drag::Precision::Pointer(2),
            true,
        );
        assert!(
            !editor.pending,
            "release keeps the in-flight final revision"
        );
        let worker = editor.worker.take().unwrap();
        let revision = editor.source.version();
        assert_eq!(worker.request, PreviewRequest::Source(revision));
        let released = editor.released_drag.as_ref().unwrap();
        assert_eq!(
            (released.revision, released.point, released.target),
            (revision, 0, newest)
        );
        let retained = released.drawing.as_ref().unwrap().geometry().unwrap();
        assert_eq!(retained.points[0].position, Position { x: 6.0, y: 5.0 });
        let (result, solver) = worker.result.recv_timeout(Duration::from_secs(2)).unwrap();
        editor.preview_solver = solver;
        editor.accept_output(worker.request, result.unwrap());
        assert!(editor.released_drag.is_none());
        let settled = editor.current_geometry().unwrap().points[0].position;
        assert!((settled.x - newest.x).hypot(settled.y - newest.y) < 1e-8);

        editor.cancel_point_drag(&ctx);
        editor.drag_point(
            &ctx,
            0,
            newest,
            geomera::Position { x: 8.0, y: 5.0 },
            point_drag::Precision::Pointer(2),
            false,
        );
        let problem = Diagnostic {
            code: "stale",
            line: Some(4),
            message: "stale result".into(),
        };
        let stale_drawing = Arc::new(editor.current_geometry().unwrap().clone());
        editor.accept_output(request, PreviewOutput::Drawing(stale_drawing));
        editor.accept_output(request, PreviewOutput::report(Err(problem)));
        let drag = editor.drag.as_ref().unwrap();
        assert!(drag.preview.is_none());
        assert!(drag.drawing.is_none());
        editor.source.set_text(None, "# unrelated", "test").unwrap();
        editor.poll_preview(&ctx);
        assert!(editor.drag.is_none());
        assert_eq!(editor.source.text(), "# unrelated");
    }

    #[test]
    fn revealing_a_constraint_selects_its_statement_without_the_comment() {
        let ctx = egui::Context::default();
        let text = geomera::BRACKET.replace("parallel AB CD", "prefer parallel AB CD # notes");
        let mut editor = Editor::new(text.clone(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(&text).unwrap();
        let line = map
            .constraints()
            .iter()
            .find(|source| source.soft)
            .unwrap()
            .statement
            .line;
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.reveal_constraint(line);
        assert_eq!(editor.source.selected_text(), "prefer parallel AB CD");
    }

    #[test]
    fn linking_uses_the_same_source_revision_as_the_displayed_geometry() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(geomera::BRACKET.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );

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
