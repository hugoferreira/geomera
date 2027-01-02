mod drawing;

use super::{Card, Footnote, Snippet};

pub(super) use drawing::preview;
use geomera::ConstraintKind as Kind;

// Angle brackets identify replaceable operands in syntax templates.
struct Content {
    description: &'static str,
    syntax: &'static str,
    example: &'static str,
}

fn content(kind: Kind) -> Content {
    let (description, syntax, example) = match kind {
        Kind::Fixed => (
            "Fix a point or a path's defining geometry. Coordinates and sizes accept length expressions.",
            "point <name> = (x, y)\n<point-ref> = origin\n<point-ref> = (x, y)\n<line> = (x, y) -- (u, v)\n<circle> = (x, y) radius <value>\n<arc> = (x, y) -- (u, v) around (cx, cy)",
            "point B = (width / 2, 20 mm)",
        ),
        Kind::Rigid => (
            "Keep the reference shape's distances and handedness. The group can move and rotate as one shape.",
            "rigid\n    <point-ref> = (x, y)\n    <circle>.radius = <value>\n    <circle>.diameter = <value>",
            "rigid\n    A = (0, 0)\n    B = (4, 0)",
        ),
        Kind::Coincident => (
            "Give two point references the same position. A hard coincidence joins line and arc endpoints for profile detection.",
            "<point-ref> = <point-ref>",
            "A = B",
        ),
        Kind::Midpoint => (
            "Place a point halfway between two point references or halfway along a circular arc's sweep.",
            "<point-ref> = midpoint(<point-ref>, <point-ref>)\n<point-ref> = midpoint(<arc>)",
            "M = midpoint(A, B)",
        ),
        Kind::Incidence => (
            "Place a point on a path or axis, at an intersection, or at an ellipse or hyperbola focus. Use .support to extend a path. Use at to select a spline parameter. An intersection can be a construction point.",
            "on <point> <path or axis>\non <point> <spline> at <parameter>\npoint P = intersection(AB, Cap.support)\nP = Rim.focus1\nQ = Rim.focus2",
            "on P AB",
        ),
        Kind::Along => (
            "Keep a line or arc on a contiguous part of a bounded guide of the same kind, in the guide's direction.",
            "along <line> <line-guide>\nalong <arc> <arc-guide>",
            "along CD AB",
        ),
        Kind::ArcFrom => (
            "Draw from the start point to the end point on the guide’s supporting circle, following its sweep direction.",
            "arc <name> = <arc-guide> from <start> to <end>",
            "arc Extended = Cap from P to Q",
        ),
        Kind::ArcOrder => (
            "Place the first point strictly before the second as you travel from the start to the end of the bounded arc.",
            "before <point-ref> <point-ref> on <arc>",
            "before P Q on Cap",
        ),
        Kind::Continue => (
            "Join a tail to the guide's end and follow its direction. An arc tail shares the guide's center and radius.",
            "continue <line> <line-guide>\ncontinue <arc> <arc-guide>",
            "continue CD AB",
        ),
        Kind::Extended => (
            "Follow a line or arc past its end to a named point or the first hit on a bounded path. You can declare the new point with construction point.",
            "point <name> = extended(<guide>, <target>)",
            "point Hit = extended(AB, CD)",
        ),
        Kind::Horizontal => (
            "Give two points the same Y coordinate. When applied to a segment, this makes it parallel to the X axis.",
            "horizontal <segment>\nhorizontal <point-ref> <point-ref>",
            "horizontal AB",
        ),
        Kind::Vertical => (
            "Give two points the same X coordinate. When applied to a segment, this makes it parallel to the Y axis.",
            "vertical <segment>\nvertical <point-ref> <point-ref>",
            "vertical AB",
        ),
        Kind::Coordinate => (
            "Fix one coordinate of a point reference in sketch units.",
            "<point-ref>.x = <length>\n<point-ref>.y = <length>",
            "P.x = 5",
        ),
        Kind::Parallel => (
            "Make two segments run in parallel. They may point in the same or opposite directions.",
            "parallel <segment> <segment>",
            "parallel AB CD",
        ),
        Kind::Perpendicular => (
            "Make the directions of two segments meet at a right angle.",
            "perpendicular <segment> <segment>",
            "perpendicular AB CD",
        ),
        Kind::Collinear => (
            "Put two segments or three points on the same supporting line.",
            "collinear <segment> <segment>\ncollinear <point-ref> <point-ref> <point-ref>",
            "collinear AB CD",
        ),
        Kind::Symmetric => (
            "Reflect two points, two lines or two arcs about a line, or rotate them a half turn around a point. Reversed swaps the second line or arc's endpoints.",
            "symmetric <a> <b> about <line or axis>\nsymmetric <a> <b> around <point>",
            "symmetric A B about Y",
        ),
        Kind::Length => (
            "Set the length of a segment or arc, or give it a minimum or maximum. A target can be a value, an expression, or a scaled measurement with an offset.",
            "<path>.length = <value>\n<path>.length >= <minimum>\n<path>.length <= <maximum>\nAB.length = 2 * CD.length + 5",
            "AB.length = 8",
        ),
        Kind::Distance => (
            "Measure from the origin, between two points, from a line, or along a direction. A line’s left side is positive. Set a target with = or bound it with >= or <=. You can use an expression or another measurement.",
            "distance(origin, A) = 8\ndistance(A, B) = 8\noffset(P, AB) = -5\nprojection(A, B, X) = 8\nleft P of AB\nright P of AB",
            "distance(A, B) = 8",
        ),
        Kind::Radius => (
            "Set a circle or arc radius, or a conic’s size property. Use = to set a target, >= for a minimum, or <= for a maximum. The target can be an expression or another measurement.",
            "H.radius = 2\nBore.major = 6\nBore.minor = 4\nReflector.focal = 3\nRim.transverse = 6\nRim.conjugate = 4",
            "H.radius = 2",
        ),
        Kind::Diameter => (
            "Set or bound the diameter of a circle or arc. The target can be a value, an expression, or another measurement.",
            "<circle or arc>.diameter = <value>\n<circle or arc>.diameter >= <minimum>\n<circle or arc>.diameter <= <maximum>",
            "H.diameter = 4",
        ),
        Kind::Angle => (
            "Measure a clockwise turn from positive X, between two directions, or between tangents at a contact. Use = for degrees or a matching angle, or >= and <= for degree limits.",
            "angle(X, AB) = 30\nangle(AB, CD) = 30\nangle(AB, Cap, P) = 90\nangle(AB, CD) = angle(X, EF)\nangle(AB, CD) >= 15",
            "angle(X, AB) = 30",
        ),
        Kind::Sweep => (
            "Set the signed sweep of a circular arc or trimmed ellipse. Positive values turn clockwise. Circular arcs also accept bounds.",
            "<arc or trimmed ellipse>.sweep = <angle>\n<arc>.sweep >= <minimum>\n<arc>.sweep <= <maximum>",
            "Cap.sweep = -90",
        ),
        Kind::Snap => (
            "Require each listed point reference to land on the sketch's declared grid. This applies to every solution.",
            "snap <point-ref>[, <point-ref> …]",
            "snap P",
        ),
        Kind::Gap => (
            "Set signed clearance between parallel lines or round paths. A line and a round path can appear in either order, with an optional left or right qualifier. Use .support for an arc’s full circle. Bounds can use an expression or another measurement.",
            "gap(AB, CD) = 3\ngap(AB, H, right) = 3\ngap(H, J, external) = 3\ngap(H, J, internal) = 3\ngap(AB, H) >= 1\ngap(AB, H) <= 5",
            "gap(AB, H) = 1",
        ),
        Kind::Tangent => (
            "Make two paths touch with a common tangent. A line and round path can appear in either order, with an optional left or right qualifier. Use .support to extend a path. A conic or spline needs a contact point.",
            "tangent AB H\ntangent AB.support H left at P\ntangent Cap H external\ntangent Cap H internal at P\ntangent Rim AB at P",
            "tangent AB H",
        ),
        Kind::Continuity => (
            "Join the first spline's end to the second's start. Choose matching tangent directions, derivatives or signed curvature.",
            "smooth First Next tangent\nsmooth First Next derivative\nsmooth First Next curvature",
            "smooth First Next tangent",
        ),
        Kind::Refraction => (
            "Join two directed rays at a straight interface. The ratio is the outgoing refractive index divided by the incoming index. Use .support to allow contact beyond the interface's endpoints.",
            "refract <in> <out> at <hit> across <line> ratio <n>",
            "refract AB CD at B across EF ratio 2",
        ),
    };
    Content {
        description,
        syntax,
        example,
    }
}

