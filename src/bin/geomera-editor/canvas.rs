use crate::{
    constraint_overlay::{self, Overlay},
    links::CanvasSelection,
};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2,
};
use egui_pop_core::kit::{Kit, State};
use egui_pop_core::theme::Tokens;
use geomera::{
    DimensionDrawing, DimensionId, Geometry, LineStyle, Position, SolvedArc, SourceEntity,
    SourceMap,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    Entity(SourceEntity),
    Dimension(DimensionId),
    Constraint(usize),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum GridMode {
    #[default]
    Lines,
    Points,
    Off,
}

impl GridMode {
    pub(super) const ALL: [Self; 3] = [Self::Lines, Self::Points, Self::Off];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Lines => "Lines",
            Self::Points => "Points",
            Self::Off => "Off",
        }
    }
}

pub(super) struct View {
    zoom: f32,
    pan: Vec2,
    pub(super) grid: GridMode,
    pub(super) grid_opacity: u8,
    pub(super) constraints: Overlay,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            grid: GridMode::default(),
            grid_opacity: 50,
            constraints: Overlay::default(),
        }
    }
}

impl View {
    pub(super) fn zoom_percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }

    pub(super) fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.1, 30.0);
    }

    pub(super) fn fit(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        geometry: Option<&Geometry>,
        selection: &CanvasSelection<'_>,
        source_map: Option<&SourceMap>,
    ) -> Option<Pick> {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let mut picked = None;
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        let pointer = response.hover_pos();
        if let Some(point) = pointer {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let previous = self.zoom;
                self.zoom_by((scroll * 0.006).exp());
                self.pan +=
                    (point - response.rect.center() - self.pan) * (1.0 - self.zoom / previous);
            }
        }
        let tokens = Tokens::of(ui.ctx());
        let rect = response.rect;
        let background = tokens.surface.sunken;
        let frame = Kit::of(ui.ctx())
            .editor_frame
            .frame(State::REST, ui.ctx().pixels_per_point());
        painter.rect_filled(rect, frame.corner_radius, background);
        let drawing = painter.with_clip_rect(rect.shrink(frame.stroke.width));
        if let Some(geometry) = geometry {
            let transform = Transform::fit(rect, geometry, self.zoom, self.pan);
            let spacing = draw_grid(
                &drawing,
                rect,
                &transform,
                &tokens,
                self.grid,
                self.grid_opacity,
            );
            draw_geometry(&drawing, geometry, &transform, &tokens);
            let (dimensions, hidden_dimensions) =
                dimension_layout(&drawing, geometry, &transform, &tokens);
            let mut highlighted = Vec::new();
            for entity in selection
                .entity
                .into_iter()
                .chain(
                    selection
                        .dimensions
                        .iter()
                        .flat_map(|dimension| dimension.entities.iter().copied()),
                )
                .chain(
                    selection
                        .constraint
                        .into_iter()
                        .flat_map(|constraint| constraint.entities.iter().copied()),
                )
            {
                if !highlighted.contains(&entity) {
                    draw_selection(&drawing, geometry, &transform, &tokens, entity);
                    highlighted.push(entity);
                }
            }
            draw_dimensions(&drawing, &transform, &tokens, &dimensions, selection);
            let dimension_bounds = || {
                dimensions.iter().map(|dimension| {
                    Rect::from_two_pos(
                        transform.to_screen(dimension.label_bounds.min),
                        transform.to_screen(dimension.label_bounds.max),
                    )
                    .expand(2.0)
                })
            };
            let (markers, hidden_markers) = source_map.map_or_else(
                || (Vec::new(), 0),
                |map| {
                    self.constraints.layout(
                        map.constraints(),
                        geometry,
                        rect.shrink(8.0).with_max_y(rect.max.y - 28.0),
                        dimension_bounds(),
                        |point| transform.to_screen(point),
                    )
                },
            );
            picked =
                constraint_overlay::paint(ui, &drawing, &tokens, &markers, selection.constraint)
                    .map(Pick::Constraint);
            if let Some(entity) = selection.entity {
                draw_selected_stroke_label(
                    &drawing,
                    geometry,
                    &transform,
                    &tokens,
                    entity,
                    &|bounds| {
                        dimension_bounds().any(|other| bounds.intersects(other))
                            || markers.iter().any(|marker| bounds.intersects(marker.rect))
                    },
                );
            }
            if picked.is_none()
                && let Some(map) = source_map
                && let Some(pointer) = response.interact_pointer_pos().or(pointer)
                && markers.iter().all(|marker| !marker.rect.contains(pointer))
            {
                let candidates = entity_candidates(geometry, &transform, pointer);
                let label = dimension_at(&dimensions, transform.to_world(pointer))
                    .and_then(|id| map.dimension(id))
                    .filter(|_| !matches!(candidates.first(), Some(SourceEntity::Point(_))));
                if response.clicked_by(egui::PointerButton::Primary) {
                    picked = label
                        .map(|dimension| Pick::Dimension(dimension.id))
                        .or_else(|| pick_entity(&candidates, selection.entity).map(Pick::Entity));
                }
                let message = match (label, candidates.as_slice()) {
                    (Some(dimension), _)
                        if dimension
                            .target
                            .as_ref()
                            .is_some_and(|target| target.literal.is_some()) =>
                    {
                        Some("Click to edit this value in source")
                    }
                    (Some(_), _) => Some("Click to reveal this dimension in source"),
                    (_, []) => None,
                    (_, [.., _, _]) => Some("Click again to cycle through overlapping entities"),
                    (_, [_]) => Some("Click to reveal this entity in source"),
                };
                if let Some(message) = message {
                    response.clone().on_hover_text(message);
                }
            }
            let grid_legend = spacing
                .map(|spacing| format!("Grid {} {}", readable_number(spacing), geometry.units));
            let dimension_notice = (hidden_dimensions > 0).then(|| {
                let noun = if hidden_dimensions == 1 {
                    "dimension"
                } else {
                    "dimensions"
                };
                format!("{hidden_dimensions} {noun} hidden")
            });
            let marker_notice = (hidden_markers > 0).then(|| {
                let noun = if hidden_markers == 1 {
                    "constraint"
                } else {
                    "constraints"
                };
                format!("{hidden_markers} {noun} hidden")
            });
            let legend = grid_legend
                .into_iter()
                .chain(dimension_notice)
                .chain(marker_notice)
                .collect::<Vec<_>>()
                .join(" · ");
            if !legend.is_empty() {
                draw_label(
                    &drawing,
                    rect.left_bottom() + Vec2::new(12.0, -12.0),
                    Align2::LEFT_BOTTOM,
                    &legend,
                    tokens.text.muted,
                    background,
                    tokens.radius.widget,
                );
            }
            if let Some(pointer) = pointer {
                let world = transform.to_world(pointer);
                let coordinates = format!(
                    "X  {}    Y  {}  {}",
                    readable_number(world.x),
                    readable_number(world.y),
                    geometry.units,
                );
                draw_label(
                    &drawing,
                    rect.right_bottom() + Vec2::new(-12.0, -12.0),
                    Align2::RIGHT_BOTTOM,
                    &coordinates,
                    tokens.text.muted,
                    background,
                    tokens.radius.widget,
                );
            }
        } else {
            drawing.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No solved geometry",
                FontId::proportional(16.0),
                tokens.text.muted,
            );
        }
        painter.rect_stroke(rect, frame.corner_radius, frame.stroke, StrokeKind::Inside);
        picked
    }
}

