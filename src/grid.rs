use crate::Position;
use serde::Serialize;

pub(crate) const SQUARE: &str = "square";
pub(crate) const TRIANGULAR: &str = "triangular";
pub(crate) const HEXAGONAL: &str = "hexagonal";

/// The arrangement of sites and edges in a sketch grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GridShape {
    #[default]
    Square,
    Triangular,
    Hexagonal,
}

impl GridShape {
    pub(crate) fn from_source(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.spelling() == text)
    }

    pub fn spelling(self) -> &'static str {
        match self {
            Self::Square => SQUARE,
            Self::Triangular => TRIANGULAR,
            Self::Hexagonal => HEXAGONAL,
        }
    }

    pub const ALL: [Self; 3] = [Self::Square, Self::Triangular, Self::Hexagonal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Triangular => "Triangular",
            Self::Hexagonal => "Hexagonal",
        }
    }
}

/// An origin-aligned grid with nearest-neighbor spacing in sketch units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Grid {
    shape: GridShape,
    spacing: f64,
}

impl Grid {
    pub fn new(shape: GridShape, spacing: f64) -> Option<Self> {
        (spacing > 0.0 && (3.0 * spacing).is_finite()).then_some(Self { shape, spacing })
    }

    pub fn shape(self) -> GridShape {
        self.shape
    }

    pub fn spacing(self) -> f64 {
        self.spacing
    }

    pub fn row_step(self) -> f64 {
        match self.shape {
            GridShape::Square => self.spacing,
            _ => self.spacing * 3_f64.sqrt() / 2.0,
        }
    }

    pub fn column_step(self) -> f64 {
        match self.shape {
            GridShape::Hexagonal => 3.0 * self.spacing,
            _ => self.spacing,
        }
    }

    pub fn offsets(self, odd_row: bool) -> &'static [f64] {
        match (self.shape, odd_row) {
            (GridShape::Square, _) | (GridShape::Triangular, false) => &[0.0],
            (GridShape::Triangular, true) => &[0.5],
            (GridShape::Hexagonal, false) => &[0.0, 1.0],
            (GridShape::Hexagonal, true) => &[1.5, 2.5],
        }
    }

    /// Each row parity and offset is an independent rectangular sublattice.
    /// Find its nearest site, then compare those candidates in sketch space.
    pub fn nearest(self, target: Position, axes: [bool; 2]) -> Option<Position> {
        if self.spacing < Self::minimum_spacing_at(target.x.abs().max(target.y.abs())) {
            return None;
        }
        let row_step = self.row_step();
        let column_step = self.column_step();
        let tolerance = self.spacing * 1e-9;
        let mut best: Option<(Position, f64)> = None;
        for odd in [false, true] {
            let parity = if odd { 1.0 } else { 0.0 };
            let row = ((target.y / row_step - parity) / 2.0).round() * 2.0 + parity;
            let y = row * row_step;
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
    /// Smallest spacing that leaves room for half-step offsets near this coordinate magnitude.
    pub fn minimum_spacing_at(magnitude: f64) -> f64 {
        8.0 * (magnitude.next_up() - magnitude)
    }
}

fn round_to_period(value: f64, offset: f64, period: f64) -> f64 {
    ((value - offset) / period).round() * period + offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[rstest::rstest]
    #[case(GridShape::Square, Position { x: 1.0, y: 1.0 })]
    #[case(GridShape::Triangular, Position { x: 1.5, y: 3_f64.sqrt() / 2.0 })]
    #[case(GridShape::Hexagonal, Position { x: 1.5, y: 3_f64.sqrt() / 2.0 })]
    fn finds_nearest_site(#[case] shape: GridShape, #[case] expected: Position) {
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
            shape: GridShape::Hexagonal,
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
    fn nearest_uses_the_same_row_coordinates_as_drawing_at_large_magnitudes() {
        let grid = Grid::new(GridShape::Triangular, 2.5).unwrap();
        let y = 460_000_017.0 * grid.row_step();
        let site = Position { x: 1.25, y };
        assert_eq!(grid.nearest(site, [false, false]), Some(site));
    }
}
