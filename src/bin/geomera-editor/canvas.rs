mod grid;

pub(super) use grid::GridMode;

use crate::{
    constraint_overlay::{self, Overlay},
    links::CanvasSelection,
    point_drag,
};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2,
};
use egui_pop_core::kit::{Kit, State};
use egui_pop_core::theme::Tokens;
use geomera::{
    Bounds, CurveShape, DimensionDrawing, DimensionId, Geometry, Grid, GridShape, LineStyle,
    Position, SolvedArc, SolvedCurve, SourceEntity, SourceMap,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Entity(SourceEntity),
    Dimension(DimensionId),
    Constraint(usize),
    LockPoint(usize),
    DragPoint {
        point: usize,
        start: Position,
        target: Position,
        precision: point_drag::Precision,
        finished: bool,
    },
    CancelPointDrag,
}

pub(super) struct CanvasFrame {
    response: egui::Response,
    painter: Painter,
    source_revision: u64,
    pub(super) pick: Option<Pick>,
}

pub(super) struct View {
    zoom: f32,
    pan: Vec2,
    pub(super) grid: GridMode,
    pub(super) grid_opacity: u8,
    pub(super) grid_shape: GridShape,
    pub(super) snap_while_dragging: bool,
    pub(super) constraints: Overlay,
    point_gesture: Option<PointGesture>,
    position_menu: Option<(usize, u64, geomera::Position)>,
    camera_bounds: Option<Bounds>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            grid: GridMode::default(),
            grid_opacity: 50,
            grid_shape: GridShape::default(),
            snap_while_dragging: false,
            constraints: Overlay::default(),
            point_gesture: None,
            position_menu: None,
            camera_bounds: None,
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
        self.camera_bounds = None;
    }

    pub(super) fn cancel_point_drag(&mut self, ctx: &egui::Context) {
        if self.point_gesture.take().is_some() {
            ctx.stop_dragging();
        }
    }

    pub(super) fn prepare(
        &mut self,
        ui: &mut egui::Ui,
        geometry: Option<&Geometry>,
        selection: &CanvasSelection<'_>,
        source_map: Option<&SourceMap>,
        source_revision: u64,
    ) -> CanvasFrame {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let pointer = response.hover_pos();
        let picked = self.point_drag(
            ui,
            &response,
            geometry,
            selection,
            source_map,
            source_revision,
        );
        if self.point_gesture.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if picked.is_none() && self.point_gesture.is_none() && response.dragged() {
            self.pan += response.drag_delta();
        }
        if picked.is_none()
            && self.point_gesture.is_none()
            && let Some(point) = pointer
        {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let previous = self.zoom;
                self.zoom_by((scroll * 0.006).exp());
                self.pan +=
                    (point - response.rect.center() - self.pan) * (1.0 - self.zoom / previous);
            }
        }
        CanvasFrame {
            response,
            painter,
            source_revision,
            pick: picked,
        }
    }

    pub(super) fn paint(
        &mut self,
        ui: &mut egui::Ui,
        frame: CanvasFrame,
        geometry: Option<&Geometry>,
        selection: &CanvasSelection<'_>,
        source_map: Option<&SourceMap>,
        released_point: Option<(usize, Position)>,
    ) -> Option<Pick> {
        let CanvasFrame {
            response,
            painter,
            source_revision,
            pick: mut picked,
        } = frame;
        let rect = response.rect;
        let pointer = response.hover_pos();
        let tokens = Tokens::of(ui.ctx());
        let background = tokens.surface.sunken;
        let frame = Kit::of(ui.ctx())
            .editor_frame
            .frame(State::REST, ui.ctx().pixels_per_point());
        painter.rect_filled(rect, frame.corner_radius, background);
        let drawing = painter.with_clip_rect(rect.shrink(frame.stroke.width));
        if let Some(geometry) = geometry {
            let transform = self.point_gesture.as_ref().map_or_else(
                || self.transform(rect, geometry),
                |gesture| gesture.transform,
            );
            let target = match picked {
                Some(Pick::DragPoint { point, target, .. }) => Some((point, target)),
                _ => released_point,
            };
            let grid = self
                .point_gesture
                .as_ref()
                .and_then(|gesture| gesture.snap)
                .or(geometry.grid)
                .or_else(|| transform.adaptive_grid(rect, self.grid_shape));
            let spacing = grid.and_then(|grid| {
                grid::draw_grid(
                    &drawing,
                    rect,
                    &transform,
                    &tokens,
                    self.grid,
                    self.grid_opacity,
                    grid,
                )
            });
            draw_geometry(&drawing, geometry, &transform, &tokens);
            let geomera::DimensionLayout {
                drawings: dimensions,
                hidden: hidden_dimensions,
                diagnostics: dimension_diagnostics,
            } = dimension_layout(&drawing, geometry, &transform, &tokens);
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
                if !target.is_some_and(|(point, _)| entity == SourceEntity::Point(point))
                    && !highlighted.contains(&entity)
                {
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
            let marker =
                constraint_overlay::paint(ui, &drawing, &tokens, &markers, selection.constraint);
            picked = picked.or(marker.map(Pick::Constraint));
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
            if let Some((point, target)) = target
                && let Some(point) = geometry.points.get(point)
            {
                draw_point_selection(&drawing, &tokens, transform.to_screen(target), &point.name);
            }
            if picked.is_none()
                && let Some(map) = source_map
                && let Some(pointer) = response.interact_pointer_pos().or(pointer)
                && markers.iter().all(|marker| !marker.rect.contains(pointer))
            {
                let candidates = entity_candidates(geometry, &transform, pointer);
                let can_drag = draggable_point(&candidates, selection.entity, map).is_some();
                if can_drag && response.hovered() && self.point_gesture.is_none() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                let position_source = match candidates.first() {
                    Some(SourceEntity::Point(point)) => map.point_position(*point),
                    _ => None,
                };
                let ambiguous =
                    position_source.is_some_and(|source| source.x.len() > 1 || source.y.len() > 1);
                if response.secondary_clicked() {
                    self.position_menu = match candidates.first() {
                        Some(SourceEntity::Point(point))
                            if ambiguous || point_drag::can_lock(map, *point) =>
                        {
                            Some((*point, source_revision, geometry.points[*point].position))
                        }
                        _ => None,
                    };
                }
                let drawing = dimension_at(&dimensions, transform.to_world(pointer))
                    .filter(|_| !matches!(candidates.first(), Some(SourceEntity::Point(_))));
                let label = drawing.and_then(|drawing| map.dimension(drawing.id));
                let description = drawing.and_then(DimensionDrawing::label_description);
                if response.clicked_by(egui::PointerButton::Primary) {
                    picked = label
                        .map(|dimension| Pick::Dimension(dimension.id))
                        .or_else(|| pick_entity(&candidates, selection.entity).map(Pick::Entity));
                }
                let message = match (label, candidates.as_slice()) {
                    (_, [SourceEntity::Point(_), ..]) if ambiguous => {
                        Some("Multiple coordinate targets. Right-click to inspect them.")
                    }
                    (_, [SourceEntity::Point(_), ..]) if can_drag => Some("Drag point"),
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
                if let Some(description) = description {
                    response.clone().on_hover_text(description);
                } else if let Some(message) = message {
                    response.clone().on_hover_text(message);
                }
            }
            if picked.is_none()
                && let Some((point, revision, position)) = self.position_menu
                && revision == source_revision
                && geometry
                    .points
                    .get(point)
                    .is_some_and(|point| point.position == position)
                && let Some(map) = source_map
            {
                let menu = egui::Popup::context_menu(&response).show(|ui| {
                    if point_drag::can_lock(map, point) && ui.button("Lock point here").clicked() {
                        ui.close();
                        return Some(Pick::LockPoint(point));
                    }
                    if let Some(position) = map.point_position(point) {
                        for (axis, targets) in [("X", &position.x), ("Y", &position.y)] {
                            if targets.len() > 1 {
                                ui.strong(format!("Competing {axis} targets"));
                                for target in targets {
                                    let row = target.statement.line;
                                    if ui
                                        .button(format!("{:02}: {axis} coordinate", row + 1))
                                        .clicked()
                                    {
                                        ui.close();
                                        return Some(Pick::Constraint(row));
                                    }
                                }
                            }
                        }
                    }
                    None
                });
                picked = menu.and_then(|menu| menu.inner);
            }
            let snapping = self.snap_while_dragging
                || self
                    .point_gesture
                    .as_ref()
                    .is_some_and(|gesture| gesture.snap.is_some());
            let grid_legend = spacing
                .or_else(|| grid.filter(|_| snapping).map(Grid::spacing))
                .map(|spacing| {
                    let label = if snapping { "Snap" } else { "Grid" };
                    let spacing = if geometry.grid.is_some() {
                        spacing.to_string()
                    } else {
                        readable_number(spacing)
                    };
                    format!("{label} {spacing} {}", geometry.units)
                });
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
            let snap_notice = self
                .point_gesture
                .as_ref()
                .filter(|gesture| gesture.snap_blocked)
                .map(|_| "No grid sites on the fixed coordinate".to_owned());
            let placement_notice = match dimension_diagnostics.as_slice() {
                [] => None,
                [diagnostic] => Some(diagnostic.to_string()),
                [first, others @ ..] => Some(format!("{first} (+{})", others.len())),
            };
            let legend = grid_legend
                .into_iter()
                .chain(snap_notice)
                .chain(dimension_notice)
                .chain(placement_notice)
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
            if let Some(Pick::DragPoint { target, .. }) = picked {
                let target = transform.to_screen(target);
                drawing.circle_stroke(target, 8.0, Stroke::new(1.0, tokens.text.strong));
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

    #[cfg(test)]
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        geometry: Option<&Geometry>,
        selection: &CanvasSelection<'_>,
        source_map: Option<&SourceMap>,
        source_revision: u64,
        released_point: Option<(usize, Position)>,
    ) -> Option<Pick> {
        let frame = self.prepare(ui, geometry, selection, source_map, source_revision);
        self.paint(ui, frame, geometry, selection, source_map, released_point)
    }

    fn point_drag(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        geometry: Option<&Geometry>,
        selection: &CanvasSelection<'_>,
        source_map: Option<&SourceMap>,
        source_revision: u64,
    ) -> Option<Pick> {
        if self
            .point_gesture
            .as_ref()
            .is_some_and(|gesture| gesture.revision != source_revision)
        {
            self.cancel_point_drag(ui.ctx());
            return Some(Pick::CancelPointDrag);
        }
        let button = egui::PointerButton::Primary;
        let click_distance = ui
            .ctx()
            .options(|options| options.input_options.max_click_dist);
        // egui does not report a drag if the press and release arrive in one frame.
        let quick_press = ui
            .input(|input| {
                if !(input.pointer.button_pressed(button) && input.pointer.button_released(button))
                {
                    return None;
                }
                let release = input.pointer.interact_pos()?;
                input.events.iter().find_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button: pressed_button,
                        pressed: true,
                        ..
                    } if *pressed_button == button
                        && response.interact_rect.contains(*pos)
                        && pos.distance(release) > click_distance =>
                    {
                        Some(*pos)
                    }
                    _ => None,
                })
            })
            .filter(|press| ui.ctx().layer_id_at(*press) == Some(response.layer_id));
        if self.point_gesture.is_none()
            && let (Some(geometry), Some(map), Some(press)) = (
                geometry,
                source_map,
                quick_press.or_else(|| {
                    response
                        .drag_started_by(button)
                        .then(|| ui.input(|input| input.pointer.press_origin()))
                        .flatten()
                }),
            )
        {
            let transform = self.transform(response.rect, geometry);
            let candidates = point_candidates(geometry, &transform, press);
            // At coincident handles, use the point already selected, or the closest
            // handle in the same order used for a normal click.
            if let Some((point, axes)) = draggable_point(&candidates, selection.entity, map) {
                let start = geometry.points[point].position;
                self.point_gesture = Some(PointGesture {
                    point,
                    revision: source_revision,
                    press,
                    start,
                    target: start,
                    axes,
                    moved: false,
                    transform,
                    snap: (self.snap_while_dragging || map.is_grid_point(point))
                        .then(|| {
                            geometry
                                .grid
                                .or_else(|| transform.adaptive_grid(response.rect, self.grid_shape))
                        })
                        .flatten(),
                    snap_blocked: false,
                    bounds: self
                        .camera_bounds
                        .unwrap_or_else(|| geomera::view_bounds(geometry)),
                });
            }
        }
        let gesture = self.point_gesture.as_mut()?;
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.cancel_point_drag(ui.ctx());
            return Some(Pick::CancelPointDrag);
        }
        let finished = response.drag_stopped_by(button) || quick_press.is_some();
        if !finished && !ui.input(|input| input.pointer.button_down(button)) {
            self.cancel_point_drag(ui.ctx());
            return Some(Pick::CancelPointDrag);
        }
        // The response may lose its pointer position on release. The input still
        // carries the final position for the gesture we already own.
        if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
            let delta = pointer - gesture.press;
            let mut requested = gesture.start;
            if gesture.axes[0] {
                requested.x += f64::from(delta.x) / gesture.transform.scale;
            }
            if gesture.axes[1] {
                requested.y -= f64::from(delta.y) / gesture.transform.scale;
            }
            if let Some(grid) = gesture
                .snap
                .filter(|_| gesture.moved || requested != gesture.start)
            {
                let site = grid.nearest(requested, gesture.axes);
                gesture.snap_blocked = site.is_none();
                if let Some(site) = site {
                    gesture.target = site;
                }
            } else {
                gesture.snap_blocked = false;
                gesture.target = requested;
            }
        }
        gesture.moved |= gesture.target != gesture.start;
        let pick = gesture.moved.then_some(Pick::DragPoint {
            point: gesture.point,
            start: gesture.start,
            target: gesture.target,
            precision: if let Some(grid) = gesture.snap {
                point_drag::Precision::Grid(
                    (10.0 - grid.spacing().log10().floor()).clamp(0.0, 24.0) as usize,
                )
            } else {
                point_drag::Precision::Pointer(
                    (gesture.transform.scale * 10.0)
                        .log10()
                        .ceil()
                        .clamp(0.0, 12.0) as usize,
                )
            },
            finished,
        });
        if finished {
            if gesture.moved {
                self.camera_bounds = Some(gesture.bounds);
            }
            self.point_gesture = None;
        }
        pick
    }

    fn transform(&self, rect: Rect, geometry: &Geometry) -> Transform {
        match self.camera_bounds {
            Some(bounds) => Transform::from_bounds(rect, bounds, self.zoom, self.pan),
            None => Transform::fit(rect, geometry, self.zoom, self.pan),
        }
    }
}