struct Transform {
    screen_center: Pos2,
    world_center: Position,
    scale: f64,
}

impl Transform {
    fn fit(rect: Rect, geometry: &Geometry, zoom: f32, pan: Vec2) -> Self {
        let bounds = geomera::view_bounds(geometry);
        let width = (bounds.max.x - bounds.min.x).max(1e-6);
        let height = (bounds.max.y - bounds.min.y).max(1e-6);
        let scale = (f64::from(rect.width()) * 0.69 / width)
            .min(f64::from(rect.height()) * 0.65 / height)
            .max(f64::MIN_POSITIVE)
            * f64::from(zoom);
        Self {
            screen_center: rect.center() + pan,
            world_center: Position {
                x: (bounds.min.x + bounds.max.x) / 2.0,
                y: (bounds.min.y + bounds.max.y) / 2.0,
            },
            scale,
        }
    }

    fn to_screen(&self, point: Position) -> Pos2 {
        Pos2::new(
            self.screen_center.x + ((point.x - self.world_center.x) * self.scale) as f32,
            self.screen_center.y - ((point.y - self.world_center.y) * self.scale) as f32,
        )
    }

    fn to_world(&self, point: Pos2) -> Position {
        Position {
            x: self.world_center.x + f64::from(point.x - self.screen_center.x) / self.scale,
            y: self.world_center.y - f64::from(point.y - self.screen_center.y) / self.scale,
        }
    }
}

fn grid_positions(range: egui::Rangef, origin: f32, step: f32) -> impl Iterator<Item = f32> {
    let first = range.min + (origin - range.min).rem_euclid(step);
    std::iter::successors(first.is_finite().then_some(first), move |&position| {
        let next = position + step;
        (next > position).then_some(next)
    })
    .take_while(move |&position| position < range.max)
}

