use geomera::{Diagnostic, Geometry, SourceMap};

pub(super) fn movement_details(geometry: &Geometry, source: &SourceMap) -> Vec<String> {
    let mut details = Vec::new();
    for (index, point) in geometry.points.iter().enumerate() {
        if let Some(direction) = direction(source.point_mobility(index)) {
            details.push(format!("{} can move {direction}.", point.name));
        }
    }
    for (index, circle) in geometry.circles.iter().enumerate() {
        let [x, y, radius] = source.circle_mobility(index);
        if let Some(direction) = direction([x, y]) {
            details.push(format!("{}.center can move {direction}.", circle.name));
        }
        if radius {
            details.push(format!("{}.radius can change.", circle.name));
        }
    }
    for (index, arc) in geometry.arcs.iter().enumerate() {
        if source.arc_sweep_mobility(index) {
            details.push(format!("{}.sweep can change.", arc.name));
        }
    }
    for (index, curve) in geometry.curves.iter().enumerate() {
        if source.curve_sweep_mobility(index) {
            details.push(format!("{}.sweep can change.", curve.name));
        }
    }
    details
}

fn direction(axes: [bool; 2]) -> Option<&'static str> {
    match axes {
        [true, true] => Some("in X and Y"),
        [true, false] => Some("horizontally"),
        [false, true] => Some("vertically"),
        [false, false] => None,
    }
}

pub(super) fn hint(diagnostic: &Diagnostic) -> Option<&'static str> {
    match diagnostic.code {
        "redundant" => Some("An earlier hard constraint states the same requirement."),
        "inconsistent" => Some(
            "Check the constraints named in the message for requirements that cannot hold together.",
        ),
        "residual" => Some(
            "The solver could not satisfy this row. Check its target and the constraints on the same geometry.",
        ),
        "unresolved" => Some(
            "The search stopped without finding a valid drawing. Check the listed constraints and any requested directions or sizes.",
        ),
        "grid_search" => {
            Some("Check the grid spacing and any dimensions that have to reach a grid site.")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_free_coordinates_and_radii_from_a_preview_solve() {
        let (sketch, mut source) = geomera::parse_with_source_map(
            "sketch free\n    point A, B\n    line Edge = A -- B\n    circle H\n    constrain\n        A = origin\n        B.y = 0\n        H.center = (8, 4)\n",
        ).unwrap();
        let mut solver = geomera::PreviewSolver::default();
        let report = solver.solve(sketch);
        solver.populate_source_mobility(&mut source);
        assert_eq!(report.degrees_of_freedom, Some(2));
        assert_eq!(
            movement_details(report.geometry.as_ref().unwrap(), &source),
            ["B can move horizontally.", "H.radius can change."]
        );
    }
}
