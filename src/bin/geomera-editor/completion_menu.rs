use super::keyword_help;
use eframe::egui::{self, Align2, Key, Modifiers, Rect, Ui, Vec2};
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
                open.selected = open.selected.saturating_sub(PAGE_ROWS);
            } else if pressed(Key::PageDown) {
                open.selected = (open.selected + PAGE_ROWS).min(open.items.len() - 1);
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
    let gutter = (screen.width() * 0.25).min(6.0);
    let width = 275.0_f32.min(screen.width() - 2.0 * gutter);
    let desired_height = ROW_HEIGHT * menu.items.len().min(PAGE_ROWS) as f32 + 8.0;
    let below = screen.bottom() - caret.bottom() - 7.0;
    let above = caret.top() - screen.top() - 7.0;
    let opens_above = below < desired_height && above > below;
    let height = (if opens_above { above } else { below })
        .min(desired_height)
        .max(1.0);
    let x = caret.left().clamp(
        screen.left() + gutter,
        (screen.right() - width - gutter).max(screen.left() + gutter),
    );
    let y = if opens_above {
        caret.top() - 3.0
    } else {
        caret.bottom() + 3.0
    };
    let mut clicked = None;
    let popup = egui::Area::new(id.with("popup"))
        .order(egui::Order::Foreground)
        .pivot(if opens_above {
            Align2::LEFT_BOTTOM
        } else {
            Align2::LEFT_TOP
        })
        .fixed_pos(egui::pos2(x, y))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.set_width(width - 8.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("suggestions")
                        .auto_shrink([false, true])
                        .max_height((height - 8.0).max(1.0));
                    if menu.reveal {
                        let selected_top = menu.selected as f32 * ROW_HEIGHT;
                        let visible = (height - 8.0).max(ROW_HEIGHT);
                        let mut offset = menu.scroll_offset;
                        if selected_top < offset {
                            offset = selected_top;
                        } else if selected_top + ROW_HEIGHT > offset + visible {
                            offset = selected_top + ROW_HEIGHT - visible;
                        }
                        scroll = scroll
                            .vertical_scroll_offset(offset)
                            .scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR);
                    }
                    let scrolled =
                        scroll.show_rows(ui, ROW_HEIGHT, menu.items.len(), |ui, rows| {
                            for index in rows {
                                let item = &menu.items[index];
                                let kind = match item.kind {
                                    ItemKind::Keyword => "Keyword",
                                    ItemKind::Field => "Property",
                                    ItemKind::Constant => "Unit",
                                    _ => "Sketch word",
                                };
                                let mut text = egui::text::LayoutJob::default();
                                text.append(
                                    &item.label,
                                    0.0,
                                    egui::TextFormat::simple(
                                        egui::TextStyle::Monospace.resolve(ui.style()),
                                        ui.visuals().text_color(),
                                    ),
                                );
                                text.append(
                                    kind,
                                    10.0,
                                    egui::TextFormat::simple(
                                        egui::TextStyle::Small.resolve(ui.style()),
                                        ui.visuals().weak_text_color(),
                                    ),
                                );
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), ROW_HEIGHT),
                                        egui::Button::selectable(index == menu.selected, text)
                                            .truncate(),
                                    )
                                    .clicked()
                                {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_scroll_does_not_snap_back_to_the_keyboard_selection() {
        let ctx = egui::Context::default();
        let mut menu = Menu {
            at: Pos::new(0, 0),
            version: 0,
            items: (0..35)
                .map(|index| CompletionItem::new(format!("item_{index}")))
                .collect(),
            selected: 0,
            reveal: true,
            rect: Rect::NOTHING,
            anchor: None,
            scroll_offset: 0.0,
        };
        let frame = |menu: &mut Menu, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    draw_popup(
                        ui,
                        egui::Id::unique("completion-scroll"),
                        Rect::from_min_size(egui::pos2(25.0, 50.0), Vec2::new(1.0, 12.0)),
                        menu,
                    );
                },
            );
            output.textures_delta.clear();
        };
        frame(&mut menu, vec![]);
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
    }
}
