use geomera::{Grid, GridShape};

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

#[cfg(test)]
mod tests {
    use super::*;
    use geomera::Position;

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
