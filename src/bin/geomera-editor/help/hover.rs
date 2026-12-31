use super::{Builtin, Property, Topic};
use eframe::egui::{self, Rect, Response};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::{
    EditorState,
    assist::{AssistProvider, Hover, Reply, Request},
    buffer::{Pos, Span, byte_at},
};
use geomera::{SourceHighlight, SourceKeywordHelp, SourceMap};
use std::sync::mpsc::{self, Receiver, Sender};

struct PendingHover {
    at: Pos,
    version: u64,
    reply: Reply<Option<Hover>>,
}

struct Provider(Sender<PendingHover>);

impl AssistProvider for Provider {
    fn name(&self) -> String {
        "Geomera source assist".into()
    }

    fn complete_while_typing(&self) -> bool {
        false
    }

    fn hover(&mut self, request: &Request, reply: Reply<Option<Hover>>) {
        // The editor hit-tests the text. The workspace resolves the request
        // after the editor has drawn, using the current revision's source map.
        if let Err(mpsc::SendError(request)) = self.0.send(PendingHover {
            at: request.at,
            version: request.version,
            reply,
        }) {
            request.reply.deliver(None);
        }
    }
}

struct ActiveHover {
    topic: Topic,
    version: u64,
}

enum HelpAt {
    Card(Topic),
    Keyword(SourceKeywordHelp),
}

/// One hover controller per source buffer. The provider only sends requests;
/// the UI thread owns the active card and all drawing.
pub(crate) struct SourceHover {
    requests: Receiver<PendingHover>,
    active: Option<ActiveHover>,
}

impl SourceHover {
    pub(crate) fn attach(source: EditorState) -> (EditorState, Self) {
        let (sender, requests) = mpsc::channel();
        let source = source.assist(Box::new(Provider(sender)));
        (
            source,
            Self {
                requests,
                active: None,
            },
        )
    }

    pub(crate) fn clear(&mut self) {
        self.active = None;
    }

    pub(crate) fn show(
        &mut self,
        response: &Response,
        source: &EditorState,
        map: Option<&SourceMap>,
    ) {
        let ctx = &response.ctx;
        let pointer = response.hover_pos();
        let version = source.version();

        if let Some(request) = self.requests.try_iter().last() {
            self.active = None;
            let mut plain = None;
            if pointer.is_some() && request.version == version && !request.reply.is_cancelled() {
                let at = request.at;
                let line = source.lines(at.line, at.line + 1);
                let byte = byte_at(&line, at.col);
                match resolve(&line, byte, at.line, map) {
                    Some(HelpAt::Card(topic)) => self.active = Some(ActiveHover { topic, version }),
                    Some(HelpAt::Keyword(help)) => plain = Some(plain_hover(&line, at.line, help)),
                    None => {}
                }
            }
            if plain.is_some() {
                // Standalone CodeEditor polls replies on its next frame.
                ctx.request_repaint();
            }
            request.reply.deliver(plain);
        }

        let Some(active) = &self.active else { return };
        if active.version != version
            || pointer.is_none()
            || ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
            self.clear();
            return;
        }
        if ctx.input(|input| {
            input.is_scrolling()
                || input.pointer.any_down()
                || input.pointer.time_since_last_movement() <= 0.5
        }) {
            return;
        }

        if let Some(pointer) = pointer {
            egui::Tooltip::always_open(
                ctx.clone(),
                response.layer_id,
                response.id,
                Rect::from_center_size(pointer, egui::vec2(10.0, 18.0)),
            )
            .width(super::width(ctx))
            .show(|ui| active.topic.show(ui, &Tokens::of(ctx)));
        }
    }
}

fn resolve(line: &str, byte: usize, row: usize, map: Option<&SourceMap>) -> Option<HelpAt> {
    if let Some(highlight) = highlight_at(line, byte) {
        if let SourceHighlight::DeclarationKeyword(_, kind) = highlight {
            return Some(HelpAt::Card(Topic::Declaration(kind)));
        }
        if let Some(builtin) = Builtin::from_highlight(line, &highlight) {
            return Some(HelpAt::Card(Topic::Builtin(builtin)));
        }
        if let Some(property) = highlight.property().and_then(Property::for_kind) {
            return Some(HelpAt::Card(Topic::Property(property)));
        }
    }
    let code = line.split('#').next()?.trim_end();
    let start = code.len() - code.trim_start().len();
    if (start..=code.len()).contains(&byte)
        && let Some(constraint) = map.and_then(|map| map.constraint_at(row, byte..byte))
    {
        return Some(HelpAt::Card(Topic::from(constraint)));
    }
    keyword_at(line, byte).map(HelpAt::Keyword)
}

