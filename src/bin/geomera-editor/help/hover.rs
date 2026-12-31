use super::{Builtin, Declaration, Topic};
use eframe::egui::{self, Rect, Response};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::{
    EditorState,
    assist::{AssistProvider, Hover, Reply, Request},
    buffer::{Pos, Span, byte_at},
};
use geomera::{ConstraintKind, SourceKeywordHelp, SourceMap};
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
    let keyword = keyword_at(line, byte);
    if let Some(declaration) = keyword.as_ref().and_then(|help| declaration_at(line, help)) {
        return Some(HelpAt::Card(Topic::Declaration(declaration)));
    }
    if let Some(builtin) = Builtin::at(line, byte) {
        return Some(HelpAt::Card(Topic::Builtin(builtin)));
    }
    if keyword.as_ref().is_some_and(|help| {
        &line[help.bytes.clone()] == "center" && line[..help.bytes.start].ends_with('.')
    }) {
        return Some(HelpAt::Card(Topic::Center));
    }
    let code = line.split('#').next()?.trim_end();
    let start = code.len() - code.trim_start().len();
    if (start..=code.len()).contains(&byte)
        && let Some(constraint) = map.and_then(|map| map.constraint_at(row, byte..byte))
        && !keyword
            .as_ref()
            .is_some_and(|help| operand_property(line, help, constraint.kind))
    {
        return Some(HelpAt::Card(Topic::from(constraint)));
    }
    keyword.map(HelpAt::Keyword)
}

fn declaration_at(line: &str, help: &SourceKeywordHelp) -> Option<Declaration> {
    if !matches!(line[..help.bytes.start].trim(), "" | "construction") {
        return None;
    }
    Declaration::from_keyword(&line[help.bytes.clone()])
}

fn operand_property(line: &str, help: &SourceKeywordHelp, kind: ConstraintKind) -> bool {
    let span = &help.bytes;
    if !line[..span.start].ends_with('.') {
        return false;
    }
    // A driving property keeps its constraint card. Other properties, such
    // as H.center in a midpoint row, describe an operand of the relation.
    let drives_constraint = line[span.end..].trim_start().starts_with(['=', '<', '>'])
        && matches!(
            (kind, &line[span.clone()]),
            (ConstraintKind::Coordinate, "x" | "y")
                | (
                    ConstraintKind::Radius,
                    "radius" | "major" | "minor" | "focal" | "transverse" | "conjugate"
                )
                | (ConstraintKind::Diameter, "diameter")
                | (ConstraintKind::Sweep, "sweep")
        );
    !drives_constraint
}

fn keyword_at(line: &str, byte: usize) -> Option<SourceKeywordHelp> {
    geomera::source_keyword_help(line, byte)
        .or_else(|| {
            // The dot belongs to the property for hover purposes.
            (line.as_bytes().get(byte) == Some(&b'.')).then_some(())?;
            let suffix = byte + 1;
            geomera::source_keyword_help(line, suffix).filter(|help| help.bytes.start == suffix)
        })
        .or_else(|| {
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

    #[test]
    fn center_help_covers_the_property_but_not_names_or_comments() {
        let row = "H.center = midpoint(A, C) # H.center";
        let property = row.find('.').unwrap();
        for byte in property..=property + ".center".len() {
            assert!(matches!(
                resolve(row, byte, 0, None),
                Some(HelpAt::Card(Topic::Center))
            ));
        }
        assert!(resolve(row, 0, 0, None).is_none());
        assert!(resolve(row, row.rfind("center").unwrap(), 0, None).is_none());
        assert!(!matches!(
            resolve("point center", 7, 0, None),
            Some(HelpAt::Card(Topic::Center))
        ));
        let operand = "distance A H.center = 10";
        assert!(matches!(
            resolve(operand, operand.find('.').unwrap(), 0, None),
            Some(HelpAt::Card(Topic::Center))
        ));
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
