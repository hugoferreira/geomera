use super::keyword_help;
use eframe::egui::{self, Key, Modifiers, Rect, Ui, Vec2};
use egui_pop_editors::{
    EditorState, Signal,
    assist::{CompletionItem, ItemKind, Request, Trigger, prefix_at},
    buffer::{Change, Pos},
    history::EditKind,
    model::Why,
    selection::Selection,
};

const PAGE_ROWS: usize = 8;
const ROW_HEIGHT: f32 = 25.0;
const INSET: i8 = 4;
const CARET_GAP: f32 = 3.0;

#[derive(Clone)]
struct Menu {
    at: Pos,
    version: u64,
    items: Vec<CompletionItem>,
    selected: usize,
    reveal: bool,
    rect: Rect,
    anchor: Option<Rect>,
    scroll_offset: f32,
    visible_rows: usize,
}

impl Menu {
    fn matches(&self, source: &EditorState) -> bool {
        self.version == source.version() && source.selection() == Selection::caret(self.at)
    }
}

pub(super) fn show(
    ui: &mut Ui,
    source: &EditorState,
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
                    egui::Event::Text(text) if text.ends_with('.') => Some(Trigger::Character('.')),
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
        let at = source.selection().head;
        let version = source.version();
        let items = keyword_help::completions(&Request {
            id: Default::default(),
            editor: source.id(),
            version,
            state: source.clone(),
            at,
            trigger,
        });
        menu = (!items.is_empty()).then_some(Menu {
            at,
            version,
            items,
            selected: 0,
            reveal: true,
            rect: Rect::NOTHING,
            anchor: None,
            scroll_offset: 0.0,
            visible_rows: 0,
        });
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
    ctx.data_mut(|data| data.insert_temp(id, menu));
    if let Some(signal) = accepted {
        output.signals.push(signal);
        ctx.request_repaint();
    }
    output
}

fn accept(source: &EditorState, menu: &Menu, index: usize) -> Option<Signal> {
    let item = &menu.items[index];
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
    Some(Signal::Changed {
        version,
        kind: "completion".into(),
    })
}

fn draw_popup(ui: &Ui, id: egui::Id, caret: Rect, menu: &mut Menu) -> Option<usize> {
    let screen = ui.ctx().content_rect();
    let frame = egui::Frame::popup(ui.style()).inner_margin(INSET);
    let chrome = frame.total_margin().sum();
    let gutter = (screen.width() * 0.25).min(6.0);
    let width = 275.0_f32.min(screen.width() - 2.0 * gutter);
    let desired_rows = menu.items.len().min(PAGE_ROWS);
    let desired_height = ROW_HEIGHT * desired_rows as f32 + chrome.y;
    let below = screen.bottom() - caret.bottom() - CARET_GAP - gutter;
    let above = caret.top() - screen.top() - CARET_GAP - gutter;
    let opens_above = below < desired_height && above > below;
    let room = if opens_above { above } else { below };
    let visible_rows = (((room - chrome.y) / ROW_HEIGHT).floor() as usize).min(desired_rows);
    menu.visible_rows = visible_rows;
    if visible_rows == 0 || width <= chrome.x {
        menu.rect = Rect::NOTHING;
        menu.visible_rows = 0;
        return None;
    }
    let content_height = visible_rows as f32 * ROW_HEIGHT;
    let x = caret.left().clamp(
        screen.left() + gutter,
        (screen.right() - width - gutter).max(screen.left() + gutter),
    );
    let y = if opens_above {
        caret.top() - CARET_GAP - content_height - chrome.y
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
        .default_size(Vec2::new(width, content_height + chrome.y))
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
                        if suggestion_row(ui, &menu.items[index], index == menu.selected) {
                            clicked = Some(index);
                        }
                    }
                });
                menu.scroll_offset = scrolled.state.clamped_offset().y;
            });
        });
    menu.rect = popup.response.rect;
    menu.reveal = false;
    clicked
}

fn suggestion_row(ui: &mut Ui, item: &CompletionItem, selected: bool) -> bool {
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
    let visuals = ui.style().interact_selectable(&response, selected);
    let painter = ui.painter().with_clip_rect(rect);
    if selected || response.hovered() || response.has_focus() {
        painter.rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    let kind = match item.kind {
        ItemKind::Keyword => "Keyword",
        ItemKind::Field => "Property",
        ItemKind::Constant => "Unit",
        _ => "Sketch word",
    };
    let inset = rect.shrink2(Vec2::new(8.0, 0.0));
    let mut label_width = inset.width();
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
        egui::pos2(inset.left(), inset.center().y - label.size().y / 2.0),
        label,
        ui.visuals().text_color(),
    );
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_the_right_side_of_a_visible_unit_suggestion_edits_the_source() {
        let ctx = egui::Context::default();
        egui_pop_core::theme::install(&ctx, &egui_pop_core::theme::ThemeSpec::new("one-dark-pro"));
        let source = crate::source_editor::document("sketch test\n    units ", &ctx);
        source.set_selection(Selection::caret(Pos::new(1, 10)));
        source.request_focus();
        let frame = |events| {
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
                    crate::source_editor::show(ui, &source, true, None);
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
                .collect(),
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
        assert_eq!(menu.visible_rows, 3);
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
