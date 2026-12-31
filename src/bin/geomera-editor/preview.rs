use eframe::egui;
use geomera::{Diagnostic, Geometry, PreviewSolver, SolveReport, SourceMap};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};
use std::time::{Duration, Instant};

pub(super) type Preview = Result<(Arc<SolveReport>, SourceMap), Diagnostic>;
type CompletedPreview = (Option<PreviewOutput>, PreviewSolver);

pub(super) enum PreviewOutput {
    Report(Box<Preview>),
    Drawing(Arc<Geometry>),
}

impl PreviewOutput {
    pub fn report(preview: Preview) -> Self {
        Self::Report(Box::new(preview))
    }
}

pub(super) struct DragSolve {
    pub point: usize,
    pub hint: Option<PreviewDrawing>,
}

#[derive(Clone)]
pub(super) enum PreviewDrawing {
    Report(Arc<SolveReport>, usize),
    Continued(Arc<Geometry>),
}

impl PreviewDrawing {
    pub fn geometry(&self) -> Option<&Geometry> {
        match self {
            Self::Report(report, branch) => report.branch_geometry(*branch),
            Self::Continued(geometry) => Some(geometry),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PreviewRequest {
    Source(u64),
    Drag { id: u64, revision: u64 },
}

pub(super) struct PreviewJob {
    pub result: Receiver<CompletedPreview>,
    pub request: PreviewRequest,
    pub obsolete: Arc<AtomicBool>,
}

impl PreviewJob {
    pub fn start(
        request: PreviewRequest,
        source: String,
        drag: Option<DragSolve>,
        solver: PreviewSolver,
        ctx: egui::Context,
    ) -> Self {
        let (send, result) = mpsc::channel();
        let obsolete = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&obsolete);
        std::thread::spawn(move || {
            let _repaint = RepaintOnExit(ctx);
            // Drop the sender before waking the UI, including on panic.
            let send = send;
            let mut solver = solver;
            let preview = solve(&source, drag.as_ref(), &mut solver, || {
                cancelled.load(Ordering::Relaxed)
            });
            let _ = send.send((preview, solver));
        });
        Self {
            result,
            request,
            obsolete,
        }
    }

    pub fn cancel(&self) {
        self.obsolete.store(true, Ordering::Relaxed);
    }
}

fn solve(
    source: &str,
    drag: Option<&DragSolve>,
    solver: &mut PreviewSolver,
    cancelled: impl Fn() -> bool,
) -> Option<PreviewOutput> {
    if cancelled() {
        return None;
    }
    let (sketch, mut map) = match geomera::parse_with_source_map(source) {
        Ok(parsed) => parsed,
        Err(diagnostic) => return Some(PreviewOutput::report(Err(diagnostic))),
    };
    let direct = if let Some(drag) = drag
        && solver.can_solve_drag_in_frame()
        && !cancelled()
    {
        let start = Instant::now();
        let report = solver.try_solve_direct_drag(&sketch);
        if report.is_none()
            && let Some(hint) = drag.hint.as_ref().and_then(PreviewDrawing::geometry)
            && let Some(drawing) = solver.try_refine_drag(&sketch, hint, drag.point, || {
                cancelled() || start.elapsed() >= Duration::from_millis(5)
            })
            && !cancelled()
        {
            return Some(PreviewOutput::Drawing(Arc::new(drawing)));
        }
        report
    } else {
        None
    };
    let report = match direct {
        Some(report) => report,
        None => solver.solve_until(sketch, &cancelled)?,
    };
    if cancelled() {
        return None;
    }
    solver.populate_source_mobility(&mut map);
    Some(PreviewOutput::report(Ok((report, map))))
}

impl Drop for PreviewJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct RepaintOnExit(egui::Context);

impl Drop for RepaintOnExit {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}