pub(super) fn card(kind: Kind, status: &'static str) -> Card {
    let Content {
        description,
        syntax,
        example,
    } = content(kind);
    Card {
        title: kind.label(),
        subtitle: status,
        description,
        syntax: Snippet::new(syntax),
        footnote: Footnote::Example(example),
    }
}

pub(crate) fn operand_syntax(kind: Kind) -> &'static str {
    let syntax = content(kind).syntax;
    match kind {
        Kind::Horizontal | Kind::Vertical | Kind::Collinear => syntax,
        _ => syntax.lines().next().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_card_example_parses_as_its_constraint_kind() {
        let sketch = "sketch help
    grid 1
    point A, B, C, D, E, F, M, P, Q, O
    line AB = A -- B
    line CD = C -- D
    line EF = E -- F
    arc Cap = A -- B around O
    circle H
    spline First = controls A, B, C, D
    spline Next = controls D, E, F, O
";
        for &kind in Kind::ALL {
            let example = content(kind).example;
            let source = if matches!(kind, Kind::Extended | Kind::ArcFrom) {
                format!("{sketch}    {}\n", example)
            } else {
                let rows: String = example
                    .lines()
                    .map(|row| format!("        {row}\n"))
                    .collect();
                format!("{sketch}    constrain\n{rows}")
            };
            let (_, map) = geomera::parse_with_source_map(&source)
                .unwrap_or_else(|error| panic!("{}: {error}", example));
            assert!(
                map.constraints().iter().any(|source| source.kind == kind),
                "expected {kind:?} for {:?}",
                example,
            );
        }
    }
}