fn draggable_point(
    candidates: &[SourceEntity],
    selected: Option<SourceEntity>,
    map: &SourceMap,
) -> Option<(usize, [bool; 2])> {
    let resolve = |entity| match entity {
        SourceEntity::Point(point) => {
            let axes = point_drag::editable_axes(map, point);
            axes.contains(&true).then_some((point, axes))
        }
        _ => None,
    };
    selected
        .filter(|entity| candidates.contains(entity))
        .and_then(resolve)
        .or_else(|| candidates.iter().copied().find_map(resolve))
}

struct PointGesture {
    point: usize,
    revision: u64,
    press: Pos2,
    start: Position,
    target: Position,
    axes: [bool; 2],
    moved: bool,
    transform: Transform,
    snap: Option<Grid>,
    snap_blocked: bool,
    bounds: Bounds,
}

#[derive(Clone, Copy)]
struct Transform {
    screen_center: Pos2,
    world_center: Position,
    scale: f64,
}

impl Transform {
    fn fit(rect: Rect, geometry: &Geometry, zoom: f32, pan: Vec2) -> Self {
        Self::from_bounds(rect, geomera::view_bounds(geometry), zoom, pan)
    }

    fn from_bounds(rect: Rect, bounds: Bounds, zoom: f32, pan: Vec2) -> Self {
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

    fn to_screen(self, point: Position) -> Pos2 {
        Pos2::new(
            self.screen_center.x + ((point.x - self.world_center.x) * self.scale) as f32,
            self.screen_center.y - ((point.y - self.world_center.y) * self.scale) as f32,
        )
    }

    fn to_world(self, point: Pos2) -> Position {
        Position {
            x: self.world_center.x + f64::from(point.x - self.screen_center.x) / self.scale,
            y: self.world_center.y - f64::from(point.y - self.screen_center.y) / self.scale,
        }
    }

    fn visible_magnitude(self, rect: Rect) -> f64 {
        [rect.left_bottom(), rect.right_top()]
            .map(|corner| self.to_world(corner))
            .into_iter()
            .map(|point| point.x.abs().max(point.y.abs()))
            .fold(0.0_f64, f64::max)
    }

    fn adaptive_grid(self, rect: Rect, shape: GridShape) -> Option<Grid> {
        grid::adaptive(shape, self.scale, self.visible_magnitude(rect))
    }
}

fn draw_geometry(painter: &Painter, geometry: &Geometry, transform: &Transform, tokens: &Tokens) {
    let outline = Stroke::new(2.0, tokens.accent.default);
    let guide = Stroke::new(1.25, tokens.text.muted);
    let hatch = Stroke::new(1.0, tokens.text.muted.gamma_multiply(0.7));
    for segment in geomera::hatch_strokes(geometry, 3.0 / transform.scale) {
        painter.line_segment(segment.map(|point| transform.to_screen(point)), hatch);
    }
    for segment in geomera::drafting_segments(geometry, 18.0 / transform.scale) {
        painter.line_segment(segment.map(|point| transform.to_screen(point)), guide);
    }
    let cut_color = tokens.text.strong;
    let cut_stroke = Stroke::new(1.75, cut_color);
    for cut in geomera::cutting_plane_drawings(geometry, 12.0 / transform.scale, |label| {
        let galley = painter.layout_no_wrap(label.into(), FontId::monospace(12.0), cut_color);
        let size = galley.size() + Vec2::new(8.0, 4.0);
        (
            f64::from(size.x) / transform.scale,
            f64::from(size.y) / transform.scale,
        )
    }) {
        for stroke in cut.strokes {
            painter.line_segment(stroke.map(|point| transform.to_screen(point)), cut_stroke);
        }
        for anchor in cut.label_positions {
            draw_label(
                painter,
                transform.to_screen(anchor),
                Align2::CENTER_CENTER,
                cut.label,
                cut_color,
                tokens.surface.sunken,
                tokens.radius.widget,
            );
        }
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
    for (index, circle) in geometry
        .circles
        .iter()
        .enumerate()
        .filter(|(_, circle)| visible(geometry, circle.construction))
    {
        let center = transform.to_screen(circle.center);
        painter.circle_stroke(
            center,
            (circle.radius * transform.scale) as f32,
            stroke(circle.construction),
        );
        if geometry.render.dimensions
            && !circle.construction
            && !geometry
                .drafting_annotations
                .iter()
                .any(|mark| mark.centered_entity() == Some(SourceEntity::Circle(index)))
        {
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
    for curve in geometry
        .curves
        .iter()
        .filter(|curve| visible(geometry, curve.construction))
    {
        if !parametric_screen_bounds(curve, transform)
            .expand(outline.width)
            .intersects(painter.clip_rect())
        {
            continue;
        }
        let points = parametric_screen_points(curve, transform);
        if curve.construction {
            painter.extend(egui::Shape::dashed_line(&points, guide, 5.0, 4.0));
        } else {
            painter.add(egui::Shape::line(points, outline));
            if let Some(endpoints) = curve.endpoints {
                for endpoint in endpoints {
                    painter.circle_filled(
                        transform.to_screen(geometry.points[endpoint].position),
                        2.75,
                        outline.color,
                    );
                }
            }
        }
    }
    for (point, isolated) in geometry
        .points
        .iter()
        .zip(geomera::isolated_point_mask(geometry))
    {
        if isolated {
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
) -> geomera::DimensionLayout {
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
    geomera::preview_dimension_layout(geometry, 12.0 / transform.scale, viewport, |label| {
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

fn dimension_at(layout: &[DimensionDrawing], point: Position) -> Option<&DimensionDrawing> {
    layout.iter().find(|drawing| {
        let bounds = drawing.label_bounds;
        (bounds.min.x..=bounds.max.x).contains(&point.x)
            && (bounds.min.y..=bounds.max.y).contains(&point.y)
    })
}

fn arc_screen_points(geometry: &Geometry, arc: &SolvedArc, transform: &Transform) -> Vec<Pos2> {
    screen_curve(arc.radius, arc.sweep, transform, |t| {
        arc.point_at(geometry, t)
    })
}

fn parametric_screen_points(curve: &SolvedCurve, transform: &Transform) -> Vec<Pos2> {
    curve
        .polyline(0.15 / transform.scale)
        .into_iter()
        .map(|point| transform.to_screen(point))
        .collect()
}

fn parametric_screen_bounds(curve: &SolvedCurve, transform: &Transform) -> Rect {
    if let CurveShape::Spline { controls, .. } = &curve.shape {
        // Positive weights keep every spline span inside the control hull.
        // Use that enclosure for the picking and painting prefilters.
        return controls.iter().fold(Rect::NOTHING, |mut rect, &point| {
            rect.extend_with(transform.to_screen(point));
            rect
        });
    }
    let bounds = curve.bounds();
    Rect::from_two_pos(
        transform.to_screen(bounds.min),
        transform.to_screen(bounds.max),
    )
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
            add(
                SourceEntity::Line(index),
                segment_distance(pointer, start, end),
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
    for (index, curve) in geometry.curves.iter().enumerate() {
        if !visible(geometry, curve.construction) {
            continue;
        }
        let screen = parametric_screen_bounds(curve, transform);
        if screen.expand(STROKE_TOLERANCE).contains(pointer) {
            let distance = parametric_screen_points(curve, transform)
                .windows(2)
                .map(|segment| segment_distance(pointer, segment[0], segment[1]))
                .fold(f32::INFINITY, f32::min);
            add(SourceEntity::Curve(index), distance);
        }
    }
    hits.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    hits.into_iter().map(|(entity, _)| entity).collect()
}

fn segment_distance(pointer: Pos2, start: Pos2, end: Pos2) -> f32 {
    let edge = end - start;
    let fraction =
        ((pointer - start).dot(edge) / edge.length_sq().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    pointer.distance(start + edge * fraction)
}

fn visible(geometry: &Geometry, construction: bool) -> bool {
    geometry.render.construction || !construction
}

fn point_candidates(
    geometry: &Geometry,
    transform: &Transform,
    pointer: Pos2,
) -> Vec<SourceEntity> {
    let mut visible_points = geomera::isolated_point_mask(geometry);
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
    for curve in &geometry.curves {
        if !curve.construction
            && let Some([start, end]) = curve.endpoints
        {
            visible_points[start] = true;
            visible_points[end] = true;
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

fn draw_point_selection(painter: &Painter, tokens: &Tokens, position: Pos2, name: &str) {
    let color = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    painter.circle_stroke(position, 6.0, Stroke::new(2.0, color));
    draw_label(
        painter,
        position + Vec2::new(9.0, -9.0),
        Align2::LEFT_BOTTOM,
        name,
        color,
        tokens.surface.sunken,
        tokens.radius.widget,
    );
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
                draw_point_selection(
                    painter,
                    tokens,
                    transform.to_screen(point.position),
                    &point.name,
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
        SourceEntity::Curve(index) => {
            if let Some(curve) = geometry.curves.get(index) {
                painter.add(egui::Shape::line(
                    parametric_screen_points(curve, transform),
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
        SourceEntity::Curve(index) => &geometry.curves[index].name,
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
    fn fit_resets_the_transform_and_preserves_grid_settings() {
        let mut view = View {
            zoom: 2.0,
            pan: Vec2::new(20.0, 30.0),
            grid: GridMode::Points,
            grid_opacity: 35,
            grid_shape: GridShape::Hexagonal,
            snap_while_dragging: true,
            ..View::default()
        };
        view.fit();
        assert_eq!(view.zoom_percent(), 100);
        assert_eq!(view.pan, Vec2::ZERO);
        assert!(view.grid == GridMode::Points);
        assert_eq!(view.grid_opacity, 35);
        assert_eq!(view.grid_shape, GridShape::Hexagonal);
        assert!(view.snap_while_dragging);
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
        Hole = (0, -17) radius 4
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
                            .drawings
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
    #[case(false, false, false, None, "")]
    #[case(true, false, false, None, "")]
    #[case(false, true, false, None, "")]
    #[case(false, false, true, None, "")]
    #[case(false, false, false, Some(GridShape::Square), "")]
    #[case(true, false, false, Some(GridShape::Triangular), "")]
    #[case(false, false, false, Some(GridShape::Triangular), "")]
    #[case(false, false, false, Some(GridShape::Hexagonal), "")]
    #[case(
        false,
        false,
        false,
        Some(GridShape::Square),
        "    grid 3.25 triangular\n"
    )]
    #[case(
        false,
        false,
        false,
        Some(GridShape::Square),
        "    grid 4.25 hexagonal\n"
    )]
    fn dragging_a_point_updates_provisional_source_then_commits_or_cancels(
        #[case] cancel: bool,
        #[case] one_frame: bool,
        #[case] replace_source: bool,
        #[case] snap: Option<GridShape>,
        #[case] grid_declaration: &str,
    ) {
        let source = format!(
            "sketch drag
{grid_declaration}    point A, B
    line AB = A -- B
    constrain
        A = (5, 10) # preserve this comment
        B = (30, 30)
"
        );
        let source = source.as_str();
        let ctx = egui::Context::default();
        let mut editor = crate::Editor::new(source.into(), None, &ctx);
        let (sketch, map) = geomera::parse_with_source_map(source).unwrap();
        editor.publish_preview(
            editor.source.version(),
            Ok((geomera::solve(&sketch).into(), map)),
        );
        editor.pending = false;
        if let Some(shape) = snap {
            editor.view.grid_shape = shape;
            editor.view.snap_while_dragging = true;
            editor.view.grid = GridMode::Off;
        }
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 620.0));
        let frame = |editor: &mut crate::Editor, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ui| {
                    editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let initial = frame(&mut editor, Vec::new());
        let canvas = initial
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(frame)
                    if frame.rect.left() > 400.0
                        && frame.rect.height() > 300.0
                        && frame.stroke.width > 0.0 =>
                {
                    Some(frame.rect)
                }
                _ => None,
            })
            .unwrap();
        let geometry = editor.geometry().unwrap();
        let declared_grid = geometry.grid;
        let transform = Transform::fit(canvas, geometry, 1.0, Vec2::ZERO);
        let snapped = |x, y| {
            snap.and_then(|shape| {
                declared_grid
                    .or_else(|| transform.adaptive_grid(canvas, shape))
                    .and_then(|grid| grid.nearest(Position { x, y }, [true; 2]))
            })
            .unwrap_or(Position { x, y })
        };
        let check_source_position = |text: &str, expected: Position| {
            assert!(text.contains("# preserve this comment"));
            let sketch = geomera::parse(text).unwrap();
            let geometry = geomera::solve(&sketch).geometry.unwrap();
            let actual = geometry.points[0].position;
            assert!(
                (actual.x - expected.x).hypot(actual.y - expected.y) < 1e-7,
                "{actual:?} vs {expected:?}"
            );
        };
        let at = |x, y| transform.to_screen(Position { x, y });
        // Keep the synthetic pointer away from ties that can move across
        // a cell boundary when egui converts the screen position to f32.
        let drag_at = |x, y| {
            let margin = if snap.is_some() { 0.25 } else { 0.0 };
            (at(x + margin, y + margin), snapped(x + margin, y + margin))
        };
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let start = at(5.0, 10.0);
        let (release, release_target) =
            if snap == Some(GridShape::Square) && declared_grid.is_none() {
                // An active snapped drag stays snapped when returning to an
                // off-grid press position.
                (start, snapped(5.0, 10.0))
            } else {
                drag_at(-3.0, 22.0)
            };
        if one_frame {
            frame(
                &mut editor,
                vec![
                    egui::Event::PointerMoved(start),
                    press(start, true),
                    egui::Event::PointerMoved(release),
                    press(release, false),
                ],
            );
            assert!(editor.drag.is_none());
            assert_eq!(editor.source.text(), source.replace("(5, 10)", "(-3, 22)"));
            return;
        }
        frame(
            &mut editor,
            vec![egui::Event::PointerMoved(start), press(start, true)],
        );
        for _ in 0..60 {
            frame(&mut editor, Vec::new());
        }
        assert!(
            editor.view.point_gesture.is_some(),
            "holding the button arms the gesture"
        );
        assert!(
            editor.drag.is_none(),
            "holding still does not allocate a draft"
        );
        assert!(editor.worker.is_none());
        assert!(!editor.pending);
        if replace_source {
            let replacement = source.replace("(5, 10)", "(8, 14)");
            let revision = editor.source.set_text(None, &replacement, "test").unwrap();
            let (sketch, map) = geomera::parse_with_source_map(&replacement).unwrap();
            editor.publish_preview(revision, Ok((geomera::solve(&sketch).into(), map)));
            frame(&mut editor, vec![egui::Event::PointerMoved(release)]);
            frame(&mut editor, vec![press(release, false)]);
            assert!(editor.drag.is_none());
            assert!(editor.view.point_gesture.is_none());
            assert_eq!(editor.source.text(), replacement);
            return;
        }
        let (pointer, site) = drag_at(12.0, -5.0);
        frame(&mut editor, vec![egui::Event::PointerMoved(pointer)]);
        assert_eq!(editor.source.text(), source);
        let draft = &editor.drag.as_ref().unwrap().edit.draft;
        check_source_position(&draft.text(), site);
        if snap.is_some() {
            let revision = draft.version();
            frame(
                &mut editor,
                vec![egui::Event::PointerMoved(at(site.x, site.y))],
            );
            assert_eq!(editor.drag.as_ref().unwrap().edit.draft.version(), revision);
            editor.view.zoom_by(2.0);
        }
        let (end, end_target) = drag_at(-2.0, 21.0);
        frame(&mut editor, vec![egui::Event::PointerMoved(end)]);
        check_source_position(&editor.drag.as_ref().unwrap().edit.draft.text(), end_target);
        if cancel {
            frame(
                &mut editor,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        frame(&mut editor, vec![press(release, false)]);
        assert!(editor.drag.is_none());
        if cancel {
            assert_eq!(editor.source.text(), source);
        } else {
            let edited = editor.source.text();
            check_source_position(&edited, release_target);
            assert!(editor.pending);
            let moved = geomera::solve(&geomera::parse(&edited).unwrap())
                .geometry
                .unwrap();
            let camera = editor.view.transform(canvas, &moved);
            if snap.is_none() {
                assert!(camera.to_screen(moved.points[0].position).distance(release) < 0.1);
            }
            editor.source.undo(None, "test").unwrap().unwrap();
            assert_eq!(editor.source.text(), source);
            editor.source.redo(None, "test").unwrap().unwrap();
            assert_eq!(editor.source.text(), edited);
            editor.source.undo(None, "test").unwrap().unwrap();
        }
        assert!(!editor.source.can_undo());
    }

    #[test]
    fn conic_point_target_is_painted_while_geometry_is_still_pending() {
        let source = include_str!("../../../examples/elliptic-trim.geom");
        let (sketch, map) = geomera::parse_with_source_map(source).unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let ctx = egui::Context::default();
        let mut view = View::default();
        let mut frame = |events: Vec<egui::Event>, released| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 640.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    view.show(
                        ui,
                        Some(&geometry),
                        &CanvasSelection::default(),
                        Some(&map),
                        0,
                        released,
                    );
                },
            );
            output.textures_delta.clear();
            output
        };
        let press = |pos| egui::Event::PointerButton {
            pos,
            pressed: true,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        // Retrieve the viewport transform without holding a borrow across frames.
        let (from, to) = {
            let output = frame(Vec::new(), None);
            let rect = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(shape)
                        if shape.rect.width() > 700.0 && shape.stroke.width > 0.0 =>
                    {
                        Some(shape.rect)
                    }
                    _ => None,
                })
                .unwrap();
            let transform = Transform::fit(rect, &geometry, 1.0, Vec2::ZERO);
            (
                transform.to_screen(geometry.points[2].position),
                transform.to_screen(Position { x: 0.0, y: 2.5 }),
            )
        };
        frame(vec![egui::Event::PointerMoved(from), press(from)], None);
        let pointer = to + Vec2::new(3.0, 0.0);
        let output = frame(vec![egui::Event::PointerMoved(pointer)], None);
        assert!(output.shapes.iter().any(|item| {
            matches!(&item.shape, egui::Shape::Circle(circle) if circle.radius == 6.0 && circle.center.distance(to) < 0.1)
        }));
        assert_eq!(geometry.points[2].position, Position { x: 0.0, y: 2.0 });
    }

    #[test]
    fn a_hard_grid_drag_reaches_the_site_without_enabling_ui_snap() {
        let source = "sketch lattice
    grid 0.5
    point A, B
    line Rail = A -- B
    constrain
        A = origin
        B.x = 4
        horizontal Rail
        snap B";
        let (sketch, map) = geomera::parse_with_source_map(source).unwrap();
        let geometry = geomera::solve(&sketch).geometry.unwrap();
        let ctx = egui::Context::default();
        let mut view = View::default();
        let mut frame = |events| {
            let mut rect = Rect::NOTHING;
            let mut pick = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 640.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    rect = ui.available_rect_before_wrap();
                    pick = view.show(
                        ui,
                        Some(&geometry),
                        &CanvasSelection::default(),
                        Some(&map),
                        0,
                        None,
                    );
                },
            );
            output.textures_delta.clear();
            (rect, pick)
        };
        let (rect, _) = frame(Vec::new());
        let transform = Transform::fit(rect, &geometry, 1.0, Vec2::ZERO);
        let start = transform.to_screen(geometry.points[1].position);
        frame(vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                pressed: true,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let (_, pick) = frame(vec![egui::Event::PointerMoved(
            transform.to_screen(Position { x: 5.29, y: 0.12 }),
        )]);
        assert!(matches!(
            pick,
            Some(Pick::DragPoint {
                target: Position { x: 5.5, y: 0.0 },
                precision: point_drag::Precision::Grid(_),
                ..
            })
        ));
    }

    #[test]
    fn a_driven_ellipse_drag_paints_the_curve_and_hatches_after_the_worker_reply() {
        let source = include_str!("../../../examples/elliptic-trim.geom");
        let (sketch, mut map) = geomera::parse_with_source_map(source).unwrap();
        let ctx = egui::Context::default();
        let mut editor = crate::Editor::new(source.to_owned(), None, &ctx);
        let initial = editor.preview_solver.solve(sketch);
        editor.preview_solver.populate_source_mobility(&mut map);
        editor.publish_preview(editor.source.version(), Ok((initial.clone(), map)));
        editor.pending = false;
        let frame = |editor: &mut crate::Editor, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 620.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let baseline = frame(&mut editor, Vec::new());
        let rect = baseline
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Rect(shape)
                    if shape.rect.left() > 400.0
                        && shape.rect.height() > 300.0
                        && shape.stroke.width > 0.0 =>
                {
                    Some(shape.rect)
                }
                _ => None,
            })
            .unwrap();
        let original = initial.geometry.as_ref().unwrap();
        let transform = Transform::fit(rect, original, 1.0, Vec2::ZERO);
        let from = transform.to_screen(original.points[2].position);
        let target = Position { x: 0.0, y: 2.8 };
        let to = transform.to_screen(target) + Vec2::new(3.0, 0.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &mut editor,
            vec![egui::Event::PointerMoved(from), press(from, true)],
        );
        frame(&mut editor, vec![egui::Event::PointerMoved(to)]);
        assert!(editor.worker.is_none());
        let drag = editor.drag.as_ref().unwrap();
        assert!(drag.pending);
        assert!(drag.drawable.is_none());
        editor.start_preview(&ctx);
        let worker = editor.worker.take().unwrap();
        let (result, solver) = worker
            .result
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        editor.preview_solver = solver;
        editor.accept_output(worker.request, result.unwrap());
        let output = frame(&mut editor, Vec::new());
        let drag = editor.drag.as_ref().unwrap();
        assert!(!drag.pending);
        let (report, branch) = drag.drawable.as_ref().unwrap();
        let geometry = report.branch_geometry(*branch).unwrap();
        assert_eq!(geometry.points[2].position, target);
        assert!(
            (geometry.curves[1].point_at(0.5).y - target.y * std::f64::consts::FRAC_1_SQRT_2).abs()
                < 1e-12
        );

        let curve = parametric_screen_points(&geometry.curves[1], &transform);
        assert!(output.shapes.iter().any(|item| {
            matches!(&item.shape, egui::Shape::Path(path) if path.points == curve)
        }));
        let hatches = geomera::hatch_strokes(geometry, 3.0 / transform.scale);
        let last = hatches.last().unwrap().map(|p| transform.to_screen(p));
        assert!(output.shapes.iter().any(|item| {
            matches!(&item.shape, egui::Shape::LineSegment { points, .. } if points == &last)
        }));
        assert_eq!(editor.source.text(), source);
        frame(&mut editor, vec![press(to, false)]);
        assert!(!editor.pending);
        assert_eq!(
            editor.current_geometry().unwrap().points[2].position,
            target
        );
    }

    #[rstest::rstest]
    #[case("", "origin", "", false, false)]
    #[case("    grid 5 triangular\n", "origin", "", true, false)]
    #[case("    grid 5 hexagonal\n", "(0, 1)", "", true, true)]
    #[case("    grid 5 hexagonal\n", "origin", "        snap B\n", false, false)]
    fn inferred_point_drag_respects_the_fixed_axis_and_both_snap_modes(
        #[case] grid: &str,
        #[case] anchor: &str,
        #[case] hard_snap: &str,
        #[case] snap_while_dragging: bool,
        #[case] blocked: bool,
    ) {
        let source = format!(
            "sketch guide\n{grid}    point A, B\n    line AB = A -- B\n    constrain\n        A = {anchor}\n        horizontal AB\n{hard_snap}"
        );
        let source = source.as_str();
        let ctx = egui::Context::default();
        let mut editor = crate::Editor::new(source.into(), None, &ctx);
        editor.view.grid = GridMode::Off;
        editor.view.snap_while_dragging = snap_while_dragging;
        let (sketch, mut map) = geomera::parse_with_source_map(source).unwrap();
        let mut solver = geomera::PreviewSolver::default();
        let report = solver.solve(sketch);
        solver.populate_source_mobility(&mut map);
        assert_eq!(map.point_mobility(0), [false, false]);
        if hard_snap.is_empty() {
            assert_eq!(map.point_mobility(1), [true, false]);
        } else {
            assert_eq!(map.point_mobility(1), [false, false]);
        }
        editor.publish_preview(editor.source.version(), Ok((report, map)));
        editor.pending = false;
        let frame = |editor: &mut crate::Editor, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 620.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    editor.show_workspace(ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let canvas = frame(&mut editor, Vec::new())
            .shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                egui::Shape::Rect(frame)
                    if frame.rect.left() > 400.0
                        && frame.rect.height() > 300.0
                        && frame.stroke.width > 0.0 =>
                {
                    Some(frame.rect)
                }
                _ => None,
            })
            .unwrap();
        let geometry = editor.geometry().unwrap();
        let transform = Transform::fit(canvas, geometry, 1.0, Vec2::ZERO);
        let fixed = transform.to_screen(geometry.points[0].position);
        let start = transform.to_screen(geometry.points[1].position);
        let start_on_grid = geometry
            .grid
            .is_some_and(|grid| grid.contains(geometry.points[1].position));
        let end = start.lerp(fixed, 0.3) - Vec2::new(0.0, 35.0);
        let hover = |editor: &mut crate::Editor, pos| {
            frame(editor, vec![egui::Event::PointerMoved(pos)])
                .platform_output
                .cursor_icon
        };
        if anchor == "origin" {
            assert_ne!(hover(&mut editor, fixed), egui::CursorIcon::Grab);
        }
        if !hard_snap.is_empty() {
            assert_ne!(hover(&mut editor, start), egui::CursorIcon::Grab);
            assert!(start_on_grid);
            return;
        }
        assert_eq!(hover(&mut editor, start), egui::CursorIcon::Grab);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut editor, vec![press(start, true)]);
        assert_eq!(hover(&mut editor, end), egui::CursorIcon::Grabbing);
        assert_eq!(editor.source.text(), source);
        if blocked {
            assert!(editor.view.point_gesture.as_ref().unwrap().snap_blocked);
            assert!(editor.drag.is_none());
            assert!(editor.worker.is_none());
            frame(&mut editor, vec![press(end, false)]);
            assert_eq!(editor.source.text(), source);
            return;
        }
        frame(&mut editor, vec![press(end, false)]);
        let updated = editor.source.text();
        assert!(updated.contains("prefer B.x = "), "{updated}");
        assert!(!updated.contains("prefer B.y"));
        let geometry = geomera::solve(&geomera::parse(&updated).unwrap())
            .geometry
            .unwrap();
        assert!(geometry.points[1].position.y.abs() < 1e-8);
        if snap_while_dragging {
            assert!(geometry.grid.unwrap().contains(geometry.points[1].position));
        } else {
            assert!((transform.to_screen(geometry.points[1].position).x - end.x).abs() < 1.0);
        }
        editor.source.undo(None, "test").unwrap().unwrap();
        assert_eq!(editor.source.text(), source);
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
                    0,
                    None,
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

    #[test]
    fn picking_a_trimmed_ellipse_uses_its_visible_sweep() {
        use std::f64::consts::FRAC_PI_2;

        let sketch = geomera::parse("sketch curve_pick\n    point A, B").unwrap();
        let mut geometry = geomera::solve(&sketch).geometry.unwrap();
        let trim = SolvedCurve {
            name: "Trim".into(),
            construction: false,
            endpoints: Some([0, 1]),
            shape: CurveShape::Ellipse {
                center: Position { x: 0.0, y: 0.0 },
                major: Position { x: 4.0, y: 0.0 },
                minor: Position { x: 0.0, y: 2.0 },
                start: 0.0,
                sweep: FRAC_PI_2,
            },
        };
        geometry.points[0].position = trim.point_at(0.0);
        geometry.points[1].position = trim.point_at(1.0);
        geometry.curves.push(trim);
        let transform = Transform::fit(
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0)),
            &geometry,
            1.0,
            Vec2::ZERO,
        );
        let midpoint = geometry.curves[0].point_at(0.5);
        let pointer = transform.to_screen(midpoint);
        assert_eq!(
            entity_candidates(&geometry, &transform, pointer),
            [SourceEntity::Curve(0)],
        );
        let missing = transform.to_screen(Position {
            x: -midpoint.x,
            y: midpoint.y,
        });
        assert!(entity_candidates(&geometry, &transform, missing).is_empty());
        geometry.curves[0].construction = true;
        assert!(entity_candidates(&geometry, &transform, pointer).is_empty());
        geometry.render.construction = true;
        assert_eq!(
            entity_candidates(&geometry, &transform, pointer),
            [SourceEntity::Curve(0)],
        );
    }

    #[test]
    fn picks_each_visible_parametric_trim() {
        let sketch = geomera::parse(
            "sketch curved_edges\n    construction point A, B, C, D, E, F\n    constrain\n        A = (-2, 1)\n        B = (2, 1)\n        C = (10, -2)\n        D = (10, 2)\n        E = (2, 6)\n        F = (0, 8)",
        )
        .unwrap();
        let mut geometry = geomera::solve(&sketch).geometry.unwrap();
        let parabola = SolvedCurve {
            name: "Parabola".into(),
            construction: false,
            endpoints: Some([0, 1]),
            shape: CurveShape::Parabola {
                vertex: Position { x: 0.0, y: 0.0 },
                tangent: Position { x: 1.0, y: 0.0 },
                quadratic: Position { x: 0.0, y: 0.25 },
                start: -2.0,
                end: 2.0,
            },
        };
        let end = 1.0_f64.asinh();
        let hyperbola = SolvedCurve {
            name: "Hyperbola".into(),
            construction: false,
            endpoints: Some([2, 3]),
            shape: CurveShape::Hyperbola {
                center: Position {
                    x: 10.0 - 3.0 * 2.0_f64.sqrt(),
                    y: 0.0,
                },
                transverse: Position { x: 3.0, y: 0.0 },
                conjugate: Position { x: 0.0, y: 2.0 },
                start: -end,
                end,
            },
        };
        let spline = SolvedCurve {
            name: "Spline".into(),
            construction: false,
            endpoints: Some([4, 5]),
            shape: CurveShape::Spline {
                degree: 2,
                controls: vec![
                    Position { x: 2.0, y: 6.0 },
                    Position { x: 2.0, y: 8.0 },
                    Position { x: 0.0, y: 8.0 },
                ],
                weights: vec![1.0, 2.0_f64.sqrt().recip(), 1.0],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                start: 0.0,
                end: 1.0,
            },
        };
        geometry.curves = vec![parabola, hyperbola, spline];
        let transform = Transform::fit(
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0)),
            &geometry,
            1.0,
            Vec2::ZERO,
        );
        for (i, curve) in geometry.curves.iter().enumerate() {
            let midpoint = transform.to_screen(curve.point_at(0.5));
            assert_eq!(
                entity_candidates(&geometry, &transform, midpoint),
                [SourceEntity::Curve(i)],
            );
        }
    }
}
