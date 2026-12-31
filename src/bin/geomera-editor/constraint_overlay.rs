use crate::icons::Icon;
use eframe::egui::{self, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_pop_core::theme::Tokens;
use geomera::{ConstraintKind, ConstraintSource, Geometry, Position, SourceEntity};

const BADGE_SIZE: f32 = 18.0;
const MARKER_GAP: f32 = 6.0;

#[derive(Default)]
pub(super) struct Overlay {
    enabled: bool,
    kind: Option<ConstraintKind>,
    strength: Strength,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Strength {
    #[default]
    All,
    Hard,
    Soft,
}

pub(super) struct Marker<'a> {
    pub rect: Rect,
    pub source: &'a ConstraintSource,
}

impl Overlay {
    pub fn menu(&mut self, ui: &mut Ui, tokens: &Tokens, constraints: &[ConstraintSource]) {
        Icon::Constraints.menu(ui, tokens, "Constraints", self.enabled, |ui| {
            ui.checkbox(&mut self.enabled, "Show constraint markers");
            ui.add_enabled_ui(self.enabled, |ui| {
                ui.separator();
                egui::ComboBox::from_id_salt("constraint-kind")
                    .selected_text(self.kind.map_or("All types", ConstraintKind::label))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.kind, None, "All types");
                        let mut kinds: Vec<_> =
                            constraints.iter().map(|source| source.kind).collect();
                        kinds.sort_unstable_by_key(|kind| kind.label());
                        kinds.dedup();
                        for kind in kinds {
                            ui.selectable_value(&mut self.kind, Some(kind), kind.label());
                        }
                    });
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.strength, Strength::All, "All");
                    ui.selectable_value(&mut self.strength, Strength::Hard, "Hard");
                    ui.selectable_value(&mut self.strength, Strength::Soft, "Soft");
                });
            });
        });
    }

    fn visible(&self, source: &ConstraintSource) -> bool {
        self.enabled
            && !source.disabled
            && self.kind.is_none_or(|kind| source.kind == kind)
            && match self.strength {
                Strength::All => true,
                Strength::Hard => !source.soft,
                Strength::Soft => source.soft,
            }
    }

    pub fn layout<'a>(
        &self,
        constraints: &'a [ConstraintSource],
        geometry: &Geometry,
        viewport: Rect,
        occupied: impl IntoIterator<Item = Rect>,
        project: impl Fn(Position) -> Pos2,
    ) -> (Vec<Marker<'a>>, usize) {
        if !self.enabled {
            return (Vec::new(), 0);
        }
        let mut occupied: Vec<_> = occupied.into_iter().collect();
        let search = viewport.expand(BADGE_SIZE + MARKER_GAP);
        occupied.extend(
            geometry
                .points
                .iter()
                .map(|point| project(point.position))
                .filter(|point| search.contains(*point))
                .map(|point| Rect::from_center_size(point, Vec2::splat(12.0))),
        );
        let mut markers = Vec::new();
        let mut hidden = 0;
        for source in constraints.iter().filter(|source| self.visible(source)) {
            // Try each visible operand before moving farther from the geometry.
            let anchors: Vec<_> = source
                .entities
                .iter()
                .copied()
                .filter_map(|entity| entity_anchor(geometry, entity, search, &project))
                .collect();
            if !anchors.is_empty() {
                if let Some(rect) = reserve_marker(&anchors, viewport, &mut occupied) {
                    markers.push(Marker { rect, source });
                } else {
                    hidden += 1;
                }
            }
        }
        (markers, hidden)
    }
}

