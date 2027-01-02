use super::{
    help::{self, Declaration},
    icons::Icon,
    keyword_completion,
    source_editor::CompletionSession,
};
use eframe::egui::{self, Key, Modifiers, Rect, Ui, Vec2};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::{
    EditorState, Signal,
    assist::{CompletionItem, ItemKind, Request, Trigger, prefix_at},
    buffer::{Change, Pos, Span, byte_at},
    history::EditKind,
    model::Why,
    selection::Selection,
};
use geomera::{
    CompletionQuery, ConstraintKind, OperandSuggestionKind, PointCompletionContext,
    PointSuggestionKind, SourceCompletion,
};

const PAGE_ROWS: usize = 8;
const ROW_HEIGHT: f32 = 20.0;
const ICON_SIZE: f32 = 16.0;
const INSET: i8 = 4;
const CARET_GAP: f32 = 3.0;

#[derive(Clone)]
struct Menu {
    at: Pos,
    version: u64,
    items: Vec<Row>,
    context: Option<MenuContext>,
    selected: usize,
    reveal: bool,
    rect: Rect,
    anchor: Option<Rect>,
    scroll_offset: f32,
    visible_rows: usize,
}

#[derive(Clone, Copy)]
enum MenuContext {
    Point(PointCompletionContext),
    Operand(ConstraintKind),
    Declaration(&'static str, &'static [usize]),
}

#[derive(Clone)]
struct Row {
    item: CompletionItem,
    operand: Option<OperandSuggestionKind>,
}

impl From<CompletionItem> for Row {
    fn from(item: CompletionItem) -> Self {
        Self {
            item,
            operand: None,
        }
    }
}

impl Menu {
    fn new(
        source: &EditorState,
        session: &mut CompletionSession,
        trigger: Trigger,
    ) -> Option<Self> {
        let at = source.selection().head;
        if source.selection() != Selection::caret(at) {
            return None;
        }
        let version = source.version();
        let line = source.lines(at.line, at.line + 1);
        let byte = byte_at(&line, at.col);
        let completion = CompletionQuery::at(&line, byte)
            .and_then(|query| session.complete(source, version, at.line, query));
        let (items, context) = match completion {
            Some(SourceCompletion::Declaration(declaration)) => {
                let context =
                    MenuContext::Declaration(declaration.syntax, declaration.active_operands);
                (
                    operand_items(
                        &line,
                        at.line,
                        byte,
                        declaration.replace,
                        declaration.items,
                        true,
                    ),
                    Some(context),
                )
            }
            Some(SourceCompletion::Point(point)) => {
                let items = point_items(
                    &line,
                    at.line,
                    byte,
                    point.replace,
                    point.context,
                    point.items,
                );
                (
                    items.into_iter().map(Row::from).collect(),
                    Some(MenuContext::Point(point.context)),
                )
            }
            Some(SourceCompletion::Constraint(operand)) => {
                let context = MenuContext::Operand(operand.constraint);
                (
                    operand_items(&line, at.line, byte, operand.replace, operand.items, false),
                    Some(context),
                )
            }
            None => {
                if matches!(trigger, Trigger::Character('=' | '(' | ',' | ' ' | '-')) {
                    return None;
                }
                (
                    keyword_completion::completions(&Request {
                        id: Default::default(),
                        editor: source.id(),
                        version,
                        state: source.clone(),
                        at,
                        trigger,
                    })
                    .into_iter()
                    .map(Row::from)
                    .collect(),
                    None,
                )
            }
        };
        (!items.is_empty()).then_some(Self {
            at,
            version,
            items,
            context,
            selected: 0,
            reveal: true,
            rect: Rect::NOTHING,
            anchor: None,
            scroll_offset: 0.0,
            visible_rows: 0,
        })
    }

    fn matches(&self, source: &EditorState) -> bool {
        self.version == source.version() && source.selection() == Selection::caret(self.at)
    }
}

