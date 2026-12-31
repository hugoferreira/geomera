use crate::{builtin_help::Builtin, declaration_help::Declaration};
use eframe::egui::{self, Context, Id, Rect, Response};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::assist::{
    AssistProvider, CompletionItem, Hover, ItemKind, Reply, Request, Trigger,
};
use egui_pop_editors::buffer::{Pos, Span, byte_at};
use geomera::{
    ConstraintKind, ConstraintSource, GridShape, SourceMap, Units, source_keywords,
    source_properties,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const WORD_REACH: usize = 5000;
const WORD_LIMIT: usize = 50;

struct PendingHover {
    at: Pos,
    version: u64,
    reply: Reply<Option<Hover>>,
}

type HoverRequest = Arc<Mutex<Option<PendingHover>>>;

#[derive(Clone, Copy)]
struct IllustratedHover {
    help: IllustratedHelp,
    version: u64,
}

#[derive(Clone, Copy)]
enum IllustratedHelp {
    Declaration(Declaration),
    Builtin(Builtin),
    Constraint(Pos),
}

fn hover_id(editor: &str) -> Id {
    Id::unique(("geomera-source-hover", editor))
}

pub(super) struct KeywordHelp {
    ctx: Context,
}

impl KeywordHelp {
    pub fn new(ctx: &Context) -> Self {
        Self { ctx: ctx.clone() }
    }
}

impl AssistProvider for KeywordHelp {
    fn name(&self) -> String {
        "Geomera source assist".into()
    }

    fn complete_while_typing(&self) -> bool {
        false
    }

    fn hover(&mut self, request: &Request, reply: Reply<Option<Hover>>) {
        // CodeEditor owns pointer-to-source hit testing. Handle its hover request
        // after it draws, when we can consult this revision's source map.
        self.ctx.data_mut(|data| {
            data.insert_temp(
                hover_id(&request.editor),
                Some(Arc::new(Mutex::new(Some(PendingHover {
                    at: request.at,
                    version: request.version,
                    reply,
                })))),
            );
        });
    }
}

pub(super) fn show_source_hover(
    response: &Response,
    source: &egui_pop_editors::EditorState,
    map: Option<&SourceMap>,
) {
    let ctx = &response.ctx;
    let id = hover_id(&source.id());
    let anchor_id = id.with("illustrated-help");
    let pointer = response.hover_pos();
    let pending = ctx.data_mut(|data| data.remove_temp::<Option<HoverRequest>>(id).flatten());
    if let Some(request) = pending.and_then(|request| request.lock().unwrap().take()) {
        let mut anchor = None;
        let mut plain = None;
        if source.version() == request.version && pointer.is_some() {
            let at = request.at;
            let line = source.lines(at.line, at.line + 1);
            let hover = hover_at(&line, at);
            let byte = byte_at(&line, at.col);
            let illustrated = Declaration::at(&line, byte)
                .map(IllustratedHelp::Declaration)
                .or_else(|| Builtin::at(&line, byte).map(IllustratedHelp::Builtin))
                .or_else(|| {
                    let constraint = constraint_at(map?, &line, at)?;
                    (!hover
                        .as_ref()
                        .is_some_and(|help| operand_property_help(&line, help, constraint.kind)))
                    .then_some(IllustratedHelp::Constraint(at))
                });
            anchor = illustrated.map(|help| IllustratedHover {
                help,
                version: request.version,
            });
            plain = if anchor.is_none() { hover } else { None };
        }
        ctx.data_mut(|data| data.insert_temp(anchor_id, anchor));
        if plain.is_some() {
            // The standalone widget polls replies on the next frame.
            ctx.request_repaint();
        }
        request.reply.deliver(plain);
    }

    let Some(anchor) = ctx.data(|data| {
        data.get_temp::<Option<IllustratedHover>>(anchor_id)
            .flatten()
    }) else {
        return;
    };
    if anchor.version != source.version()
        || pointer.is_none()
        || ctx.input(|input| input.key_pressed(egui::Key::Escape))
    {
        ctx.data_mut(|data| data.remove::<Option<IllustratedHover>>(anchor_id));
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
        .width(super::constraint_help::width(ctx))
        .show(|ui| {
            let tokens = Tokens::of(ctx);
            match anchor.help {
                IllustratedHelp::Declaration(kind) => kind.show(ui, &tokens),
                IllustratedHelp::Builtin(kind) => kind.show(ui, &tokens),
                IllustratedHelp::Constraint(at) => {
                    let line = source.lines(at.line, at.line + 1);
                    if let Some(constraint) = map.and_then(|map| constraint_at(map, &line, at)) {
                        super::constraint_help::show(ui, &tokens, constraint);
                    }
                }
            }
        });
    }
}

fn operand_property_help(line: &str, help: &Hover, kind: ConstraintKind) -> bool {
    let Some(span) = help.span else { return false };
    let start = byte_at(line, span.start.col);
    let end = byte_at(line, span.end.col);
    if !line[..start].ends_with('.') {
        return false;
    }
    // Keep the constraint card on properties that the row directly drives.
    // Other properties, such as H.center in a midpoint row, name an operand.
    let drives_constraint = line[end..].trim_start().starts_with(['=', '<', '>'])
        && matches!(
            (kind, &line[start..end]),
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

fn constraint_at<'a>(map: &'a SourceMap, line: &str, at: Pos) -> Option<&'a ConstraintSource> {
    let byte = byte_at(line, at.col);
    let code = line.split('#').next()?.trim_end();
    if byte <= code.len() && byte >= code.len() - code.trim_start().len() {
        map.constraint_at(at.line, byte..byte)
    } else {
        None
    }
}

pub(super) fn completions(request: &Request) -> Vec<CompletionItem> {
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

    if before_word
        .trim_end()
        .strip_suffix('=')
        .is_some_and(|left| {
            let mut words = left.split_ascii_whitespace();
            let operation = match words.next() {
                Some("construction") => words.next(),
                operation => operation,
            };
            operation == Some("point") && words.next().is_some() && words.next().is_none()
        })
    {
        return language_items(["extended", "intersection"], prefix, ItemKind::Keyword);
    }

    let keywords = source_keywords().filter(|word| match *word {
        "param" | "reference" | "ellipse" | "parabola" | "hyperbola" | "spline" => {
            let indent = before_word.len() - before_word.trim_start().len();
            word.starts_with(prefix)
                && indent > 0
                && (before_word.trim().is_empty()
                    || matches!(*word, "ellipse" | "parabola" | "hyperbola" | "spline")
                        && before_word.trim() == "construction")
                && request.at.line > 0
                && at_sketch_body(request, indent)
        }
        "focus" => {
            let mut words = before_word.split_ascii_whitespace();
            let head = match words.next() {
                Some("construction") => words.next(),
                head => head,
            };
            head == Some("parabola")
                && words.next().is_some()
                && words.next() == Some("=")
                && words.next().is_some()
                && words.next().is_none()
        }
        "controls" | "degree" | "weights" | "knots" | "derivative" | "curvature" => {
            word.starts_with(prefix)
                && geomera::source_keyword_help(&format!("{before_word}{word}"), start).is_some()
        }
        "extended" | "intersection" => false,
        _ => true,
    });
    let mut items = language_items(keywords, prefix, ItemKind::Keyword);
    items.extend(document_words(request, prefix));
    items
}

fn at_sketch_body(request: &Request, indent: usize) -> bool {
    const SEARCH_BATCH: usize = 16;
    let mut saw_header = false;
    for start in (0..request.at.line).step_by(SEARCH_BATCH) {
        let end = (start + SEARCH_BATCH).min(request.at.line);
        let lines = request.state.lines(start, end);
        for line in lines.lines() {
            let code = line.trim_start();
            if code.is_empty() || code.starts_with('#') {
                continue;
            }
            if saw_header {
                return line.len() - code.len() == indent;
            }
            saw_header = true;
        }
    }
    saw_header
}

fn document_words(request: &Request, prefix: &str) -> Vec<CompletionItem> {
    let from = request.at.line.saturating_sub(WORD_REACH);
    let text = request.state.lines(from, request.at.line + WORD_REACH);
    // Keep borrowed matches only. Building an index of the whole document and
    // then throwing away nonmatching words is costly on each keystroke.
    let mut nearest = HashMap::<&str, usize>::new();
    let lower = prefix.to_lowercase();
    for (offset, line) in text.split('\n').enumerate() {
        let distance = (from + offset).abs_diff(request.at.line);
        for word in line.split(|ch| !word_char(ch)) {
            if word.len() < 3 || word == prefix || word.as_bytes()[0].is_ascii_digit() {
                continue;
            }
            let matches = if prefix.is_ascii() && word.is_ascii() {
                word.get(..prefix.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
            } else {
                word.chars().count() >= 3 && word.to_lowercase().starts_with(&lower)
            };
            if matches {
                let slot = nearest.entry(word).or_insert(distance);
                *slot = (*slot).min(distance);
            }
        }
    }
    let mut ranked: Vec<_> = nearest
        .into_iter()
        .map(|(word, distance)| (distance, word))
        .collect();
    if ranked.len() > WORD_LIMIT {
        ranked.select_nth_unstable(WORD_LIMIT);
        ranked.truncate(WORD_LIMIT);
    }
    ranked.sort_unstable();
    ranked
        .into_iter()
        .filter(|(_, word)| !source_keywords().any(|keyword| keyword == *word))
        .map(|(_, word)| CompletionItem::new(word))
        .collect()
}

fn word_start(text: &str) -> usize {
    text.trim_end_matches(word_char).len()
}

fn word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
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
        completions(&request)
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
            "sketch demo\n    line panel = A -- B\n    constrain\n        # parallel\n        pa",
            Trigger::Typing,
        );
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["parallel", "panel"]);
    }

    #[test]
    fn completes_parameter_declarations_at_sketch_body_indent() {
        let items = complete("sketch demo\n    para", Trigger::Typing);
        assert!(items.iter().any(|item| item.label == "param"));
        let items = complete("sketch demo\n    constrain\n        para", Trigger::Typing);
        assert!(items.iter().all(|item| item.label != "param"));
        let items = complete("sketch demo\n    param width = para", Trigger::Typing);
        assert!(items.iter().all(|item| item.label != "param"));
        let items = complete("sketch demo\npara", Trigger::Typing);
        assert!(items.iter().all(|item| item.label != "param"));
        let source = format!("sketch demo\n{}  point A\n  para", "# comment\n".repeat(20));
        let items = complete(&source, Trigger::Typing);
        assert!(items.iter().any(|item| item.label == "param"));
    }

    #[test]
    fn conic_declarations_are_suggested_only_in_the_sketch_body() {
        let at_body = complete("sketch demo\n    construction para", Trigger::Typing);
        assert!(at_body.iter().any(|item| item.label == "parabola"));
        let in_block = complete(
            "sketch demo\n    parabola Rim = V focus F from P to Q\n    constrain\n        para",
            Trigger::Typing,
        );
        assert!(in_block.iter().any(|item| item.label == "parallel"));
        assert!(!in_block.iter().any(|item| item.label == "parabola"));
    }

    #[test]
    fn completes_spline_modifiers_only_in_their_keyword_slots() {
        for (line, expected) in [
            ("spline Rim=con", "controls"),
            ("spline Rim=controls degree, B, C deg", "degree"),
            ("spline Rim=controls A, B, C degree 2 wei", "weights"),
            (
                "spline Rim=controls A, B, C degree 2 weights +1, knots, 1 kno",
                "knots",
            ),
            ("smooth First Next cur", "curvature"),
        ] {
            let items = complete(&format!("sketch demo\n    {line}"), Trigger::Typing);
            assert!(items.iter().any(|item| item.label == expected), "{items:?}");
        }
        let items = complete(
            "sketch demo\n    spline Rim=controls A, deg",
            Trigger::Typing,
        );
        assert!(items.iter().all(|item| item.label != "degree"));
    }

    #[test]
    fn completes_and_explains_intersection_in_a_point_declaration() {
        let items = complete("sketch demo\n    construction point P=int", Trigger::Typing);
        assert_eq!(
            items,
            [CompletionItem::new("intersection").kind(ItemKind::Keyword)]
        );
        let items = complete("sketch demo\n    point int", Trigger::Typing);
        assert!(items.iter().all(|item| item.label != "intersection"));
        let line = "    point P = intersection(Edge, Arc.support)";
        let start = line.find("intersection").unwrap();
        assert!(
            hover_at(line, Pos::new(0, start))
                .unwrap()
                .text
                .contains("both operands")
        );
    }

    #[test]
    fn document_completion_is_case_insensitive_and_ranks_nearest_unique_words() {
        let items = complete(
            "sketch demo\n    point BeamFar, BeamNear\n    point BeamNear, BeamA\n    BEA",
            Trigger::Typing,
        );
        let labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["BeamA", "BeamNear", "BeamFar"]);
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
