use super::{highlight::SketchHighlighter, keyword_help::KeywordHelp};
use eframe::egui;
use egui_pop_editors::{CodeEditor, EditorOutput, EditorState};

fn source_buffer(id: impl Into<String>, text: &str) -> EditorState {
    EditorState::new(id, text)
        .indent_with("    ")
        .highlighter(Box::new(SketchHighlighter::default()))
}

pub(super) fn document(text: &str, ctx: &egui::Context) -> EditorState {
    source_buffer("sketch-source", text).assist(Box::new(KeywordHelp::new(ctx)))
}

pub(super) fn draft(source: &EditorState) -> EditorState {
    let draft = source_buffer(source.id(), &source.text()).read_only(true);
    for line in source.folded() {
        draft.fold(line);
    }
    draft.set_selection(source.selection());
    draft
}

pub(super) fn show(ui: &mut egui::Ui, source: &EditorState, editing: bool) -> EditorOutput {
    CodeEditor::new()
        .label("Sketch source")
        .status(false)
        .assist(editing)
        .show(ui, source)
}