pub(super) fn show(
    ui: &mut Ui,
    source: &EditorState,
    session: &mut CompletionSession,
    editing: bool,
    draw_editor: impl FnOnce(&mut Ui) -> egui_pop_editors::EditorOutput,
) -> egui_pop_editors::EditorOutput {
    let id = egui::Id::unique(("geomera-completion", source.id()));
    let ctx = ui.ctx().clone();
    let mut menu = ctx.data_mut(|data| data.remove_temp::<Option<Menu>>(id).flatten());
    if !editing
        || menu.as_ref().is_some_and(|menu| {
            !menu.matches(source)
                || ctx.input(|input| {
                    input.pointer.any_pressed()
                        && input
                            .pointer
                            .interact_pos()
                            .is_some_and(|p| !menu.rect.contains(p))
                })
        })
    {
        menu = None;
    }
    let source_focused =
        ctx.data(|data| data.get_temp::<bool>(id.with("focused")).unwrap_or(false));
    let explicit = editing
        && source_focused
        && ctx.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Space));
    let typed = editing
        .then(|| {
            ctx.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Text(text)
                        if let Some(ch @ ('.' | '=' | '(' | ',' | ' ' | '-')) =
                            text.chars().last() =>
                    {
                        Some(Trigger::Character(ch))
                    }
                    egui::Event::Text(text)
                        if text
                            .chars()
                            .last()
                            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_') =>
                    {
                        Some(Trigger::Typing)
                    }
                    egui::Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        ..
                    } if menu.is_some() => Some(Trigger::Typing),
                    _ => None,
                })
            })
        })
        .flatten();
    let mut accepted = None;
    if let Some(open) = &mut menu {
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) {
            menu = None;
        } else if pressed(Key::Enter) || pressed(Key::Tab) {
            accepted = accept(source, open, open.selected);
            menu = None;
        } else {
            let previous = open.selected;
            if pressed(Key::ArrowUp) {
                open.selected = open.selected.saturating_sub(1);
            } else if pressed(Key::ArrowDown) {
                open.selected = (open.selected + 1).min(open.items.len() - 1);
            } else if pressed(Key::PageUp) {
                open.selected = open.selected.saturating_sub(open.visible_rows);
            } else if pressed(Key::PageDown) {
                open.selected = (open.selected + open.visible_rows).min(open.items.len() - 1);
            }
            open.reveal |= previous != open.selected;
        }
    }
    let mut output = draw_editor(ui);
    let focused = output.response.has_focus();
    ctx.data_mut(|data| data.insert_temp(id.with("focused"), focused));
    if focused
        && let Some(trigger) = explicit.then_some(Trigger::Explicit).or(typed)
        && (explicit
            || output
                .signals
                .iter()
                .any(|signal| matches!(signal, Signal::Changed { .. })))
    {
        menu = Menu::new(source, session, trigger);
    }
    let caret = ctx.output(|output| output.ime.map(|ime| ime.cursor_rect));
    if menu.as_ref().is_some_and(|menu| !menu.matches(source)) {
        menu = None;
    }
    if let Some(open) = &mut menu {
        let mouse_in_popup = ctx
            .pointer_hover_pos()
            .is_some_and(|position| open.rect.contains(position));
        open.anchor = caret.or_else(|| {
            (!focused && mouse_in_popup)
                .then_some(open.anchor)
                .flatten()
        });
        if let Some(anchor) = open.anchor {
            if let Some(index) = draw_popup(ui, id, anchor, open) {
                accepted = accept(source, open, index);
                menu = None;
            } else if open.visible_rows == 0 {
                menu = None;
            }
        } else {
            menu = None;
        }
    }
    if let Some((signal, follow)) = accepted {
        output.signals.push(signal);
        if follow {
            menu = Menu::new(source, session, Trigger::Character('('));
        }
        ctx.request_repaint();
    }
    ctx.data_mut(|data| data.insert_temp(id, menu));
    output
}