fn highlight_at(line: &str, byte: usize) -> Option<SourceHighlight> {
    let mut preceding_property = None;
    for highlight in geomera::source_highlights(line) {
        let span = highlight.bytes();
        if (span.contains(&byte) || span.end == byte)
            && matches!(
                highlight,
                SourceHighlight::DeclarationKeyword(_, _)
                    | SourceHighlight::XAxis(_)
                    | SourceHighlight::YAxis(_)
                    | SourceHighlight::Origin(_)
            )
        {
            return Some(highlight);
        }
        if highlight.property().is_some() {
            // Include the dot, and let the next property own its own dot in H.center.x.
            if (span.start.saturating_sub(1)..span.end).contains(&byte) {
                return Some(highlight);
            }
            if span.end == byte {
                preceding_property = Some(highlight);
            }
        }
    }
    preceding_property
}

fn keyword_at(line: &str, byte: usize) -> Option<SourceKeywordHelp> {
    geomera::source_keyword_help(line, byte).or_else(|| {
        // The widget reports a caret column, which can round to the end of a word.
        geomera::source_keyword_help(line, byte.checked_sub(1)?)
            .filter(|help| help.bytes.end == byte)
    })
}

fn plain_hover(line: &str, row: usize, help: SourceKeywordHelp) -> Hover {
    let position = |byte| Pos::new(row, line[..byte].chars().count());
    Hover {
        text: help.description.into(),
        code: Some(help.example.into()),
        span: Some(Span::new(
            position(help.bytes.start),
            position(help.bytes.end),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::help::Declaration;

    #[test]
    fn property_hover_covers_the_dot_and_suffix() {
        for suffix in geomera::source_properties() {
            let code = format!("H.{suffix} = 5");
            let row = format!("{code} # H.{suffix}");
            let title = format!(".{suffix}");
            for byte in 1..=1 + title.len() {
                assert!(
                    matches!(
                        resolve(&row, byte, 0, None),
                        Some(HelpAt::Card(Topic::Property(property))) if property.title == title
                    ),
                    "{row} at {byte}"
                );
            }
            assert!(resolve(&row, 0, 0, None).is_none());
            assert!(resolve(&row, row.rfind(suffix).unwrap(), 0, None).is_none());
        }
        assert!(resolve("point center", 7, 0, None).is_none());
    }

    #[test]
    fn chained_properties_get_separate_hover_cards() {
        let line = "H.center.x = 5";
        for (byte, title) in [(1, ".center"), (6, ".center"), (8, ".x"), (9, ".x")] {
            assert!(matches!(
                resolve(line, byte, 0, None),
                Some(HelpAt::Card(Topic::Property(property))) if property.title == title
            ));
        }
    }

    #[test]
    fn intersection_has_its_own_keyword_help() {
        let line = "    point P = intersection(Edge, Arc.support)";
        let start = line.find("intersection").unwrap();
        let help = keyword_at(line, start).unwrap();
        assert!(help.description.contains("both operands"));
    }
    #[test]
    fn hover_resolves_the_editor_caret_on_either_edge_of_a_keyword() {
        let line = "    tangent Wall Hole left at P # λ left";
        let start = line.find("left").unwrap();
        let end = start + "left".len();
        for col in [start, start + 1, end] {
            let hover = plain_hover(line, 8, keyword_at(line, byte_at(line, col)).unwrap());
            assert_eq!(
                hover.span,
                Some(Span::new(Pos::new(8, start), Pos::new(8, end)))
            );
            assert!(hover.text.contains("left side"));
        }
        let comment_col = line[..line.rfind("left").unwrap()].chars().count();
        assert!(keyword_at(line, byte_at(line, comment_col)).is_none());
        assert!(keyword_at("    circle tangent", 13).is_none());
    }
    #[test]
    fn declaration_hover_targets_the_keyword_and_works_during_edits() {
        for (source, word, expected) in [
            ("    point", "point", Some(Declaration::Point)),
            ("    line Edge = A -- B", "line", Some(Declaration::Line)),
            (
                "    construction arc Cap = A -- B",
                "arc",
                Some(Declaration::Arc),
            ),
            ("    circle H", "circle", Some(Declaration::Circle)),
            (
                "    ellipse Bore = O axes A B",
                "ellipse",
                Some(Declaration::Ellipse),
            ),
            (
                "    parabola Rim = V focus F from P to Q",
                "parabola",
                Some(Declaration::Parabola),
            ),
            (
                "    hyperbola Rim = O axes A B from P to Q",
                "hyperbola",
                Some(Declaration::Hyperbola),
            ),
            ("    spline", "spline", Some(Declaration::Spline)),
            ("    # line Edge = A -- B", "line", None),
            ("    line = origin", "line", None),
            ("    line Edge = A -- B", "Edge", None),
            ("    arc Cap = A -- B around O", "around", None),
        ] {
            let start = source.find(word).unwrap();
            for byte in [start + 1, start + word.len()] {
                let declaration = match resolve(source, byte, 0, None) {
                    Some(HelpAt::Card(Topic::Declaration(kind))) => Some(kind),
                    _ => None,
                };
                assert_eq!(declaration, expected, "{source}");
            }
        }
    }
}
