use super::*;

pub(crate) fn profiles(geometry: &Geometry, vertices: &[usize]) -> (Vec<Profile>, Vec<Diagnostic>) {
    let ends = |line: &SolvedLine| [vertices[line.start], vertices[line.end]];
    let mut adjacency = vec![Vec::new(); geometry.points.len()];
    for (index, line) in geometry
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.construction)
    {
        for vertex in ends(line) {
            adjacency[vertex].push(index);
        }
    }
    let mut seen = vec![false; geometry.lines.len()];
    let mut boundaries = Vec::new();
    let mut diagnostics = Vec::new();
    for (index, line) in geometry
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.construction)
    {
        if seen[index] {
            continue;
        }
        let mut component = vec![index];
        seen[index] = true;
        let mut cursor = 0;
        let mut closed = true;
        while let Some(&edge) = component.get(cursor) {
            let edge = &geometry.lines[edge];
            for vertex in ends(edge) {
                closed &= adjacency[vertex].len() == 2;
                for &neighbor in &adjacency[vertex] {
                    if !seen[neighbor] {
                        seen[neighbor] = true;
                        component.push(neighbor);
                    }
                }
            }
            cursor += 1;
        }
        if !closed || component.len() < 3 {
            diagnostics.push(diagnostic(
                "open_profile",
                None,
                format!(
                    "line '{}' belongs to an open or branched component",
                    line.name
                ),
            ));
            continue;
        }
        let [start, end] = ends(line);
        let mut points = vec![start];
        let mut lines = vec![index];
        let mut previous = index;
        let mut vertex = end;
        while vertex != start {
            points.push(vertex);
            let next = adjacency[vertex]
                .iter()
                .copied()
                .find(|&edge| edge != previous)
                .expect("degree two");
            lines.push(next);
            let [a, b] = ends(&geometry.lines[next]);
            vertex = if vertex == a { b } else { a };
            previous = next;
        }
        let boundary = Boundary::Lines { points, lines };
        let segments = segments(geometry, &boundary);
        let intersection = segments.iter().enumerate().any(|(i, &(a, b))| {
            segments.iter().enumerate().skip(i + 1).any(|(j, &(c, d))| {
                if j == i + 1 {
                    return overlaps_at_joint(a, b, d);
                }
                if i == 0 && j == segments.len() - 1 {
                    return overlaps_at_joint(c, d, b);
                }
                segments_touch(a, b, c, d)
            })
        });
        let origin = segments[0].0;
        let twice_area: f64 = segments
            .iter()
            .map(|&(a, b)| a.minus(origin).cross(b.minus(origin)))
            .sum();
        if intersection || twice_area.abs() <= f64::EPSILON {
            diagnostics.push(diagnostic(
                "invalid_profile",
                None,
                format!(
                    "loop through '{}' intersects itself or has zero area",
                    line.name
                ),
            ));
        } else {
            boundaries.push(boundary);
        }
    }
    boundaries.extend(
        geometry
            .circles
            .iter()
            .enumerate()
            .filter(|(_, circle)| !circle.construction)
            .map(|(circle, _)| Boundary::Circle { circle }),
    );

    let mut excluded = vec![false; boundaries.len()];
    let mut contains = vec![vec![false; boundaries.len()]; boundaries.len()];
    for (i, a) in boundaries.iter().enumerate() {
        for (j, b) in boundaries.iter().enumerate().skip(i + 1) {
            if boundaries_touch(geometry, a, b) {
                excluded[i] = true;
                excluded[j] = true;
                diagnostics.push(diagnostic(
                    "intersecting_profiles",
                    None,
                    format!(
                        "boundaries '{}' and '{}' touch or cross",
                        name(geometry, a),
                        name(geometry, b)
                    ),
                ));
            } else {
                contains[i][j] = inside(geometry, a, sample(geometry, b));
                contains[j][i] = inside(geometry, b, sample(geometry, a));
            }
        }
    }

    let parents: Vec<_> = (0..boundaries.len())
        .map(|child| {
            (0..boundaries.len())
                .filter(|&parent| contains[parent][child])
                .max_by_key(|&parent| contains.iter().filter(|row| row[parent]).count())
        })
        .collect();
    let mut profiles = Vec::new();
    for (index, boundary) in boundaries.iter().enumerate() {
        let depth = contains.iter().filter(|row| row[index]).count();
        if depth % 2 == 0
            && !excluded[index]
            && !excluded.iter().enumerate().any(|(other, &excluded)| {
                excluded && (contains[index][other] || contains[other][index])
            })
        {
            let holes = parents
                .iter()
                .enumerate()
                .filter(|(_, parent)| **parent == Some(index))
                .map(|(hole, _)| boundaries[hole].clone())
                .collect();
            profiles.push(Profile {
                boundary: boundary.clone(),
                holes,
            });
        }
    }
    (profiles, diagnostics)
}