fn point_items(
    line: &str,
    row: usize,
    byte: usize,
    replace: std::ops::Range<usize>,
    context: PointCompletionContext,
    suggestions: Vec<(String, PointSuggestionKind)>,
) -> Vec<CompletionItem> {
    use PointCompletionContext as Context;
    use PointSuggestionKind as Kind;

    let suffix = line[replace.end..].trim_start();
    let span = Span::new(
        Pos::new(row, line[..replace.start].chars().count()),
        Pos::new(row, line[..replace.end].chars().count()),
    );
    suggestions
        .into_iter()
        .filter_map(|(name, kind)| {
            let (item_kind, label) = match kind {
                Kind::Midpoint => (ItemKind::Function, format!("{name}(…)")),
                Kind::Point => (ItemKind::Variable, name.clone()),
                Kind::Property => (ItemKind::Field, name.clone()),
                Kind::Arc => (ItemKind::Type, name.clone()),
                Kind::Origin => (ItemKind::Module, name.clone()),
                Kind::Coordinates => (ItemKind::Snippet, name.clone()),
            };
            let mut insert = match (kind, context) {
                (Kind::Midpoint, _) if !suffix.starts_with('(') => {
                    format!("{name}(")
                }
                (Kind::Coordinates, _) => "(0, 0)".into(),
                (Kind::Arc, Context::MidpointFirst { .. }) | (_, Context::MidpointSecond)
                    if !suffix.starts_with(')') =>
                {
                    format!("{name})")
                }
                (_, Context::MidpointFirst { .. })
                    if !matches!(kind, Kind::Arc) && !suffix.starts_with(',') =>
                {
                    format!("{name}, ")
                }
                _ => name,
            };
            if insert == line[replace.clone()] && byte == replace.end {
                return None;
            }
            if line[..replace.start].ends_with(['=', ',']) {
                insert.insert(0, ' ');
            }
            let mut item = CompletionItem::new(label).kind(item_kind).insert(insert);
            item.replace = Some(span);
            Some(item)
        })
        .collect()
}

fn operand_items(
    line: &str,
    row: usize,
    byte: usize,
    range: std::ops::Range<usize>,
    items: Vec<(String, OperandSuggestionKind)>,
    declaration: bool,
) -> Vec<Row> {
    let span = Span::new(
        Pos::new(row, line[..range.start].chars().count()),
        Pos::new(row, line[..range.end].chars().count()),
    );
    items
        .into_iter()
        .filter_map(|(name, kind)| {
            if byte == range.end && name == line[range.clone()] {
                return None;
            }
            let mut item = CompletionItem::new(name);
            if declaration {
                let mut insertion = item.label.clone();
                let before = &line[..range.start];
                if before.ends_with(['=', ',', '-'])
                    || (insertion.starts_with('-') && !before.ends_with(char::is_whitespace))
                    || (range.is_empty() && before.ends_with(char::is_alphanumeric))
                {
                    insertion.insert(0, ' ');
                }
                let suffix = line[range.end..].trim_start();
                if kind == OperandSuggestionKind::Keyword
                    && (suffix.is_empty() || suffix.starts_with('#'))
                {
                    if matches!(
                        item.label.as_str(),
                        "intersection" | "extended" | "midpoint"
                    ) {
                        insertion.push('(');
                    } else {
                        insertion.push(' ');
                    }
                }
                item = item.insert(insertion);
            }
            item.replace = Some(span);
            Some(Row {
                item,
                operand: Some(kind),
            })
        })
        .collect()
}

fn accept(source: &EditorState, menu: &Menu, index: usize) -> Option<(Signal, bool)> {
    let item = &menu.items[index].item;
    let span = item.replace.unwrap_or_else(|| prefix_at(source, menu.at).0);
    let text = item.text();
    let after = Selection::caret(Pos::new(
        span.start.line,
        span.start.col + text.chars().count(),
    ));
    let version = source
        .edit(
            None,
            vec![Change::new(span.start, span.end, text)],
            Why::Edit(EditKind::Completion),
            Some(after),
            "completion",
        )
        .ok()?;
    source.request_focus();
    let follow = match menu.context {
        Some(MenuContext::Point(_)) => text.ends_with('(') || text.ends_with(", "),
        Some(MenuContext::Operand(_)) => text.ends_with('('),
        Some(MenuContext::Declaration(..)) => text.ends_with(['(', ' ']),
        _ => false,
    };
    Some((
        Signal::Changed {
            version,
            kind: "completion".into(),
        },
        follow,
    ))
}

