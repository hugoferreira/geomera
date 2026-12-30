use crate::{Bounds, Position};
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

/// An indexed intersection of a grid row and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSite {
    row: i64,
    column: i64,
    offset: usize,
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

    fn row_step(self) -> f64 {
        match self.shape {
            GridShape::Square => self.spacing,
            _ => self.spacing * 3_f64.sqrt() / 2.0,
        }
    }

    fn column_step(self) -> f64 {
        match self.shape {
            GridShape::Hexagonal => 3.0 * self.spacing,
            _ => self.spacing,
        }
    }

    fn offsets(self, odd_row: bool) -> &'static [f64] {
        match (self.shape, odd_row) {
            (GridShape::Square, _) | (GridShape::Triangular, false) => &[0.0],
            (GridShape::Triangular, true) => &[0.5],
            (GridShape::Hexagonal, false) => &[0.0, 1.0],
            (GridShape::Hexagonal, true) => &[1.5, 2.5],
        }
    }

    fn position(self, row: i64, column: i64, offset: f64) -> Position {
        Position::new(
            column as f64 * self.column_step() + offset * self.spacing,
            row as f64 * self.row_step(),
        )
    }

    /// Enumerate sites in the rows and columns that cover the supplied bounds.
    /// Includes adjacent sites whose edges can enter the bounds.
    pub fn sites_in(self, bounds: Bounds) -> impl Iterator<Item = (GridSite, Position)> {
        let row_step = self.row_step();
        let column_step = self.column_step();
        let first_row = (bounds.min.y / row_step).floor() as i64;
        let last_row = (bounds.max.y / row_step).ceil() as i64;
        let first_column = ((bounds.min.x - column_step) / column_step).floor() as i64;
        let last_column = (bounds.max.x / column_step).ceil() as i64;
        (first_row..=last_row).flat_map(move |row| {
            (first_column..=last_column).flat_map(move |column| {
                self.offsets(row.rem_euclid(2) != 0).iter().enumerate().map(
                    move |(offset, &value)| {
                        (
                            GridSite {
                                row,
                                column,
                                offset,
                            },
                            self.position(row, column, value),
                        )
                    },
                )
            })
        })
    }

    /// Edges toward higher rows or to the right. Each edge is emitted once.
    pub fn forward_edges(self, site: GridSite) -> impl Iterator<Item = [Position; 2]> {
        let GridSite {
            row,
            column,
            offset,
        } = site;
        let odd = row.rem_euclid(2) != 0;
        let column_left = column.saturating_sub(1);
        let column_right = column.saturating_add(1);
        let up = row.saturating_add(1);
        let ends = match (self.shape, offset) {
            (GridShape::Square, 0) => [Some((row, column_right, 0)), Some((up, column, 0)), None],
            (GridShape::Triangular, 0) => [
                Some((row, column_right, 0)),
                Some((up, if odd { column } else { column_left }, 0)),
                Some((up, if odd { column_right } else { column }, 0)),
            ],
            (GridShape::Hexagonal, 0) => [
                Some((row, column, 1)),
                Some((up, if odd { column } else { column_left }, 1)),
                None,
            ],
            (GridShape::Hexagonal, 1) => [
                Some((up, if odd { column_right } else { column }, 0)),
                None,
                None,
            ],
            _ => [None; 3],
        };
        let start = self
            .offsets(odd)
            .get(offset)
            .map(|&value| self.position(row, column, value));
        ends.into_iter()
            .flatten()
            .filter_map(move |(row, column, offset)| {
                let value = self.offsets(row.rem_euclid(2) != 0)[offset];
                start.map(|start| [start, self.position(row, column, value)])
            })
    }

    /// Each row parity and offset is an independent rectangular sublattice.
    /// Find its nearest site, then compare those candidates in sketch space.
    pub fn nearest(self, target: Position, axes: [bool; 2]) -> Option<Position> {
        if !target.x.is_finite()
            || !target.y.is_finite()
            || self.spacing < Self::minimum_spacing_at(target.x.abs().max(target.y.abs()))
        {
            return None;
        }
        let row_step = self.row_step();
        let column_step = self.column_step();
        let tolerance = self.spacing * 1e-9;
        let mut best: Option<(Position, f64)> = None;
        for odd in [false, true] {
            let parity = if odd { 1.0 } else { 0.0 };
            let row = (((target.y / row_step - parity) / 2.0).round() * 2.0 + parity) as i64;
            let y = row as f64 * row_step;
            if !axes[1] && (y - target.y).abs() > tolerance {
                continue;
            }
            for offset in self.offsets(odd) {
                let column = ((target.x - offset * self.spacing) / column_step).round() as i64;
                let site = self.position(row, column, *offset);
                if !axes[0] && (site.x - target.x).abs() > tolerance {
                    continue;
                }
                let distance = (site.x - target.x).hypot(site.y - target.y);
                if distance.is_finite() && best.is_none_or(|(_, current)| distance < current) {
                    best = Some((site, distance));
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

    /// Whether both coordinates belong to the same grid site within grid tolerance.
    pub fn contains(self, position: Position) -> bool {
        self.nearest(position, [false, false]).is_some()
    }
    /// Smallest spacing that leaves room for half-step offsets near this coordinate magnitude.
    pub fn minimum_spacing_at(magnitude: f64) -> f64 {
        8.0 * (magnitude.next_up() - magnitude)
    }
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

    #[rstest::rstest]
    #[case(GridShape::Square, 2)]
    #[case(GridShape::Triangular, 3)]
    #[case(GridShape::Hexagonal, 2)]
    fn drawn_edges_join_sites_at_the_declared_spacing(
        #[case] shape: GridShape,
        #[case] origin_edges: usize,
    ) {
        let grid = Grid::new(shape, 2.5).unwrap();
        let bounds = Bounds {
            min: Position::new(-5.0, -5.0),
            max: Position::new(5.0, 5.0),
        };
        let origin = Position::new(0.0, 0.0);
        let mut seen_origin = false;
        for (site, position) in grid.sites_in(bounds) {
            if position == origin {
                seen_origin = true;
                assert_eq!(grid.forward_edges(site).count(), origin_edges);
            }
            for [a, b] in grid.forward_edges(site) {
                assert_eq!(a, position);
                assert_eq!(grid.nearest(b, [false, false]), Some(b));
                assert!((a.minus(b).norm() - grid.spacing()).abs() < 1e-12);
            }
        }
        assert!(seen_origin);
    }
}
