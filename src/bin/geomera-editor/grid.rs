use geomera::Position;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shape {
    #[default]
    Square,
    Triangular,
    Hexagonal,
}

impl Shape {
    pub const ALL: [Self; 3] = [Self::Square, Self::Triangular, Self::Hexagonal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Triangular => "Triangular",
            Self::Hexagonal => "Hexagonal",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub shape: Shape,
    pub spacing: f64,
}

impl Grid {
    pub fn adaptive(shape: Shape, scale: f64, magnitude: f64) -> Self {
        let target = (22.0 / scale).max(minimum_spacing(magnitude));
        let decade = 10_f64.powf(target.log10().floor());
        let spacing = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|step| step * decade)
            .find(|&step| step >= target)
            .unwrap_or(10.0 * decade);
        Self { shape, spacing }
    }

    pub fn row_step(self) -> f64 {
        match self.shape {
            Shape::Square => self.spacing,
            _ => self.spacing * 3_f64.sqrt() / 2.0,
        }
    }

    pub fn column_step(self) -> f64 {
        match self.shape {
            Shape::Hexagonal => 3.0 * self.spacing,
            _ => self.spacing,
        }
    }

    pub fn offsets(self, odd_row: bool) -> &'static [f64] {
        match (self.shape, odd_row) {
            (Shape::Square, _) | (Shape::Triangular, false) => &[0.0],
            (Shape::Triangular, true) => &[0.5],
            (Shape::Hexagonal, false) => &[0.0, 1.0],
            (Shape::Hexagonal, true) => &[1.5, 2.5],
        }
    }

    /// Each row parity and offset is an independent rectangular sublattice.
    /// Find its nearest site, then compare those candidates in sketch space.
    pub fn nearest(self, target: Position, axes: [bool; 2]) -> Option<Position> {
        if self.spacing < minimum_spacing(target.x.abs().max(target.y.abs())) {
            return None;
        }
        let row_step = self.row_step();
        let column_step = self.column_step();
        let tolerance = self.spacing * 1e-9;
        let mut best: Option<(Position, f64)> = None;
        for odd in [false, true] {
            let row_offset = if odd { row_step } else { 0.0 };
            let y = round_to_period(target.y, row_offset, 2.0 * row_step);
            if !axes[1] && (y - target.y).abs() > tolerance {
                continue;
            }
            for offset in self.offsets(odd) {
                let x = round_to_period(target.x, offset * self.spacing, column_step);
                if !axes[0] && (x - target.x).abs() > tolerance {
                    continue;
                }
                let distance = (x - target.x).hypot(y - target.y);
                if distance.is_finite() && best.is_none_or(|(_, current)| distance < current) {
                    best = Some((Position { x, y }, distance));
                }
            }
        }
        best.map(|(mut point, _)| {
            if !axes[0] {
                point.x = target.x;
            }
            if !axes[1] {
                point.y = target.y;
            }
            point
        })
    }
}

fn minimum_spacing(magnitude: f64) -> f64 {
    // Leave room for half-step row offsets and arithmetic at large coordinates.
    8.0 * (magnitude.next_up() - magnitude)
}

fn round_to_period(value: f64, offset: f64, period: f64) -> f64 {
    ((value - offset) / period).round() * period + offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[rstest::rstest]
    #[case(Shape::Square, Position { x: 1.0, y: 1.0 })]
    #[case(Shape::Triangular, Position { x: 1.5, y: 3_f64.sqrt() / 2.0 })]
    #[case(Shape::Hexagonal, Position { x: 1.5, y: 3_f64.sqrt() / 2.0 })]
    fn finds_nearest_site(#[case] shape: Shape, #[case] expected: Position) {
        let grid = Grid {
            shape,
            spacing: 1.0,
        };
        let target = Position { x: 1.45, y: 0.8 };
        assert_eq!(grid.nearest(target, [true, true]), Some(expected));
    }

    #[test]
    fn respects_a_fixed_axis_and_excludes_honeycomb_centers() {
        let grid = Grid {
            shape: Shape::Hexagonal,
            spacing: 1.0,
        };
        let center = Position {
            x: 0.5,
            y: 3_f64.sqrt() / 2.0,
        };
        let site = grid.nearest(center, [true, true]).unwrap();
        assert!(((site.x - center.x).hypot(site.y - center.y) - 1.0).abs() < 1e-12);
        assert!(
            grid.nearest(Position { x: 0.25, y: -1.0 }, [false, true])
                .is_none()
        );
        assert_eq!(
            grid.nearest(Position { x: 1.0, y: -0.6 }, [false, true]),
            Some(Position { x: 1.0, y: 0.0 }),
        );
    }

    #[test]
    fn adaptive_grid_stays_resolvable_at_large_coordinates() {
        let target = Position { x: 9e8, y: 9e8 };
        let tiny_grid = Grid {
            shape: Shape::Hexagonal,
            spacing: 1e-8,
        };
        assert!(tiny_grid.nearest(target, [true, true]).is_none());
        let grid = Grid::adaptive(Shape::Hexagonal, 1e10, target.x);
        assert!(grid.spacing >= minimum_spacing(target.x));
        assert!(grid.nearest(target, [true, true]).is_some());
    }
}