fn draw_popup(ui: &Ui, id: egui::Id, caret: Rect, menu: &mut Menu) -> Option<usize> {
    let screen = ui.ctx().content_rect();
    let frame = egui::Frame::popup(ui.style()).inner_margin(INSET);
    let chrome = frame.total_margin().sum();
    let tokens = Tokens::of(ui.ctx());
    let gutter = (screen.width() * 0.25).min(6.0);
    let width = 295.0_f32.min(screen.width() - 2.0 * gutter);
    if width <= chrome.x {
        menu.rect = Rect::NOTHING;
        menu.visible_rows = 0;
        return None;
    }
    let syntax_frame = help::inset(&tokens).inner_margin(4.0);
    let syntax_chrome = syntax_frame.total_margin().sum();
    let mut syntax = menu.context.and_then(|context| {
        use PointCompletionContext::*;
        let pair = "midpoint(<point-ref>, <point-ref>)";
        let (source, active): (_, &[usize]) = match context {
            MenuContext::Point(Placement) => return None,
            MenuContext::Point(MidpointFirst { allows_arc: true }) => (
                "midpoint(<point-ref>, <point-ref>)\nmidpoint(<arc>)",
                &[0, 2],
            ),
            MenuContext::Point(MidpointFirst { allows_arc: false }) => (pair, &[0]),
            MenuContext::Point(MidpointSecond) => (pair, &[1]),
            MenuContext::Operand(kind) => (help::operand_syntax(kind), &[]),
            MenuContext::Declaration(syntax, active) => (syntax, active),
        };
        let mut job = help::syntax_layout(ui, &tokens, source, active);
        job.wrap.max_width = (width - chrome.x - syntax_chrome.x).max(1.0);
        Some(ui.fonts_mut(|fonts| fonts.layout_job(job)))
    });
    let syntax_gap = 3.0;
    let mut footer_height = syntax
        .as_ref()
        .map_or(0.0, |galley| galley.size().y + syntax_chrome.y + syntax_gap);
    let desired_rows = menu.items.len().min(PAGE_ROWS);
    let desired_height = ROW_HEIGHT * desired_rows as f32 + chrome.y + footer_height;
    let below = screen.bottom() - caret.bottom() - CARET_GAP - gutter;
    let above = caret.top() - screen.top() - CARET_GAP - gutter;
    let opens_above = below < desired_height && above > below;
    let room = if opens_above { above } else { below };
    if room < ROW_HEIGHT + chrome.y + footer_height {
        syntax = None;
        footer_height = 0.0;
    }
    let visible_rows =
        (((room - chrome.y - footer_height) / ROW_HEIGHT).floor() as usize).min(desired_rows);
    menu.visible_rows = visible_rows;
    if visible_rows == 0 {
        menu.rect = Rect::NOTHING;
        menu.visible_rows = 0;
        return None;
    }
    let content_height = visible_rows as f32 * ROW_HEIGHT;
    let height = content_height + chrome.y + footer_height;
    let x = caret.left().clamp(
        screen.left() + gutter,
        (screen.right() - width - gutter).max(screen.left() + gutter),
    );
    let y = if opens_above {
        caret.top() - CARET_GAP - height
    } else {
        caret.bottom() + CARET_GAP
    };
    let scroll_bar = if visible_rows < menu.items.len() {
        egui::scroll_area::ScrollBarVisibility::AlwaysVisible
    } else {
        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
    };
    let mut clicked = None;
    let popup = egui::Area::new(id.with("popup"))
        .order(egui::Order::Foreground)
        .default_size(Vec2::new(width, height))
        // Placement already accounts for this frame's size. The area otherwise
        // clamps against its previous size when the list or viewport changes.
        .constrain(false)
        .fixed_pos(egui::pos2(x, y))
        .show(ui.ctx(), |ui| {
            frame.show(ui, |ui| {
                ui.set_width(width - chrome.x);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("suggestions")
                    .auto_shrink(false)
                    .min_scrolled_height(0.0)
                    .max_height(content_height)
                    .scroll_bar_visibility(scroll_bar);
                if menu.reveal {
                    let selected_top = menu.selected as f32 * ROW_HEIGHT;
                    let mut offset = menu.scroll_offset;
                    if selected_top < offset {
                        offset = selected_top;
                    } else if selected_top + ROW_HEIGHT > offset + content_height {
                        offset = selected_top + ROW_HEIGHT - content_height;
                    }
                    scroll = scroll
                        .vertical_scroll_offset(offset)
                        .scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR);
                }
                let scrolled = scroll.show_rows(ui, ROW_HEIGHT, menu.items.len(), |ui, rows| {
                    for index in rows {
                        if suggestion_row(ui, &tokens, &menu.items[index], index == menu.selected) {
                            clicked = Some(index);
                        }
                    }
                });
                menu.scroll_offset = scrolled.state.clamped_offset().y;
                if let Some(galley) = syntax {
                    ui.add_space(syntax_gap);
                    syntax_frame.show(ui, |ui| {
                        ui.set_min_width(width - chrome.x - syntax_chrome.x);
                        ui.add(egui::Label::new(galley).selectable(false));
                    });
                }
            });
        });
    menu.rect = popup.response.rect;
    menu.reveal = false;
    clicked
}