fn draw_grid(
    painter: &Painter,
    rect: Rect,
    transform: &Transform,
    tokens: &Tokens,
    mode: GridMode,
    opacity: u8,
) -> Option<f64> {
    if mode == GridMode::Off {
        return None;
    }
    let target = 22.0 / transform.scale;
    let decade = 10_f64.powf(target.log10().floor());
    let spacing = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|step| step * decade)
        .find(|&step| step >= target)
        .unwrap_or(10.0 * decade);
    let step_px = (spacing * transform.scale) as f32;
    let origin = transform.to_screen(Position { x: 0.0, y: 0.0 });
    if !step_px.is_finite() || step_px <= 0.0 || !origin.is_finite() {
        return None;
    }
    let background = tokens.surface.sunken;
    if opacity > 0 {
        let strength = f32::from(opacity) / 100.0;
        for (step, blend, radius) in [(step_px, 0.36, 1.25), (step_px * 5.0, 0.72, 1.75)] {
            let color = background.lerp_to_gamma(tokens.border.strong, blend * strength);
            let columns = grid_positions(rect.x_range(), origin.x, step);
            let rows = grid_positions(rect.y_range(), origin.y, step);
            if mode == GridMode::Lines {
                for x in columns {
                    painter.vline(x, rect.y_range(), Stroke::new(1.0, color));
                }
                for y in rows {
                    painter.hline(rect.x_range(), y, Stroke::new(1.0, color));
                }
            } else {
                let rows: Vec<_> = rows.collect();
                for x in columns {
                    for &y in &rows {
                        painter.circle_filled(Pos2::new(x, y), radius, color);
                    }
                }
            }
        }
    }
    let x_axis = background.lerp_to_gamma(tokens.status.danger, 0.55);
    let y_axis = background.lerp_to_gamma(tokens.status.success, 0.55);
    if rect.y_range().contains(origin.y) {
        painter.hline(rect.x_range(), origin.y, Stroke::new(1.0, x_axis));
        draw_label(
            painter,
            Pos2::new(rect.right() - 12.0, origin.y - 8.0),
            Align2::RIGHT_BOTTOM,
            "X",
            tokens.status.danger,
            background,
            tokens.radius.widget,
        );
    }
    if rect.x_range().contains(origin.x) {
        painter.vline(origin.x, rect.y_range(), Stroke::new(1.0, y_axis));
        draw_label(
            painter,
            Pos2::new(origin.x + 8.0, rect.top() + 12.0),
            Align2::LEFT_TOP,
            "Y",
            tokens.status.success,
            background,
            tokens.radius.widget,
        );
    }
    (opacity > 0).then_some(spacing)
}

fn draw_geometry(painter: &Painter, geometry: &Geometry, transform: &Transform, tokens: &Tokens) {
    let outline = Stroke::new(2.0, tokens.accent.default);
    let guide = Stroke::new(1.25, tokens.text.muted);
    let hatch = Stroke::new(1.0, tokens.text.muted.gamma_multiply(0.7));
    for segment in geomera::hatch_strokes(geometry, 3.0 / transform.scale) {
        painter.line_segment(segment.map(|point| transform.to_screen(point)), hatch);
    }
    let stroke = |construction| if construction { guide } else { outline };
    for line in geometry
        .lines
        .iter()
        .filter(|line| visible(geometry, line.construction))
    {
        let endpoints = [line.start, line.end]
            .map(|index| transform.to_screen(geometry.points[index].position));
        if line.construction || line.style == LineStyle::Dashed {
            painter.extend(egui::Shape::dashed_line(
                &endpoints,
                stroke(line.construction),
                5.0,
                4.0,
            ));
        } else {
            painter.line_segment(endpoints, outline);
        }
        if !line.construction {
            for endpoint in endpoints {
                painter.circle_filled(endpoint, 2.75, outline.color);
            }
        }
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| visible(geometry, circle.construction))
    {
        let center = transform.to_screen(circle.center);
        painter.circle_stroke(
            center,
            (circle.radius * transform.scale) as f32,
            stroke(circle.construction),
        );
        if geometry.render.dimensions && !circle.construction {
            painter.line_segment([center - Vec2::X * 4.0, center + Vec2::X * 4.0], guide);
            painter.line_segment([center - Vec2::Y * 4.0, center + Vec2::Y * 4.0], guide);
        }
    }
    for arc in geometry
        .arcs
        .iter()
        .filter(|arc| visible(geometry, arc.construction))
    {
        let points = arc_screen_points(geometry, arc, transform);
        if arc.construction || arc.style == LineStyle::Dashed {
            painter.extend(egui::Shape::dashed_line(
                &points,
                stroke(arc.construction),
                5.0,
                4.0,
            ));
        } else {
            painter.add(egui::Shape::line(points, outline));
        }
        if !arc.construction {
            for endpoint in [arc.start, arc.end] {
                painter.circle_filled(
                    transform.to_screen(geometry.points[endpoint].position),
                    2.75,
                    outline.color,
                );
            }
        }
    }
    for (index, point) in geometry.points.iter().enumerate() {
        if geomera::visible_isolated_point(geometry, index) {
            painter.circle_filled(
                transform.to_screen(point.position),
                3.0,
                stroke(point.construction).color,
            );
        }
    }
}

