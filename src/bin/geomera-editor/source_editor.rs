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

pub(super) fn show(
    ui: &mut egui::Ui,
    source: &EditorState,
    editing: bool,
    map: Option<&geomera::SourceMap>,
) -> EditorOutput {
    let output = super::completion_menu::show(ui, source, editing, |ui| {
        // CodeEditor uses the available height as its minimum scroll viewport height.
        // Let scrollbars overlay the text area so they cannot grow the pane.
        ui.spacing_mut().scroll.floating_allocated_width = 0.0;
        CodeEditor::new()
            .label("Sketch source")
            .status(false)
            .assist(false)
            .show(ui, source)
    });
    if editing {
        super::keyword_help::show_constraint_hover(&output.response, source, map);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_pop_editors::{buffer::Pos, selection::Selection};

    #[test]
    fn typing_and_accepting_a_keyword_in_the_standalone_editor() {
        let ctx = egui::Context::default();
        let source = document(
            "sketch test\n    point A, B, C, D\n    line AB = A -- B\n    line CD = C -- D\n    constrain\n         AB CD",
            &ctx,
        );
        source.set_selection(Selection::caret(Pos::new(5, 8)));
        source.request_focus();
        let frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(ui, &source, true, None);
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
