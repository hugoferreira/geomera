use eframe::egui;
use geomera::{Diagnostic, PreviewSolver, SolveReport, SourceMap};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};

pub(super) type Preview = Result<(Arc<SolveReport>, SourceMap), Diagnostic>;
type CompletedPreview = (Option<Preview>, PreviewSolver);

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
        mut solver: PreviewSolver,
        ctx: egui::Context,
    ) -> Self {
        let (send, result) = mpsc::channel();
        let obsolete = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&obsolete);
        std::thread::spawn(move || {
            let _repaint = RepaintOnExit(ctx);
            // Drop the sender before waking the UI, including on panic.
            let send = send;
            let preview = match geomera::parse_with_source_map(&source) {
                Ok((sketch, mut map)) => solver
                    .solve_until(sketch, || cancelled.load(Ordering::Relaxed))
                    .map(|report| {
                        solver.populate_source_mobility(&mut map);
                        Ok((report, map))
                    }),
                Err(diagnostic) => Some(Err(diagnostic)),
            };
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