fn dimension_layout(
    painter: &Painter,
    geometry: &Geometry,
    transform: &Transform,
    tokens: &Tokens,
) -> (Vec<DimensionDrawing>, usize) {
    let dimension = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    let clip = painter.clip_rect();
    let mut label_area = clip.shrink(8.0);
    label_area.max.y -= 24.0;
    let to_bounds = |rect: Rect| geomera::Bounds {
        min: transform.to_world(rect.left_bottom()),
        max: transform.to_world(rect.right_top()),
    };
    let viewport = geomera::DimensionViewport {
        canvas: to_bounds(clip),
        labels: to_bounds(label_area),
    };
    geomera::preview_dimension_drawings(geometry, 12.0 / transform.scale, viewport, |label| {
        let galley = painter.layout_no_wrap(label.into(), FontId::monospace(12.0), dimension);
        let size = galley.size() + Vec2::new(8.0, 4.0);
        (
            f64::from(size.x) / transform.scale,
            f64::from(size.y) / transform.scale,
        )
    })
}

fn draw_dimensions(
    painter: &Painter,
    transform: &Transform,
    tokens: &Tokens,
    layout: &[DimensionDrawing],
    selection: &CanvasSelection<'_>,
) {
    let color = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    let selected = |id| {
        selection
            .dimensions
            .iter()
            .any(|dimension| dimension.id == id)
    };
    for drawing in layout {
        let stroke = if selected(drawing.id) {
            Stroke::new(1.75, tokens.text.strong)
        } else {
            Stroke::new(1.0, color)
        };
        if let Some(arc) = drawing.arc {
            let points = screen_curve(arc.radius, arc.sweep, transform, |t| arc.point_at(t));
            painter.add(egui::Shape::line(points, stroke));
        }
        for edge in &drawing.strokes {
            painter.line_segment(edge.map(|point| transform.to_screen(point)), stroke);
        }
    }
    for drawing in layout {
        let (text, background) = if selected(drawing.id) {
            (tokens.text.strong, tokens.surface.panel)
        } else {
            (color, tokens.surface.sunken)
        };
        draw_label(
            painter,
            transform.to_screen(drawing.anchor),
            Align2::CENTER_CENTER,
            &drawing.label,
            text,
            background,
            tokens.radius.widget,
        );
    }
}

fn dimension_at(layout: &[DimensionDrawing], point: Position) -> Option<DimensionId> {
    layout
        .iter()
        .find(|drawing| {
            let bounds = drawing.label_bounds;
            (bounds.min.x..=bounds.max.x).contains(&point.x)
                && (bounds.min.y..=bounds.max.y).contains(&point.y)
        })
        .map(|drawing| drawing.id)
}

fn arc_screen_points(geometry: &Geometry, arc: &SolvedArc, transform: &Transform) -> Vec<Pos2> {
    screen_curve(arc.radius, arc.sweep, transform, |t| {
        arc.point_at(geometry, t)
    })
}

fn screen_curve(
    radius: f64,
    sweep: f64,
    transform: &Transform,
    point: impl Fn(f64) -> geomera::Position,
) -> Vec<Pos2> {
    // Keep the curve smooth on high-density displays at the current zoom.
    let screen_radius = radius * transform.scale;
    let step = (1.0 - 0.15 / screen_radius).clamp(0.0, 1.0).acos() * 2.0;
    let count = (sweep.abs() / step).ceil().clamp(2.0, 4096.0) as u32;
    (0..=count)
        .map(|i| transform.to_screen(point(f64::from(i) / f64::from(count))))
        .collect()
}