fn operand_appearance(operand: OperandSuggestionKind) -> (&'static str, Option<Icon>) {
    use OperandSuggestionKind as Kind;
    let declaration =
        |kind: Declaration| (help::declaration_label(kind), Some(Icon::Declaration(kind)));
    match operand {
        Kind::Line => declaration(Declaration::Line),
        Kind::Circle => declaration(Declaration::Circle),
        Kind::Arc => declaration(Declaration::Arc),
        Kind::Ellipse => declaration(Declaration::Ellipse),
        Kind::Parabola => declaration(Declaration::Parabola),
        Kind::Hyperbola => declaration(Declaration::Hyperbola),
        Kind::Spline => declaration(Declaration::Spline),
        Kind::Axis => ("Sketch axis", Some(Icon::Origin)),
        Kind::Point => ("Point", Some(Icon::Point)),
        Kind::PointProperty => ("Property", Some(Icon::PointProperty)),
        Kind::Support => ("Supporting path", Some(Icon::PointProperty)),
        Kind::Origin => ("Built-in", Some(Icon::Origin)),
        Kind::Parameter => ("Parameter", None),
        Kind::Number => ("Value", None),
        Kind::FixedPose => (
            "Coordinates",
            Some(Icon::Constraint(ConstraintKind::Coordinate)),
        ),
        Kind::Keyword => ("Keyword", None),
    }
}

