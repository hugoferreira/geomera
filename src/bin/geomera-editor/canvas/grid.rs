use super::{Transform, draw_label};
use eframe::egui::{self, Align2, Painter, Pos2, Rect, Stroke};
use egui_pop_core::theme::Tokens;
use geomera::{Bounds, Grid, GridShape, Position};

pub(super) fn adaptive(shape: GridShape, scale: f64, magnitude: f64) -> Option<Grid> {
    let target = (22.0 / scale).max(Grid::minimum_spacing_at(magnitude));
    let decade = 10_f64.powf(target.log10().floor());
    let spacing = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|step| step * decade)
        .find(|&step| step >= target)
        .unwrap_or(10.0 * decade);
    Grid::new(shape, spacing)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum GridMode {
    #[default]
    Lines,
    Points,
    Off,
}

impl GridMode {
    pub(crate) const ALL: [Self; 3] = [Self::Lines, Self::Points, Self::Off];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Lines => "Lines",
            Self::Points => "Points",
            Self::Off => "Off",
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

pub(super) fn draw_grid(
    painter: &Painter,
    rect: Rect,
    transform: &Transform,
    tokens: &Tokens,
    mode: GridMode,
    opacity: u8,
    grid: Grid,
) -> Option<f64> {
    if mode == GridMode::Off {
        return None;
    }
    let spacing = grid.spacing();
    let step_px = (spacing * transform.scale) as f32;
    let origin = transform.to_screen(Position { x: 0.0, y: 0.0 });
    if !step_px.is_finite() || step_px <= 0.0 || !origin.is_finite() {
        return None;
    }
    let background = tokens.surface.sunken;
    // Dense declared grids retain their snap spacing without emitting an
    // unbounded number of marks or filling the viewport with noise.
    let show_sites = opacity > 0
        && step_px >= 12.0
        && spacing >= Grid::minimum_spacing_at(transform.visible_magnitude(rect));
    if show_sites && grid.shape() != GridShape::Square {
        let color =
            background.lerp_to_gamma(tokens.border.strong, 0.36 * f32::from(opacity) / 100.0);
        draw_oblique_grid(painter, rect, transform, mode, grid, color);
    } else if show_sites {
        let strength = f32::from(opacity) / 100.0;
        for (world_step, blend, radius) in [(spacing, 0.36, 1.25), (spacing * 5.0, 0.72, 1.75)] {
            let color = background.lerp_to_gamma(tokens.border.strong, blend * strength);
            let (anchor, step) = square_grid_phase(rect, transform, world_step);
            let columns = grid_positions(rect.x_range(), anchor.x, step);
            let rows = grid_positions(rect.y_range(), anchor.y, step);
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

fn square_grid_phase(rect: Rect, transform: &Transform, spacing: f64) -> (Pos2, f32) {
    // Project a nearby site before narrowing to screen coordinates. The
    // projected world origin can be too far away to retain the grid phase.
    let center = transform.to_world(rect.center());
    let site = Position {
        x: (center.x / spacing).round() * spacing,
        y: (center.y / spacing).round() * spacing,
    };
    (
        transform.to_screen(site),
        (spacing * transform.scale) as f32,
    )
}

fn draw_oblique_grid(
    painter: &Painter,
    rect: Rect,
    transform: &Transform,
    mode: GridMode,
    grid: Grid,
    color: egui::Color32,
) {
    let bounds = Bounds {
        min: transform.to_world(rect.left_bottom()),
        max: transform.to_world(rect.right_top()),
    };
    for (site, position) in grid.sites_in(bounds) {
        if mode == GridMode::Points {
            painter.circle_filled(transform.to_screen(position), 1.25, color);
        } else {
            for edge in grid.forward_edges(site) {
                painter.line_segment(
                    edge.map(|point| transform.to_screen(point)),
                    Stroke::new(1.0, color),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::View;
    use super::*;
    use egui::Vec2;

    #[test]
    fn grid_modes_draw_lines_points_or_nothing_on_the_same_lattice() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_max(Pos2::new(15.0, 15.0), Pos2::new(185.0, 185.0));
        let transform = Transform {
            screen_center: Pos2::new(-5.0, -3.0),
            world_center: Position { x: 0.0, y: 0.0 },
            scale: 10.0,
        };
        let render = |mode, opacity, transform: &Transform, grid: Option<Grid>| {
            let mut spacing = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                spacing = draw_grid(
                    ui.painter(),
                    rect,
                    transform,
                    &Tokens::of(ui.ctx()),
                    mode,
                    opacity,
                    grid.or_else(|| transform.adaptive_grid(rect, GridShape::Square))
                        .unwrap(),
                );
            });
            output.textures_delta.clear();
            (spacing, output.shapes)
        };

        let opacity = View::default().grid_opacity;
        assert_eq!(opacity, 50);
        let (spacing, lines) = render(GridMode::Lines, opacity, &transform, None);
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

        let (spacing, points) = render(GridMode::Points, opacity, &transform, None);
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
        let (spacing, axes) = render(GridMode::Lines, 0, &centered, None);
        assert_eq!(spacing, None);
        assert_eq!(
            axes.iter()
                .filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. }))
                .count(),
            2,
        );
        let (spacing, hidden) = render(GridMode::Off, opacity, &centered, None);
        assert_eq!(spacing, None);
        assert!(hidden.is_empty());

        let dense = Grid::new(GridShape::Hexagonal, 1e-6);
        let (spacing, hidden_sites) = render(GridMode::Points, opacity, &centered, dense);
        assert_eq!(spacing, Some(1e-6));
        assert_eq!(hidden_sites.len(), axes.len());
    }

    #[test]
    fn square_grid_projects_a_nearby_snap_site_at_large_coordinates() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(600.0));
        let transform = Transform {
            screen_center: rect.center(),
            world_center: Position { x: 9e8, y: 9e8 },
            scale: 4e8,
        };
        let (anchor, step) = square_grid_phase(rect, &transform, 1e-6);
        assert_eq!(anchor, rect.center());
        assert_eq!(
            grid_positions(rect.x_range(), anchor.x, step).next(),
            Some(300.0)
        );
    }

    #[test]
    fn adaptive_grid_stays_resolvable_at_large_coordinates() {
        let target = Position { x: 9e8, y: 9e8 };
        let tiny_grid = Grid::new(GridShape::Hexagonal, 1e-8).unwrap();
        assert!(tiny_grid.nearest(target, [true, true]).is_none());
        let grid = adaptive(GridShape::Hexagonal, 1e10, target.x).unwrap();
        assert!(grid.spacing() >= Grid::minimum_spacing_at(target.x));
        assert!(grid.nearest(target, [true, true]).is_some());
    }
}