fn entity_candidates(
    geometry: &Geometry,
    transform: &Transform,
    pointer: Pos2,
) -> Vec<SourceEntity> {
    let points = point_candidates(geometry, transform, pointer);
    if !points.is_empty() {
        return points;
    }

    const STROKE_TOLERANCE: f32 = 6.0;
    let mut hits = Vec::new();
    let mut add = |entity, distance| {
        if distance <= STROKE_TOLERANCE {
            hits.push((entity, distance));
        }
    };
    let to_screen = |index: usize| transform.to_screen(geometry.points[index].position);
    for (index, line) in geometry.lines.iter().enumerate() {
        if visible(geometry, line.construction) {
            let start = to_screen(line.start);
            let end = to_screen(line.end);
            let edge = end - start;
            let fraction = ((pointer - start).dot(edge) / edge.length_sq().max(f32::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            add(
                SourceEntity::Line(index),
                pointer.distance(start + edge * fraction),
            );
        }
    }
    for (index, circle) in geometry.circles.iter().enumerate() {
        if visible(geometry, circle.construction) {
            let center = transform.to_screen(circle.center);
            let radius = (circle.radius * transform.scale) as f32;
            add(
                SourceEntity::Circle(index),
                (pointer.distance(center) - radius).abs(),
            );
        }
    }
    for (index, arc) in geometry.arcs.iter().enumerate() {
        if visible(geometry, arc.construction) {
            let radial = pointer - to_screen(arc.center);
            // The transform flips Y. Compare the bearing in the sketch's y-up frame.
            let angle = f64::from(-radial.y).atan2(f64::from(radial.x));
            let travel = ((angle - arc.start_angle(geometry)) * arc.sweep.signum())
                .rem_euclid(std::f64::consts::TAU);
            let distance = if travel <= arc.sweep.abs() {
                (radial.length() - (arc.radius * transform.scale) as f32).abs()
            } else {
                pointer
                    .distance(to_screen(arc.start))
                    .min(pointer.distance(to_screen(arc.end)))
            };
            add(SourceEntity::Arc(index), distance);
        }
    }
    hits.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    hits.into_iter().map(|(entity, _)| entity).collect()
}

fn visible(geometry: &Geometry, construction: bool) -> bool {
    geometry.render.construction || !construction
}

fn point_candidates(
    geometry: &Geometry,
    transform: &Transform,
    pointer: Pos2,
) -> Vec<SourceEntity> {
    let mut visible_points: Vec<_> = (0..geometry.points.len())
        .map(|index| geomera::visible_isolated_point(geometry, index))
        .collect();
    for line in &geometry.lines {
        if !line.construction {
            visible_points[line.start] = true;
            visible_points[line.end] = true;
        }
    }
    for arc in &geometry.arcs {
        if !arc.construction {
            visible_points[arc.start] = true;
            visible_points[arc.end] = true;
        }
    }
    let nearby: Vec<_> = geometry
        .points
        .iter()
        .zip(visible_points)
        .enumerate()
        .filter(|(_, (_, visible))| *visible)
        .map(|(index, (point, _))| (index, transform.to_screen(point.position)))
        .filter(|(_, point)| point.distance(pointer) <= 8.0)
        .collect();
    let Some((_, nearest)) = nearby.iter().min_by(|a, b| {
        a.1.distance_sq(pointer)
            .total_cmp(&b.1.distance_sq(pointer))
    }) else {
        return Vec::new();
    };
    nearby
        .iter()
        .filter(|(_, position)| position.distance(*nearest) <= 0.75)
        .map(|&(index, _)| SourceEntity::Point(index))
        .collect()
}

fn pick_entity(
    candidates: &[SourceEntity],
    selected: Option<SourceEntity>,
) -> Option<SourceEntity> {
    selected
        .and_then(|entity| candidates.iter().position(|&candidate| candidate == entity))
        .and_then(|index| candidates.get(index + 1))
        .or_else(|| candidates.first())
        .copied()
}

fn draw_selection(
    painter: &Painter,
    geometry: &Geometry,
    transform: &Transform,
    tokens: &Tokens,
    selection: SourceEntity,
) {
    let color = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    let stroke = Stroke::new(3.0, color);
    match selection {
        SourceEntity::Point(index) => {
            if let Some(point) = geometry.points.get(index) {
                let position = transform.to_screen(point.position);
                painter.circle_stroke(position, 6.0, Stroke::new(2.0, color));
                draw_label(
                    painter,
                    position + Vec2::new(9.0, -9.0),
                    Align2::LEFT_BOTTOM,
                    &point.name,
                    color,
                    tokens.surface.sunken,
                    tokens.radius.widget,
                );
            }
        }
        SourceEntity::Line(index) => {
            if let Some(line) = geometry.lines.get(index) {
                painter.line_segment(
                    [line.start, line.end]
                        .map(|point| transform.to_screen(geometry.points[point].position)),
                    stroke,
                );
            }
        }
        SourceEntity::Circle(index) => {
            if let Some(circle) = geometry.circles.get(index) {
                painter.circle_stroke(
                    transform.to_screen(circle.center),
                    (circle.radius * transform.scale) as f32,
                    stroke,
                );
            }
        }
        SourceEntity::Arc(index) => {
            if let Some(arc) = geometry.arcs.get(index) {
                painter.add(egui::Shape::line(
                    arc_screen_points(geometry, arc, transform),
                    stroke,
                ));
            }
        }
    }
}

fn draw_selected_stroke_label(
    painter: &Painter,
    geometry: &Geometry,
    transform: &Transform,
    tokens: &Tokens,
    entity: SourceEntity,
    occupied: &impl Fn(Rect) -> bool,
) {
    let name = match entity {
        SourceEntity::Line(index) => &geometry.lines[index].name,
        SourceEntity::Circle(index) => &geometry.circles[index].name,
        SourceEntity::Arc(index) => &geometry.arcs[index].name,
        SourceEntity::Point(_) => return,
    };
    let viewport = painter.clip_rect().shrink(4.0);
    let Some(anchor) = constraint_overlay::entity_anchor(geometry, entity, viewport, &|point| {
        transform.to_screen(point)
    }) else {
        return;
    };
    let color = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    let label = painter.layout_no_wrap(name.clone(), FontId::monospace(12.0), color);
    let padding = Vec2::new(4.0, 2.0);
    let size = label.size() + 2.0 * padding;
    let gap = 7.0;
    let candidates = [
        anchor + Vec2::new(gap, -size.y - gap),
        anchor + Vec2::new(-size.x - gap, -size.y - gap),
        anchor + Vec2::new(gap, gap),
        anchor + Vec2::new(-size.x - gap, gap),
    ]
    .map(|start| Rect::from_min_size(start, size));
    let mut fitting = candidates
        .into_iter()
        .filter(|rect| viewport.contains_rect(*rect));
    let bounds = fitting
        .clone()
        .find(|rect| !occupied(*rect))
        .or_else(|| fitting.next());
    if let Some(bounds) = bounds {
        painter.rect_filled(bounds, tokens.radius.widget, tokens.surface.sunken);
        painter.galley(bounds.min + padding, label, color);
    }
}

fn draw_label(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    text: &str,
    color: egui::Color32,
    background: egui::Color32,
    radius: f32,
) {
    let label = painter.layout_no_wrap(text.into(), FontId::monospace(12.0), color);
    let text_rect = align.anchor_size(position, label.size());
    painter.rect_filled(
        text_rect.expand2(Vec2::new(4.0, 2.0)),
        CornerRadius::from(radius),
        background,
    );
    painter.galley(text_rect.min, label, color);
}

fn readable_number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude != 0.0 && !(0.001..1e5).contains(&magnitude) {
        return format!("{value:.2e}");
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_modes_draw_lines_points_or_nothing_on_the_same_lattice() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_max(Pos2::new(15.0, 15.0), Pos2::new(185.0, 185.0));
        let transform = Transform {
            screen_center: Pos2::new(-5.0, -3.0),
            world_center: Position { x: 0.0, y: 0.0 },
            scale: 10.0,
        };
        let render = |mode, opacity, transform: &Transform| {
            let mut spacing = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                spacing = draw_grid(
                    ui.painter(),
                    rect,
                    transform,
                    &Tokens::of(ui.ctx()),
                    mode,
                    opacity,
                );
            });
            output.textures_delta.clear();
            (spacing, output.shapes)
        };

        let opacity = View::default().grid_opacity;
        assert_eq!(opacity, 50);
        let (spacing, lines) = render(GridMode::Lines, opacity, &transform);
        assert_eq!(spacing, Some(5.0));
        let tokens = Tokens::of(&ctx);
        let subdued = tokens
            .surface
            .sunken
            .lerp_to_gamma(tokens.border.strong, 0.18);
        assert!(lines.iter().any(|shape| matches!(
            shape.shape,
            egui::Shape::LineSegment { points: [a, b], stroke }
                if a.x == 45.0 && b.x == 45.0 && stroke.color == subdued
        )));
        assert!(lines.iter().any(|shape| matches!(
            shape.shape,
            egui::Shape::LineSegment { points: [a, b], .. } if a.y == 47.0 && b.y == 47.0
        )));

        let (spacing, points) = render(GridMode::Points, opacity, &transform);
        assert_eq!(spacing, Some(5.0));
        assert!(points.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Circle(circle)
                if circle.center == Pos2::new(45.0, 47.0) && circle.fill == subdued
        )));
        assert!(
            !points
                .iter()
                .any(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
        );

        let centered = Transform {
            screen_center: rect.center(),
            ..transform
        };
        let (spacing, axes) = render(GridMode::Lines, 0, &centered);
        assert_eq!(spacing, None);
        assert_eq!(
            axes.iter()
                .filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
                .count(),
            2,
        );
        let (spacing, hidden) = render(GridMode::Off, opacity, &centered);
        assert_eq!(spacing, None);
        assert!(hidden.is_empty());
    }

    #[test]
    fn fit_resets_the_transform_and_preserves_grid_settings() {
        let mut view = View {
            zoom: 2.0,
            pan: Vec2::new(20.0, 30.0),
            grid: GridMode::Points,
            grid_opacity: 35,
            constraints: Overlay::default(),
        };
        view.fit();
        assert_eq!(view.zoom_percent(), 100);
        assert_eq!(view.pan, Vec2::ZERO);
        assert!(view.grid == GridMode::Points);
        assert_eq!(view.grid_opacity, 35);
    }

    const SHAPES: &str = "sketch selection
    point A, B, O
    construction point C, D
    line Chord = A -- B
    line Reverse = B -- A
    arc Cap = A -- B around O
    circle Hole
    construction line Guide = C -- D
    constrain
        A = (-10, 0)
        B = (10, 0)
        O = origin
        C = (-5, 26)
        D = (5, 26)
        Cap.sweep = 180
        fix Hole = (0, -17) radius 4