fn suggestion_row(ui: &mut Ui, tokens: &Tokens, row: &Row, selected: bool) -> bool {
    let item = &row.item;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_HEIGHT),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &item.label)
    });
    if !ui.is_visible() || !ui.clip_rect().intersect(rect).is_positive() {
        return false;
    }
    let painter = ui.painter().with_clip_rect(rect);
    if selected {
        painter.rect_filled(rect, 0.0, tokens.selection);
    } else if response.hovered() || response.has_focus() {
        painter.vline(
            rect.left(),
            rect.y_range(),
            egui::Stroke::new(1.0, tokens.text.muted),
        );
    }
    let (kind, icon) = match item.kind {
        ItemKind::Function => ("Relation", Some(Icon::Constraint(ConstraintKind::Midpoint))),
        ItemKind::Variable => ("Point", Some(Icon::Point)),
        ItemKind::Field => ("Property", Some(Icon::PointProperty)),
        ItemKind::Type => (
            "Arc · single argument",
            Some(Icon::Declaration(Declaration::Arc)),
        ),
        ItemKind::Module => ("Built-in", Some(Icon::Origin)),
        ItemKind::Snippet => (
            "Coordinates",
            Some(Icon::Constraint(ConstraintKind::Coordinate)),
        ),
        ItemKind::Keyword => ("Keyword", None),
        ItemKind::Constant => ("Unit", None),
        _ => ("Sketch word", None),
    };
    let (kind, icon) = row.operand.map_or((kind, icon), operand_appearance);
    let inset = rect.shrink2(Vec2::new(8.0, 0.0));
    let mut label_left = inset.left();
    if let Some(icon) = icon {
        icon.paint(
            &painter,
            Rect::from_min_size(
                egui::pos2(label_left, inset.center().y - ICON_SIZE / 2.0),
                Vec2::splat(ICON_SIZE),
            ),
            if selected {
                tokens.accent.default
            } else {
                tokens.text.muted
            },
        );
        label_left += ICON_SIZE + 6.0;
    }
    let mut label_width = inset.right() - label_left;
    let kind = painter.layout_no_wrap(
        kind.into(),
        egui::TextStyle::Small.resolve(ui.style()),
        ui.visuals().weak_text_color(),
    );
    let kind_size = kind.size();
    if label_width >= kind_size.x + 80.0 {
        painter.galley(
            egui::pos2(
                inset.right() - kind_size.x,
                inset.center().y - kind_size.y / 2.0,
            ),
            kind,
            ui.visuals().weak_text_color(),
        );
        label_width -= kind_size.x + 8.0;
    }
    let label = egui::WidgetText::from(item.label.as_str()).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        label_width.max(0.0),
        egui::TextStyle::Monospace,
    );
    painter.galley(
        egui::pos2(label_left, inset.center().y - label.size().y / 2.0),
        label,
        ui.visuals().text_color(),
    );
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_geometry_declarations_completes_distinct_points() {
        const SOURCE: &str = "sketch demo\n    point A, B, O\n    circle Hole\n";
        for (prefix, input, expected, text) in [
            ("line AB ", "=", &["A", "B", "O"][..], "line AB = A"),
            ("line AB = A -", "-", &["B", "O"], "line AB = A -- B"),
            (
                "arc Cap = A -- B around",
                " ",
                &["O"],
                "arc Cap = A -- B around O",
            ),
            (
                "arc Cap = A -- B aroun",
                "d",
                &["O"],
                "arc Cap = A -- B around O",
            ),
        ] {
            let ctx = egui::Context::default();
            let row = format!("    {prefix}");
            let (source, _hover, mut completion) =
                crate::source_editor::document(&format!("{SOURCE}{row}"));
            source.set_selection(Selection::caret(Pos::new(3, row.len())));
            source.request_focus();
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        crate::source_editor::show(ui, &source, &mut completion, true);
                    },
                );
                output.textures_delta.clear();
            };
            frame(vec![]);
            frame(vec![egui::Event::Text(input.into())]);
            let id = egui::Id::unique(("geomera-completion", source.id()));
            let menu = ctx
                .data(|data| data.get_temp::<Option<Menu>>(id))
                .flatten()
                .unwrap();
            let labels: Vec<_> = menu
                .items
                .iter()
                .map(|row| row.item.label.as_str())
                .collect();
            assert_eq!(labels, expected);
            assert!(matches!(menu.context, Some(MenuContext::Declaration(..))));
            frame(vec![egui::Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            assert!(source.text().ends_with(text), "{}", source.text());
        }
    }

    #[test]
    fn typing_constraint_operands_uses_the_grammar_and_replaces_dotted_prefixes() {
        const SOURCE: &str =
            "sketch demo\n    point A, B\n    line Edge = A -- B\n    circle Hole\n    constrain\n";
        for (prefix, input, found, excluded, accepted) in [
            ("parallel", " ", "Edge", "Hole", "parallel Edge"),
            ("tangent Edge", " ", "Hole", "Edge", "tangent Edge Hole"),
            (
                "tangent Edge Hole",
                " ",
                "at",
                "Edge",
                "tangent Edge Hole at",
            ),
            ("on A", " ", "X", "B", "on A Edge"),
            (
                "on A Edge",
                ".",
                "Edge.support",
                "Edge.start",
                "on A Edge.support",
            ),
        ] {
            let ctx = egui::Context::default();
            let row = format!("        {prefix}");
            let (source, _hover, mut completion) =
                crate::source_editor::document(&format!("{SOURCE}{row}"));
            source.set_selection(Selection::caret(Pos::new(5, row.len())));
            source.request_focus();
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        crate::source_editor::show(ui, &source, &mut completion, true);
                    },
                );
                output.textures_delta.clear();
            };
            frame(vec![]);
            frame(vec![egui::Event::Text(input.into())]);
            let id = egui::Id::unique(("geomera-completion", source.id()));
            let menu = ctx
                .data(|data| data.get_temp::<Option<Menu>>(id))
                .flatten()
                .unwrap();
            assert!(menu.items.iter().any(|row| row.item.label == found));
            assert!(!menu.items.iter().any(|row| row.item.label == excluded));
            frame(vec![egui::Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            assert!(source.text().ends_with(accepted), "{}", source.text());
        }
    }

    #[test]
    fn editor_chains_midpoint_completions_and_paints_the_current_signature() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Dark);
        egui_pop_core::theme::install(&ctx, &egui_pop_core::theme::ThemeSpec::new("one-dark-pro"));
        let text = "sketch demo\n    point A, C, O\n    arc Cap = A -- C around O\n    circle H\n    constrain\n        H.center ";
        let (source, _hover, mut completion) = crate::source_editor::document(text);
        source.set_selection(Selection::caret(Pos::new(5, 17)));
        source.request_focus();
        let time = std::cell::Cell::new(0.0);
        let mut frame = |events| {
            time.set(time.get() + 0.2);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    time: Some(time.get()),
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(600.0, 430.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    crate::source_editor::show(ui, &source, &mut completion, true);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        let key = |frame: &mut dyn FnMut(Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape>,
                   key| {
            frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        };
        let painted = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label))
        };
        frame(vec![]);
        frame(vec![egui::Event::Text("=".into())]);
        let shapes = frame(vec![]);
        assert!(painted(&shapes, "midpoint(…)"));
        assert!(shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(rect) if rect.fill == Tokens::of(&ctx).selection
                && (rect.rect.height() - ROW_HEIGHT).abs() < 0.1
        )));

        key(&mut frame, Key::Tab);
        assert!(source.text().ends_with("H.center = midpoint("));
        let shapes = frame(vec![]);
        assert!(painted(&shapes, "Cap"));
        assert!(painted(
            &shapes,
            "midpoint(<point-ref>, <point-ref>)\nmidpoint(<arc>)"
        ));

        key(&mut frame, Key::Tab);
        assert!(source.text().ends_with("H.center = midpoint(A, "));
        let shapes = frame(vec![]);
        assert!(!painted(&shapes, "Cap"));
        assert!(painted(&shapes, "midpoint(<point-ref>, <point-ref>)"));
        key(&mut frame, Key::ArrowDown);
        key(&mut frame, Key::Tab);
        assert!(source.text().ends_with("H.center = midpoint(A, C)"));
        assert!(geomera::parse(&source.text()).is_ok());
    }

    #[test]
    fn clicking_the_right_side_of_a_visible_unit_suggestion_edits_the_source() {
        let ctx = egui::Context::default();
        egui_pop_core::theme::install(&ctx, &egui_pop_core::theme::ThemeSpec::new("one-dark-pro"));
        let (source, _hover, mut completion) =
            crate::source_editor::document("sketch test\n    units ");
        source.set_selection(Selection::caret(Pos::new(1, 10)));
        source.request_focus();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(500.0, 300.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    crate::source_editor::show(ui, &source, &mut completion, true);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        frame(vec![]);
        frame(vec![egui::Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        }]);
        let shapes = frame(vec![]);
        let (label, row) = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "cm" => {
                    Some((text.visual_bounding_rect(), shape.clip_rect))
                }
                _ => None,
            })
            .expect("centimeters are painted in the completion popup");
        assert!(row.contains_rect(label));
        assert_eq!(row.height(), ROW_HEIGHT);
        assert!(row.right() - label.right() > 150.0);
        assert!(shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text)
                if text.galley.text() == "Unit"
                    && shape.clip_rect == row
                    && row.contains_rect(text.visual_bounding_rect())
                    && text.visual_bounding_rect().left() > label.right()
        )));
        let position = egui::pos2(row.right() - 12.0, row.center().y);
        frame(vec![egui::Event::PointerMoved(position)]);
        let click = |pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![click(true)]);
        frame(vec![click(false)]);
        assert_eq!(source.text(), "sketch test\n    units cm");
        assert!(geomera::parse(&source.text()).is_ok());
    }

    #[test]
    fn mouse_scroll_does_not_snap_back_to_the_keyboard_selection() {
        let ctx = egui::Context::default();
        egui_pop_core::theme::install(&ctx, &egui_pop_core::theme::ThemeSpec::new("one-dark-pro"));
        let mut menu = Menu {
            at: Pos::new(0, 0),
            version: 0,
            items: (0..35)
                .map(|index| CompletionItem::new(format!("item_{index}_with_a_very_long_name")))
                .map(Row::from)
                .collect(),
            context: None,
            selected: 0,
            reveal: true,
            rect: Rect::NOTHING,
            anchor: None,
            scroll_offset: 0.0,
            visible_rows: 0,
        };
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(150.0, 128.0));
        let caret = Rect::from_min_size(egui::pos2(132.0, 99.0), Vec2::new(1.0, 12.0));
        let frame = |menu: &mut Menu, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    draw_popup(ui, egui::Id::unique("completion-scroll"), caret, menu);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        frame(&mut menu, vec![]);
        let shapes = frame(&mut menu, vec![]);
        assert!(screen.contains_rect(menu.rect));
        assert!(menu.rect.bottom() <= caret.top());
        assert_eq!(menu.visible_rows, 4);
        let labels: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("item_") => {
                    Some((text, shape.clip_rect))
                }
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), menu.visible_rows);
        for (text, row) in labels {
            assert!(menu.rect.contains_rect(row));
            assert!(
                row.contains_rect(text.visual_bounding_rect()),
                "{row:?} does not contain {:?}",
                text.visual_bounding_rect()
            );
            assert!(text.galley.elided);
            assert!(row.right() <= menu.rect.right() - 10.0);
        }
        let pointer = menu.rect.center();
        frame(&mut menu, vec![egui::Event::PointerMoved(pointer)]);
        frame(
            &mut menu,
            vec![egui::Event::MouseWheel {
                delta: Vec2::new(0.0, -180.0),
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            }],
        );
        for _ in 0..3 {
            frame(&mut menu, vec![]);
        }
        assert!(menu.scroll_offset > ROW_HEIGHT);
        assert_eq!(menu.selected, 0);
        menu.reveal = true;
        frame(&mut menu, vec![]);
        assert_eq!(menu.scroll_offset, 0.0);

        // Reopening as a one-row list fits below the same caret immediately.
        menu.items.truncate(1);
        let lower_caret = caret.translate(Vec2::new(0.0, -30.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                draw_popup(
                    ui,
                    egui::Id::unique("completion-scroll"),
                    lower_caret,
                    &mut menu,
                );
            },
        );
        output.textures_delta.clear();
        assert!(screen.contains_rect(menu.rect));
        assert_eq!(menu.visible_rows, 1);
        assert_eq!(menu.rect.top(), lower_caret.bottom() + CARET_GAP);
    }
}

#[cfg(test)]
mod profile;
