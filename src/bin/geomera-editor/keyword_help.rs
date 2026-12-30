use eframe::egui::Context;
use egui_pop_editors::assist::{
    AssistProvider, CompletionItem, Hover, Reply, Request, WordCompletion,
};
use egui_pop_editors::buffer::{Pos, Span, byte_at};

pub(super) struct KeywordHelp {
    ctx: Context,
    completion: WordCompletion,
}

impl KeywordHelp {
    pub fn new(ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            completion: WordCompletion::default(),
        }
    }
}

impl AssistProvider for KeywordHelp {
    fn name(&self) -> String {
        "Geomera keyword help".into()
    }

    fn complete(&mut self, request: &Request, reply: Reply<Vec<CompletionItem>>) {
        self.completion.complete(request, reply);
    }

    fn hover(&mut self, request: &Request, reply: Reply<Option<Hover>>) {
        let response = (request.version == request.state.version())
            .then(|| {
                let line = request.state.lines(request.at.line, request.at.line + 1);
                hover_at(&line, request.at)
            })
            .flatten();
        let has_help = response.is_some();
        reply.deliver(response);
        if has_help {
            // The standalone widget polls replies on the next frame.
            self.ctx.request_repaint();
        }
    }
}

fn hover_at(line: &str, at: Pos) -> Option<Hover> {
    let byte = byte_at(line, at.col);
    let help = geomera::source_keyword_help(line, byte).or_else(|| {
        // The widget reports a caret column, which can round to the end of a word.
        geomera::source_keyword_help(line, byte.checked_sub(1)?)
            .filter(|help| help.bytes.end == byte)
    })?;
    let start = Pos::new(at.line, line[..help.bytes.start].chars().count());
    let end = Pos::new(at.line, line[..help.bytes.end].chars().count());
    Some(Hover {
        text: help.description.into(),
        code: Some(help.example.into()),
        span: Some(Span::new(start, end)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_resolves_the_editor_caret_on_either_edge_of_a_keyword() {
        let line = "    tangent Wall Hole left at P # λ left";
        let start = line.find("left").unwrap();
        let end = start + "left".len();
        for col in [start, start + 1, end] {
            let hover = hover_at(line, Pos::new(8, col)).unwrap();
            assert_eq!(
                hover.span,
                Some(Span::new(Pos::new(8, start), Pos::new(8, end)))
            );
            assert!(hover.text.contains("left side"));
        }
        let comment_col = line[..line.rfind("left").unwrap()].chars().count();
        assert!(hover_at(line, Pos::new(8, comment_col)).is_none());
        assert!(hover_at("    circle tangent", Pos::new(3, 13)).is_none());
    }
}