";

    #[test]
    fn clicking_dimension_labels_reveals_their_measurement_source() {
        let source = include_str!("../../../examples/rounded-slot.geom").replace(
            "dimensions on",
            "dimension length Top above\n        dimension length Bottom below\n        dimension Left.radius",
        );
        let ctx = egui::Context::default();
        let mut editor = crate::Editor::new(source.clone(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(&source).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 420.0));
        let mut frame = |events| {
            let mut targets = Vec::new();
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let geometry = editor.geometry().unwrap();
                    let canvas = ui.available_rect_before_wrap();
                    let transform = Transform::fit(canvas, geometry, 1.0, Vec2::ZERO);
                    let painter = ui.painter().with_clip_rect(canvas.shrink(1.0));
                    targets =
                        dimension_layout(&painter, geometry, &transform, &Tokens::of(ui.ctx()))
                            .0
                            .into_iter()
                            .map(|drawing| (drawing.id, transform.to_screen(drawing.anchor)))
                            .collect();
                    editor.preview_panel(ui);
                },
            )
            .textures_delta
            .clear();
            let selection =
                CanvasSelection::from_source(&editor.source, editor.current_source_map().unwrap());
            (
                targets,
                editor.source.selected_text(),
                selection
                    .dimensions
                    .into_iter()
                    .map(|item| item.id)
                    .collect::<Vec<_>>(),
            )
        };
        let (targets, _, _) = frame(Vec::new());
        assert_eq!(targets.len(), 3);
        for ((id, pos), expected) in
            targets
                .into_iter()
                .zip(["30", "length Top", "dimension Left.radius"])
        {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), press(true)]);
            let (_, text, selection) = frame(vec![press(false)]);
            assert_eq!(text, expected);
            assert_eq!(selection, [id]);
        }
    }

    #[test]
    fn clicking_strokes_selects_their_declaration_and_cycles_overlaps() {
        let ctx = egui::Context::default();
        let mut editor = crate::Editor::new(SHAPES.into(), None, &ctx);
        let (sketch, source_map) = geomera::parse_with_source_map(SHAPES).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), source_map)),
        );
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 360.0));
        let mut frame = |events| {
            let mut targets = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let geometry = editor.geometry().unwrap();
                    let transform =
                        Transform::fit(ui.available_rect_before_wrap(), geometry, 1.0, Vec2::ZERO);
                    targets = [
                        geometry.points[0].position,
                        Position { x: 5.0, y: 0.0 },
                        geometry.arcs[0].point_at(geometry, 0.5),
                        Position { x: 4.0, y: -17.0 },
                    ]
                    .map(|position| transform.to_screen(position))
                    .to_vec();
                    editor.preview_panel(ui);
                },
            );
            output.textures_delta.clear();
            let labels = output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (targets, editor.source.selected_text(), labels)
        };
        let (targets, _, _) = frame(Vec::new());
        for (target, name) in [
            (targets[0], "A"),
            (targets[1], "Chord"),
            (targets[1], "Reverse"),
            (targets[1], "Chord"),
            (targets[2], "Cap"),
            (targets[3], "Hole"),
        ] {
            let press = |pressed| egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(target), press(true)]);
            assert_eq!(frame(vec![press(false)]).1, name);
            let (_, _, labels) = frame(Vec::new());
            assert!(
                labels
                    .iter()
                    .any(|(text, pos)| text == name && pos.distance(target) < 70.0),
                "expected {name} near {target:?}, drew {labels:?}"
            );
        }
    }

    #[rstest::rstest]
    #[case(0.5, 180.0)]
    #[case(1.0, -180.0)]
    #[case(3.0, 180.0)]
    fn hit_testing_uses_visible_bounded_strokes(#[case] zoom: f32, #[case] sweep: f64) {
        let source = SHAPES.replace("sweep = 180", &format!("sweep = {sweep}"));
        let sketch = geomera::parse(&source).unwrap();
        let mut geometry = geomera::solve(&sketch).geometry.unwrap();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 360.0));
        let transform = Transform::fit(rect, &geometry, zoom, Vec2::ZERO);
        let visible_arc = geometry.arcs[0].point_at(&geometry, 0.5);
        let pick_at =
            |position| entity_candidates(&geometry, &transform, transform.to_screen(position));
        let arc_pointer = transform.to_screen(visible_arc);
        assert_eq!(
            entity_candidates(&geometry, &transform, arc_pointer + Vec2::Y * 4.0),
            [SourceEntity::Arc(0)]
        );
        assert!(entity_candidates(&geometry, &transform, arc_pointer + Vec2::Y * 9.0).is_empty());
        assert!(
            pick_at(Position {
                x: 0.0,
                y: -visible_arc.y
            })
            .is_empty()
        );
        assert!(pick_at(geometry.circles[0].center).is_empty());
        assert!(pick_at(Position { x: 15.0, y: 0.0 }).is_empty());
        assert!(pick_at(Position { x: 0.0, y: 26.0 }).is_empty());

        geometry.render.construction = true;
        let transform = Transform::fit(rect, &geometry, zoom, Vec2::ZERO);
        for x in [-5.0, 0.0, 5.0] {
            assert_eq!(
                entity_candidates(
                    &geometry,
                    &transform,
                    transform.to_screen(Position { x, y: 26.0 }),
                ),
                [SourceEntity::Line(2)]
            );
        }
    }

    #[test]
    fn canvas_click_reports_a_point_only_while_links_are_current() {
        let sketch = geomera::parse(
            "sketch picks
    point A, B
    constrain
        A = origin
        B = (10, 0)
",
        )
        .unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let map = SourceMap::default();
        let ctx = egui::Context::default();
        let mut view = View::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 320.0));
        let mut pointer = Pos2::ZERO;
        let mut frame = |events, interactive: bool| {
            let mut result = None;
            let input = egui::RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                let transform =
                    Transform::fit(ui.available_rect_before_wrap(), &geometry, 1.0, Vec2::ZERO);
                pointer = transform.to_screen(geometry.points[1].position);
                result = view.show(
                    ui,
                    Some(&geometry),
                    &CanvasSelection::default(),
                    interactive.then_some(&map),
                );
            })
            .textures_delta
            .clear();
            (result, pointer)
        };
        let (_, pointer) = frame(Vec::new(), true);
        let press = |pressed| egui::Event::PointerButton {
            pos: pointer,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        frame(vec![egui::Event::PointerMoved(pointer), press(true)], true);
        assert_eq!(
            frame(vec![press(false)], true).0,
            Some(Pick::Entity(SourceEntity::Point(1)))
        );

        frame(vec![press(true)], false);
        assert_eq!(frame(vec![press(false)], false).0, None);
    }

    #[test]
    fn picks_distinct_coincident_identities_without_picking_a_hidden_point() {
        let sketch = geomera::parse(
            "sketch picks
    point A, B
    construction point Hidden
    constrain
        A = origin
        B = A
        Hidden = A
",
        )
        .unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let transform = Transform::fit(
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0)),
            &geometry,
            1.0,
            Vec2::ZERO,
        );
        let pointer = transform.to_screen(geometry.points[0].position);
        let candidates = point_candidates(&geometry, &transform, pointer);
        assert_eq!(candidates, [SourceEntity::Point(0), SourceEntity::Point(1)]);
        let first = pick_entity(&candidates, None);
        assert_eq!(first, Some(SourceEntity::Point(0)));
        let next = pick_entity(&candidates, first);
        assert_eq!(next, Some(SourceEntity::Point(1)));
        assert_eq!(pick_entity(&candidates, next), first);
        assert!(point_candidates(&geometry, &transform, pointer + Vec2::X * 24.0).is_empty());
    }
}
