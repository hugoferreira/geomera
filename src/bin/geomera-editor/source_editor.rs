use super::{help::SourceHover, highlight::SketchHighlighter};
use egui_pop_editors::{CodeEditor, EditorOutput, EditorState};
use geomera::{CompletionIndex, CompletionQuery, SourceCompletion};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn source_buffer(id: impl Into<String>, text: &str, highlighter: SketchHighlighter) -> EditorState {
    EditorState::new(id, text)
        .indent_with("    ")
        .highlighter(Box::new(highlighter))
}

pub(super) struct CompletionSession {
    earliest_edit: Arc<AtomicUsize>,
    index: CompletionIndex,
}

impl CompletionSession {
    #[cfg(target_os = "macos")]
    pub(super) fn reset_document(&mut self) {
        self.index = CompletionIndex::default();
        self.earliest_edit.store(0, Ordering::Relaxed);
    }

    pub(super) fn complete(
        &mut self,
        source: &EditorState,
        version: u64,
        row: usize,
        query: CompletionQuery<'_>,
    ) -> Option<SourceCompletion> {
        let first = self.earliest_edit.swap(usize::MAX, Ordering::Relaxed);
        if first != usize::MAX {
            let end = source.line_count();
            let first = first.min(end);
            let text = source.lines(first, end);
            if source.version() != version {
                self.earliest_edit.store(0, Ordering::Relaxed);
                return None;
            }
            self.index
                .replace_suffix(first, text.split('\n').take(end - first));
        }
        let completion = query.complete(&self.index, row);
        (source.version() == version)
            .then_some(completion)
            .flatten()
    }
}

pub(super) fn document(text: &str) -> (EditorState, SourceHover, CompletionSession) {
    let earliest_edit = Arc::new(AtomicUsize::new(0));
    let highlighter = SketchHighlighter::default().observe_edits(earliest_edit.clone());
    let (source, hover) = SourceHover::attach(source_buffer("sketch-source", text, highlighter));
    let completion = CompletionSession {
        earliest_edit,
        index: CompletionIndex::default(),
    };
    (source, hover, completion)
}

pub(super) fn draft(source: &EditorState) -> EditorState {
    let draft =
        source_buffer(source.id(), &source.text(), SketchHighlighter::default()).read_only(true);
    for line in source.folded() {
        draft.fold(line);
    }
    draft.set_selection(source.selection());
    draft
}

pub(super) fn show(
    ui: &mut eframe::egui::Ui,
    source: &EditorState,
    completion: &mut CompletionSession,
    editing: bool,
) -> EditorOutput {
    super::completion_menu::show(ui, source, completion, editing, |ui| {
        // CodeEditor uses the available height as its minimum scroll viewport height.
        // Let scrollbars overlay the text area so they cannot grow the pane.
        ui.spacing_mut().scroll.floating_allocated_width = 0.0;
        CodeEditor::new()
            .label("Sketch source")
            .status(false)
            .assist(false)
            .show(ui, source)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;
    use egui_pop_editors::{buffer::Pos, selection::Selection};

    #[test]
    fn completion_refreshes_after_source_load_and_undo() {
        use egui_pop_editors::{buffer::Change, history::EditKind, model::Why};

        let (source, _hover, mut completion) =
            document("sketch demo\n    line Edge = A -- \n    point A, B");
        let mut labels = || {
            let line = source.lines(1, 2);
            let query = CompletionQuery::at(&line, line.len()).unwrap();
            let Some(SourceCompletion::Declaration(result)) =
                completion.complete(&source, source.version(), 1, query)
            else {
                panic!("expected line endpoint completion");
            };
            result
                .items
                .into_iter()
                .map(|item| item.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(), ["B"]);
        source
            .edit(
                None,
                vec![Change::new(Pos::new(2, 13), Pos::new(2, 14), "C")],
                Why::Edit(EditKind::Completion),
                None,
                "test",
            )
            .unwrap();
        assert_eq!(labels(), ["C"]);
        source.undo(None, "test").unwrap();
        assert_eq!(labels(), ["B"]);
        source.load("sketch demo\n    line Edge = A -- \n    point A, D");
        assert_eq!(labels(), ["D"]);
    }

    #[test]
    fn typing_and_accepting_a_keyword_in_the_standalone_editor() {
        let ctx = egui::Context::default();
        let (source, _hover, mut completion) = document(
            "sketch test\n    point A, B, C, D\n    line AB = A -- B\n    line CD = C -- D\n    constrain\n         AB CD",
        );
        source.set_selection(Selection::caret(Pos::new(5, 8)));
        source.request_focus();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(ui, &source, &mut completion, true);
                },
            );
            output.textures_delta.clear();
            output
        };
        frame(Vec::new());
        for ch in ["p", "a", "r", "a"] {
            frame(vec![egui::Event::Text(ch.into())]);
        }
        frame(Vec::new());
        frame(vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);

        assert!(source.text().ends_with("        parallel AB CD"));
        assert!(geomera::parse(&source.text()).is_ok());
    }
}
