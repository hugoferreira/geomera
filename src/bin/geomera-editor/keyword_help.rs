use eframe::egui::Context;
use egui_pop_editors::assist::{
    AssistProvider, CompletionItem, Hover, ItemKind, Reply, Request, Trigger, WordCompletion,
    reply_here,
};
use egui_pop_editors::buffer::{Pos, Span, byte_at};
use geomera::{GridShape, Units, source_keywords, source_properties};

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
        "Geomera source assist".into()
    }

    fn trigger_characters(&self) -> Vec<char> {
        vec!['.']
    }

    fn complete(&mut self, request: &Request, reply: Reply<Vec<CompletionItem>>) {
        if reply.is_cancelled() {
            return;
        }
        let items = self.completions(request);
        let has_items = !items.is_empty();
        reply.deliver(items);
        if has_items {
            self.ctx.request_repaint();
        }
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

impl KeywordHelp {
    fn completions(&mut self, request: &Request) -> Vec<CompletionItem> {
        if request.version != request.state.version() {
            return Vec::new();
        }
        let line = request.state.lines(request.at.line, request.at.line + 1);
        let before_cursor = &line[..byte_at(&line, request.at.col)];
        if before_cursor.contains('#') {
            return Vec::new();
        }
        let start = word_start(before_cursor);
        let (before_word, prefix) = before_cursor.split_at(start);

        if let Some(receiver) = before_word.strip_suffix('.') {
            let name = &receiver[word_start(receiver)..];
            if name.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_') {
                return language_items(source_properties(), prefix, ItemKind::Field);
            }
            return Vec::new();
        }

        if prefix.is_empty() && request.trigger != Trigger::Explicit {
            return Vec::new();
        }
        if before_word.trim() == "units" {
            return language_items(
                Units::ALL.into_iter().map(|unit| unit.to_string()),
                prefix,
                ItemKind::Constant,
            );
        }
        let mut words = before_word.split_whitespace();
        if words.next() == Some("grid")
            && words
                .next()
                .is_some_and(|spacing| spacing.parse::<f64>().is_ok())
            && words.next().is_none()
        {
            return language_items(
                GridShape::ALL.into_iter().map(GridShape::spelling),
                prefix,
                ItemKind::Keyword,
            );
        }

        let mut items = language_items(source_keywords(), prefix, ItemKind::Keyword);
        let (words, reply) = reply_here(request);
        self.completion.complete(request, reply);
        items.extend(
            words
                .take()
                .into_iter()
                .flatten()
                .filter(|item| !source_keywords().any(|keyword| keyword == item.label)),
        );
        items
    }
}

fn word_start(text: &str) -> usize {
    text.trim_end_matches(|ch: char| ch.is_alphanumeric() || ch == '_')
        .len()
}

fn language_items(
    spellings: impl IntoIterator<Item = impl AsRef<str> + Into<String>>,
    prefix: &str,
    kind: ItemKind,
) -> Vec<CompletionItem> {
    spellings
        .into_iter()
        .filter(|word| word.as_ref().starts_with(prefix) && word.as_ref() != prefix)
        .map(|word| CompletionItem::new(word).kind(kind))
        .collect()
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
    use egui_pop_editors::EditorState;

    fn complete(source: &str, trigger: Trigger) -> Vec<CompletionItem> {
        let (line, text) = source.lines().enumerate().last().unwrap();
        let state = EditorState::new("completion-test", source);
        let request = Request {
            id: Default::default(),
            editor: state.id(),
            version: state.version(),
            state,
            at: Pos::new(line, text.chars().count()),
            trigger,
        };
        let (answer, reply) = reply_here(&request);
        KeywordHelp::new(&Context::default()).complete(&request, reply);
        answer.take().unwrap()
    }

    #[test]
    fn completes_keywords_absent_from_the_document() {
        for (line, expected) in [
            ("para", "parallel"),
            ("prefer perp", "perpendicular"),
            ("symmetric A B ar", "around"),
            ("render\n        dim", "dimension"),
            ("hatch Wall spa", "spacing"),
            ("gri", "grid"),
        ] {
            let items = complete(&format!("sketch demo\n    {line}"), Trigger::Typing);
            assert!(
                items.iter().any(|item| {
                    item.label == expected
                        && item.kind == ItemKind::Keyword
                        && item.replace.is_none()
                }),
                "expected {expected} in {items:?}"
            );
        }
    }

    #[test]
    fn preserves_document_words_and_lists_language_keywords_only_once() {
        let items = complete(
            "sketch demo\n    line panel = A -- B\n    # parallel\n    pa",
            Trigger::Typing,
        );
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["parallel", "panel"]);
    }

    #[test]
    fn completes_units_and_properties_without_unrelated_words() {
        let units = complete("sketch demo\n    units m", Trigger::Typing);
        assert_eq!(units, [CompletionItem::new("mm").kind(ItemKind::Constant)]);
        let fields = complete("sketch demo\n    C.", Trigger::Character('.'));
        let labels: Vec<&str> = fields.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, source_properties().collect::<Vec<_>>());
        let fields = complete("sketch demo\n    on P C.sup", Trigger::Typing);
        assert_eq!(
            fields,
            [CompletionItem::new("support").kind(ItemKind::Field)]
        );
        assert!(complete("sketch demo\n    H.radius = 1.", Trigger::Character('.')).is_empty());
        assert!(complete("sketch demo\n    # παρά", Trigger::Explicit).is_empty());
    }

    #[test]
    fn completes_only_shapes_after_grid_spacing() {
        let items = complete("sketch demo\n    grid 2.5 t", Trigger::Typing);
        assert_eq!(
            items,
            [CompletionItem::new("triangular").kind(ItemKind::Keyword)]
        );
        let explicit = complete("sketch demo\n    grid 2.5 ", Trigger::Explicit);
        assert_eq!(explicit.len(), GridShape::ALL.len());
    }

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
