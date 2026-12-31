use super::Card;
use geomera::ConstraintKind as Kind;

// Brackets mark optional syntax. A vertical bar separates alternatives.
pub(super) fn get(kind: Kind) -> Card {
    let (description, syntax, example) = match kind {
        Kind::Fixed => (
            "Fix a point's position or the defining geometry of a line, circle or arc.",
            "<point-ref> = origin | (x, y)\n<line> = (x, y) -- (u, v)\n<circle> = (x, y) radius <value>\n<arc> = (x, y) -- (u, v) around (cx, cy)",
            "A = origin",
        ),
        Kind::Rigid => (
            "Keep the reference shape's distances and handedness. The group can move and rotate as one shape.",
            "rigid\n    <point-ref> = (x, y)\n    <circle>.(radius | diameter) = <value>",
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
            "Place a point on a bounded curve or sketch axis. Use .support to extend a bounded curve, or at to select a spline parameter.",
            "on <point-ref> <curve[.support] | X | Y>\non <point-ref> supporting <curve>\non <point-ref> <spline[.support]> at <parameter>\n[construction] point <name> = intersection(<locus>, <locus>)\n<point-ref> = <ellipse-or-hyperbola>.(focus1 | focus2)",
            "on P AB",
        ),
        Kind::Along => (
            "Keep a line or arc on a contiguous part of a bounded guide of the same kind, in the guide's direction.",
            "along <line> <line-guide>\nalong <arc> <arc-guide>",
            "along CD AB",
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
            "Place a new point on a line or arc's continuation, at a named point or the first forward hit on a bounded curve.",
            "[construction] point <name> = extended(<line | arc>, <point | bounded-curve>)",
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
            "symmetric <a> <b> about <line | X | Y> [reversed]\nsymmetric <a> <b> around <point-ref> [reversed]",
            "symmetric A B about Y",
        ),
        Kind::Length => (
            "Set or bound the length along a segment or arc. The target can be a length expression or a scaled and offset measurement.",
            "length <segment | arc> <op> <target>\n<op> = = | >= | <=\n<target> = <length> | [<factor>*]<measure>[±<offset>]",
            "length AB = 8",
        ),
        Kind::Distance => (
            "Drive a point span, signed offset or signed projection. For a directed line, its left side is positive. Left and right keep a point on the chosen side.",
            "distance <point-ref> [<point-ref | line | X | Y>] <op> <target>\ndistance <point-ref> <point-ref> along <line | X | Y> <op> <target>\n(left | right) <point-ref> of <line | X | Y>\n<op> = = | >= | <=\n<target> = <length> | [<factor>*]<measure>[±<offset>]",
            "distance A B = 8",
        ),
        Kind::Radius => (
            "Drive a circle or arc radius, or a conic's size property. Set a value, compare with another measurement or apply a bound.",
            "<round>.radius <op> <target>\n<ellipse>.(major | minor) <op> <target>\n<parabola>.focal <op> <target>\n<hyperbola>.(transverse | conjugate) <op> <target>\n<op> = = | >= | <=\n<target> = <length> | [<factor>*]<measure>[±<offset>]",
            "H.radius = 2",
        ),
        Kind::Diameter => (
            "Drive the diameter of a circle or arc. Set a value, compare with another measurement or apply a bound.",
            "<circle | arc>.diameter <op> <target>\n<op> = = | >= | <=\n<target> = <length> | [<factor>*]<measure>[±<offset>]",
            "H.diameter = 4",
        ),
        Kind::Angle => (
            "Set or bound a directed turn. Positive angles turn clockwise. One direction is measured from positive X. At a contact, use each curve's tangent.",
            "angle [<from>] <to> = <angle> | angle [<from>] <to>\nangle <curve> <curve> at <point-ref> = <angle> | angle [<from>] <to>\nangle [<from>] <to> <bound> <angle>\nangle <curve> <curve> at <point-ref> <bound> <angle>\n<bound> = >= | <=",
            "angle AB = 30",
        ),
        Kind::Sweep => (
            "Set the signed sweep of a circular arc or trimmed ellipse. Positive values turn clockwise. Circular arcs also accept bounds.",
            "<arc | trimmed-ellipse>.sweep = <angle>\n<arc>.sweep >= | <= <angle>",
            "Cap.sweep = -90",
        ),
        Kind::Snap => (
            "Require each listed point reference to land on the sketch's declared grid. This applies to every solution.",
            "snap <point-ref>[, <point-ref> …]",
            "snap P",
        ),
        Kind::Gap => (
            "Drive signed clearance. Lines become parallel, line-to-round clearance is measured from the supporting line, and round pairs use external or internal clearance. A line and round curve can appear in either order. Use .support on an arc to measure against its full circle.",
            "gap <line> <line> <comparison>\ngap <line> <round> [left | right] <comparison>\ngap <round> <round> (external | internal) <comparison>\n<comparison> = = <length> | (>= | <=) <target>\n<target> = <length> | [<factor>*]<measure>[±<offset>]",
            "gap AB H = 1",
        ),
        Kind::Tangent => (
            "Make two curves touch with a common tangent. A line and round curve can appear in either order. Use .support to extend a bounded operand. With a conic or spline, name the contact point.",
            "tangent <line[.support]> <round> [left | right] [at <point-ref>]\ntangent <round> <round> (external | internal) [at <point-ref>]\ntangent <conic-or-spline> <curve> at <point-ref>",
            "tangent AB H",
        ),
        Kind::Continuity => (
            "Join the first spline's end to the second's start. Choose matching tangent directions, derivatives or signed curvature.",
            "smooth <first-spline> <next-spline> tangent | derivative | curvature",
            "smooth First Next tangent",
        ),
        Kind::Refraction => (
            "Join two directed rays at a straight interface. The ratio is the outgoing refractive index divided by the incoming index.",
            "refract <incoming> <outgoing> at <point-ref> across <line[.support]> ratio <value>",
            "refract AB CD at B across EF ratio 2",
        ),
    };
    Card {
        description,
        syntax,
        example,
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
            let card = get(kind);
            let source = if kind == Kind::Extended {
                format!("{sketch}    {}\n", card.example)
            } else {
                let rows: String = card
                    .example
                    .lines()
                    .map(|row| format!("        {row}\n"))
                    .collect();
                format!("{sketch}    constrain\n{rows}")
            };
            let (_, map) = geomera::parse_with_source_map(&source)
                .unwrap_or_else(|error| panic!("{}: {error}", card.example));
            assert!(
                map.constraints().iter().any(|source| source.kind == kind),
                "expected {kind:?} for {:?}",
                card.example,
            );
        }
    }
}