fn reserve_marker(anchors: &[Pos2], viewport: Rect, occupied: &mut Vec<Rect>) -> Option<Rect> {
    // Prefer positions immediately beside the geometry, then try wider rings.
    let directions = [
        (0.0, -1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
    ];
    for distance in [18.0, 32.0, 46.0] {
        for &anchor in anchors {
            for (x, y) in directions {
                let bounds = Rect::from_center_size(
                    anchor + Vec2::new(x, y).normalized() * distance,
                    Vec2::splat(BADGE_SIZE + MARKER_GAP),
                );
                if viewport.contains_rect(bounds)
                    && occupied.iter().all(|other| !other.intersects(bounds))
                {
                    occupied.push(bounds);
                    return Some(bounds.shrink(MARKER_GAP / 2.0));
                }
            }
        }
    }
    None
}

pub(super) fn entity_anchor(
    geometry: &Geometry,
    entity: SourceEntity,
    search: Rect,
    project: &impl Fn(Position) -> Pos2,
) -> Option<Pos2> {
    let visible = |construction| geometry.render.construction || !construction;
    let point = |index: usize| project(geometry.points[index].position);
    match entity {
        SourceEntity::Point(index) => {
            let entity = geometry.points.get(index)?;
            let pos = point(index);
            (visible(entity.construction) && search.contains(pos)).then_some(pos)
        }
        SourceEntity::Line(index) => {
            let line = geometry.lines.get(index)?;
            if !visible(line.construction) {
                return None;
            }
            clipped_midpoint([line.start, line.end].map(point), search)
        }
        SourceEntity::Circle(index) => {
            let circle = geometry.circles.get(index)?;
            if !visible(circle.construction) {
                return None;
            }
            let center = project(circle.center);
            let right = project(Position {
                x: circle.center.x + circle.radius,
                y: circle.center.y,
            });
            round_anchor(center, right.distance(center), right, search, |_| true)
        }
        SourceEntity::Arc(index) => {
            let arc = geometry.arcs.get(index)?;
            if !visible(arc.construction) {
                return None;
            }
            let center = point(arc.center);
            let start = project(arc.point_at(geometry, 0.0)) - center;
            let middle = project(arc.point_at(geometry, 0.5));
            let sweep = -(arc.sweep as f32);
            round_anchor(center, start.length(), middle, search, |candidate| {
                let direction = candidate - center;
                let cross = start.x * direction.y - start.y * direction.x;
                let turn = cross.atan2(start.dot(direction));
                let swept = (turn * sweep.signum()).rem_euclid(std::f32::consts::TAU);
                swept <= sweep.abs() + 1e-5 || swept >= std::f32::consts::TAU - 1e-5
            })
        }
        SourceEntity::Curve(index) => {
            let curve = geometry.curves.get(index)?;
            if !visible(curve.construction) {
                return None;
            }
            let middle = project(curve.point_at(0.5));
            if search.contains(middle) {
                return Some(middle);
            }
            let bounds = curve.bounds();
            let min = project(bounds.min);
            let max = project(bounds.max);
            if !Rect::from_two_pos(min, max).intersects(search) {
                return None;
            }
            let diameter = (bounds.max.x - bounds.min.x).hypot(bounds.max.y - bounds.min.y);
            let tolerance = 0.15 * diameter / f64::from(min.distance(max)).max(1.0);
            let points = curve.polyline(tolerance);
            points
                .windows(2)
                .filter_map(|pair| clipped_midpoint([project(pair[0]), project(pair[1])], search))
                .min_by(|a, b| {
                    a.distance_sq(search.center())
                        .total_cmp(&b.distance_sq(search.center()))
                })
        }
    }
}

fn round_anchor(
    center: Pos2,
    radius: f32,
    preferred: Pos2,
    search: Rect,
    on_arc: impl Fn(Pos2) -> bool,
) -> Option<Pos2> {
    let radial = (search.center() - center).normalized();
    let nearest = (radial != Vec2::ZERO).then(|| center + radial * radius);
    // A long arc can cross the visible area with both endpoints offscreen.
    let crossings = [
        (search.left() - center.x, true),
        (search.right() - center.x, true),
        (search.top() - center.y, false),
        (search.bottom() - center.y, false),
    ]
    .into_iter()
    .filter_map(|(delta, vertical)| {
        let square = radius * radius - delta * delta;
        (square >= 0.0).then(|| {
            let other = square.sqrt();
            let vector = |sign| {
                if vertical {
                    Vec2::new(delta, sign * other)
                } else {
                    Vec2::new(sign * other, delta)
                }
            };
            [center + vector(1.0), center + vector(-1.0)]
        })
    })
    .flatten();
    std::iter::once(preferred)
        .chain(nearest)
        .chain(crossings)
        .find(|&point| search.expand(0.01).contains(point) && on_arc(point))
}

fn clipped_midpoint([a, b]: [Pos2; 2], viewport: Rect) -> Option<Pos2> {
    let delta = b - a;
    let mut start = 0.0_f32;
    let mut end = 1.0_f32;
    for (position, step, min, max) in [
        (a.x, delta.x, viewport.min.x, viewport.max.x),
        (a.y, delta.y, viewport.min.y, viewport.max.y),
    ] {
        if step == 0.0 {
            if !(min..=max).contains(&position) {
                return None;
            }
            continue;
        }
        let t = (min - position) / step;
        let u = (max - position) / step;
        start = start.max(t.min(u));
        end = end.min(t.max(u));
    }
    (start <= end).then(|| a + delta * ((start + end) * 0.5))
}

pub(super) fn paint(
    ui: &mut Ui,
    painter: &Painter,
    tokens: &Tokens,
    markers: &[Marker<'_>],
    selected: Option<&ConstraintSource>,
) -> Option<usize> {
    let mut picked = None;
    for marker in markers {
        let source = marker.source;
        let line = source.statement.line;
        let selected = selected.is_some_and(|source| source.statement.line == line);
        let response = ui.interact(
            marker.rect,
            ui.scope_id().with(("constraint", line)),
            Sense::click(),
        );
        let strength = if source.soft { "Soft" } else { "Hard" };
        let prefix = format!("{:02}:", line + 1);
        let name = source.kind.label();
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                selected,
                format!("{prefix} {name}, {strength} constraint"),
            )
        });
        let ink = if source.soft {
            tokens.text.muted
        } else {
            tokens.accent.default
        };
        painter.rect_filled(
            marker.rect,
            tokens.radius.widget,
            if response.hovered() {
                tokens.surface.hover
            } else {
                tokens.surface.panel
            },
        );
        painter.rect_stroke(
            marker.rect,
            tokens.radius.widget,
            if selected {
                Stroke::new(1.5, tokens.accent.default)
            } else if response.has_focus() || response.hovered() {
                Stroke::new(1.0, tokens.border.strong)
            } else {
                Stroke::new(1.0, tokens.border.default)
            },
            StrokeKind::Inside,
        );
        Icon::Constraint(source.kind).paint(painter, marker.rect.shrink(1.0), ink);
        if response.clicked() {
            picked = Some(line);
        }
        egui::Tooltip::for_enabled(&response)
            .width(crate::constraint_help::width(ui.ctx()))
            .show(|ui| crate::constraint_help::show(ui, tokens, source));
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_tooltip_shows_constraint_help_without_the_source_row() {
        let (_, map) = geomera::parse_with_source_map(
            "sketch example\n    point A\n    constrain\n        A = origin\n",
        )
        .unwrap();
        let pos = Pos2::new(100.0, 100.0);
        let markers = [Marker {
            source: &map.constraints()[0],
            rect: Rect::from_center_size(pos, Vec2::splat(BADGE_SIZE)),
        }];
        let ctx = egui::Context::default();
        let frame = |time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    paint(ui, &ui.painter().clone(), &Tokens::of(&ctx), &markers, None);
                },
            );
            output.textures_delta.clear();
            output
        };

        frame(0.0, Vec::new());
        frame(0.1, vec![egui::Event::PointerMoved(pos)]);
        frame(0.8, Vec::new());
        let output = frame(0.9, Vec::new());
        let text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        for expected in [
            "Fixed geometry",
            "Hard constraint",
            "Example",
            "A = origin",
            "Before",
            "After",
        ] {
            assert!(text.contains(&expected), "{text:?}");
        }
        assert!(!text.contains(&"04:"), "{text:?}");
        assert!(
            text.iter()
                .any(|text| text.contains("<point-ref> = origin"))
        );
    }

    #[test]
    fn adjacent_markers_keep_their_glyph_and_source_line_when_selected() {
        let (_, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        let [vertical, parallel] =
            [ConstraintKind::Vertical, ConstraintKind::Parallel].map(|kind| {
                map.constraints()
                    .iter()
                    .find(|source| source.kind == kind)
                    .unwrap()
            });
        let markers = [vertical, parallel]
            .into_iter()
            .enumerate()
            .map(|(index, source)| Marker {
                source,
                rect: Rect::from_center_size(
                    Pos2::new(100.0, 100.0 + (BADGE_SIZE + MARKER_GAP) * index as f32),
                    Vec2::splat(BADGE_SIZE),
                ),
            })
            .collect::<Vec<_>>();
        let ctx = egui::Context::default();
        let frame = |events, selected| {
            let mut picked = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.allocate_response(ui.available_size(), Sense::click_and_drag());
                    picked = paint(
                        ui,
                        &ui.painter().clone(),
                        &Tokens::of(&ctx),
                        &markers,
                        selected,
                    );
                },
            );
            output.textures_delta.clear();
            let glyphs = output
                .shapes
                .into_iter()
                .map(|shape| shape.shape)
                .filter(|shape| matches!(shape, egui::Shape::Path(_) | egui::Shape::Circle(_)))
                .collect::<Vec<_>>();
            (picked, glyphs)
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, original_glyphs) = frame(Vec::new(), None);
        assert!(!original_glyphs.is_empty());
        let gap = markers[0].rect.center().lerp(markers[1].rect.center(), 0.5);
        frame(
            vec![egui::Event::PointerMoved(gap), button(gap, true)],
            None,
        );
        assert_eq!(frame(vec![button(gap, false)], None).0, None);
        let mut selected = None;
        for marker in [&markers[0], &markers[1], &markers[0]] {
            let pos = marker.rect.center();
            assert_eq!(
                frame(
                    vec![egui::Event::PointerMoved(pos), button(pos, true)],
                    selected
                )
                .0,
                None
            );
            assert_eq!(
                frame(vec![button(pos, false)], selected).0,
                Some(marker.source.statement.line)
            );
            selected = Some(marker.source);
            assert_eq!(frame(Vec::new(), selected).1, original_glyphs);
        }
    }

    #[test]
    fn visible_line_fragment_provides_an_anchor_after_midpoint_leaves_view() {
        let viewport = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 80.0));
        let anchor =
            clipped_midpoint([Pos2::new(-400.0, 20.0), Pos2::new(40.0, 20.0)], viewport).unwrap();
        assert!(anchor.distance(Pos2::new(20.0, 20.0)) < 1e-4);
        assert!(
            clipped_midpoint([Pos2::new(-15.0, 10.0), Pos2::new(-5.0, 10.0)], viewport).is_none()
        );
    }

    #[test]
    fn parallel_marker_stays_next_to_an_operand_and_can_use_the_other_one() {
        let (sketch, map) = geomera::parse_with_source_map(geomera::BRACKET).unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let source = map
            .constraints()
            .iter()
            .find(|source| source.kind == ConstraintKind::Parallel)
            .unwrap();
        let overlay = Overlay {
            enabled: true,
            ..Overlay::default()
        };
        let project =
            |point: Position| Pos2::new(300.0 + point.x as f32 * 3.0, 220.0 - point.y as f32 * 3.0);
        let line_y = |entity| {
            let SourceEntity::Line(index) = entity else {
                panic!("line operand")
            };
            project(geometry.points[geometry.lines[index].start].position).y
        };
        let first = line_y(source.entities[0]);
        let second = line_y(source.entities[1]);
        assert!((first - second).abs() > 100.0);
        let viewport = Rect::from_min_max(Pos2::ZERO, Pos2::new(600.0, 500.0));
        let (markers, hidden) = overlay.layout(
            std::slice::from_ref(source),
            &geometry,
            viewport,
            [],
            project,
        );
        assert_eq!(hidden, 0);
        assert!((markers[0].rect.center().y - first).abs() < 25.0);
        let blocked_first = Rect::from_min_max(
            Pos2::new(viewport.left(), first - 32.0),
            Pos2::new(viewport.right(), first + 32.0),
        );
        let (markers, hidden) = overlay.layout(
            std::slice::from_ref(source),
            &geometry,
            viewport,
            [blocked_first],
            project,
        );
        assert_eq!(hidden, 0);
        assert!((markers[0].rect.center().y - second).abs() < 25.0);
        let crop = Rect::from_min_max(
            Pos2::new(0.0, second - 30.0),
            Pos2::new(600.0, second + 30.0),
        );
        let (markers, hidden) =
            overlay.layout(std::slice::from_ref(source), &geometry, crop, [], project);
        assert_eq!(hidden, 0);
        assert!((markers[0].rect.center().y - second).abs() < 25.0);
        let (markers, hidden) = overlay.layout(
            std::slice::from_ref(source),
            &geometry,
            crop,
            [crop],
            project,
        );
        assert!(markers.is_empty());
        assert_eq!(hidden, 1);
    }

    #[test]
    fn markers_reserve_space_and_filters_select_kind_and_strength() {
        let source = geomera::BRACKET.replace("parallel AB CD", "prefer parallel AB CD");
        let (sketch, map) = geomera::parse_with_source_map(&source).unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let viewport = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(600.0, 420.0));
        let project =
            |point: Position| Pos2::new(140.0 + point.x as f32 * 3.0, 210.0 - point.y as f32 * 3.0);
        let protected = Rect::from_center_size(Pos2::new(140.0, 210.0), Vec2::splat(32.0));
        let mut overlay = Overlay::default();
        assert!(
            overlay
                .layout(map.constraints(), &geometry, viewport, [protected], project,)
                .0
                .is_empty()
        );
        overlay.enabled = true;
        let markers = overlay.layout(map.constraints(), &geometry, viewport, [protected], project);
        assert!(markers.0.len() >= 5);
        for (index, marker) in markers.0.iter().enumerate() {
            assert!(viewport.contains_rect(marker.rect));
            assert!(!marker.rect.intersects(protected));
            assert!(
                markers.0[..index]
                    .iter()
                    .all(|previous| !marker.rect.intersects(previous.rect))
            );
        }
        overlay.kind = Some(ConstraintKind::Parallel);
        overlay.strength = Strength::Soft;
        let markers = overlay.layout(map.constraints(), &geometry, viewport, [], project);
        assert_eq!(markers.0.len(), 1);
        assert!(markers.0[0].source.soft);
        assert_eq!(markers.0[0].source.kind, ConstraintKind::Parallel);
    }
}