fn name<'a>(geometry: &'a Geometry, boundary: &Boundary) -> &'a str {
    match boundary {
        Boundary::Lines { lines, .. } => &geometry.lines[lines[0]].name,
        Boundary::Circle { circle } => &geometry.circles[*circle].name,
    }
}

fn sample(geometry: &Geometry, boundary: &Boundary) -> Position {
    match boundary {
        Boundary::Lines { points, .. } => geometry.points[points[0]].position,
        Boundary::Circle { circle } => {
            let circle = &geometry.circles[*circle];
            Position::new(circle.center.x + circle.radius, circle.center.y)
        }
    }
}

fn segments(geometry: &Geometry, boundary: &Boundary) -> Vec<(Position, Position)> {
    match boundary {
        Boundary::Lines { points, .. } => points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(&a, &b)| (geometry.points[a].position, geometry.points[b].position))
            .collect(),
        Boundary::Circle { .. } => Vec::new(),
    }
}

fn inside(geometry: &Geometry, boundary: &Boundary, point: Position) -> bool {
    match boundary {
        Boundary::Lines { .. } => {
            segments(geometry, boundary)
                .into_iter()
                .filter(|&(a, b)| {
                    (a.y > point.y) != (b.y > point.y)
                        && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y)
                })
                .count()
                % 2
                == 1
        }
        Boundary::Circle { circle } => {
            let circle = &geometry.circles[*circle];
            point.minus(circle.center).norm() < circle.radius
        }
    }
}

fn boundaries_touch(geometry: &Geometry, a: &Boundary, b: &Boundary) -> bool {
    match (a, b) {
        (Boundary::Circle { circle: a }, Boundary::Circle { circle: b }) => {
            let (a, b) = (&geometry.circles[*a], &geometry.circles[*b]);
            let distance = a.center.minus(b.center).norm();
            let tolerance = 1e-8 * a.radius.max(b.radius);
            distance <= a.radius + b.radius + tolerance
                && distance >= (a.radius - b.radius).abs() - tolerance
        }
        (Boundary::Circle { circle }, polygon) | (polygon, Boundary::Circle { circle }) => {
            let circle = &geometry.circles[*circle];
            let tolerance = 1e-8 * circle.radius;
            segments(geometry, polygon).into_iter().any(|(a, b)| {
                distance_to_segment(circle.center, a, b) <= circle.radius + tolerance
                    && a.minus(circle.center)
                        .norm()
                        .max(b.minus(circle.center).norm())
                        >= circle.radius - tolerance
            })
        }
        _ => {
            let other = segments(geometry, b);
            segments(geometry, a)
                .into_iter()
                .any(|(a, b)| other.iter().any(|&(c, d)| segments_touch(a, b, c, d)))
        }
    }
}

fn distance_to_segment(point: Position, a: Position, b: Position) -> f64 {
    let edge = b.minus(a);
    let offset = point.minus(a);
    let t = (edge.dot(offset) / edge.dot(edge)).clamp(0.0, 1.0);
    offset.minus(Position::new(t * edge.x, t * edge.y)).norm()
}

fn overlaps_at_joint(a: Position, joint: Position, b: Position) -> bool {
    let a = a.minus(joint);
    let b = b.minus(joint);
    a.dot(b) > 0.0 && a.cross(b).abs() <= 1e-8 * a.norm() * b.norm()
}

fn segments_touch(a: Position, b: Position, c: Position, d: Position) -> bool {
    let side = |p: Position, q: Position, r: Position| q.minus(p).cross(r.minus(p));
    let tolerance = 1e-8 * b.minus(a).norm().max(d.minus(c).norm());
    if [
        distance_to_segment(a, c, d),
        distance_to_segment(b, c, d),
        distance_to_segment(c, a, b),
        distance_to_segment(d, a, b),
    ]
    .into_iter()
    .any(|distance| distance <= tolerance)
    {
        return true;
    }
    let opposite = |a: f64, b: f64| (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0);
    opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b))
}
