mod drawing;

use super::{Card, Footnote, Snippet};

pub(super) use drawing::preview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Declaration {
    Point,
    Line,
    Arc,
    Circle,
    Ellipse,
    Parabola,
    Hyperbola,
    Spline,
}

impl Declaration {
    pub(super) fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword {
            "point" => Some(Self::Point),
            "line" => Some(Self::Line),
            "arc" => Some(Self::Arc),
            "circle" => Some(Self::Circle),
            "ellipse" => Some(Self::Ellipse),
            "parabola" => Some(Self::Parabola),
            "hyperbola" => Some(Self::Hyperbola),
            "spline" => Some(Self::Spline),
            _ => None,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Point => "Point",
            Self::Line => "Line",
            Self::Arc => "Circular arc",
            Self::Circle => "Circle",
            Self::Ellipse => "Ellipse",
            Self::Parabola => "Parabola",
            Self::Hyperbola => "Hyperbola",
            Self::Spline => "Spline",
        }
    }

    pub(super) fn card(self) -> Card {
        let (description, syntax, note) = match self {
            Self::Point => (
                "Declare one or more named points. Constraints determine their positions.",
                "point A, B\npoint P = intersection(Edge, Cap.support)\npoint Hit = extended(Edge, Boundary)",
                "Use intersection to place a point on two paths, or extended to find a hit past a guide's end.",
            ),
            Self::Line => (
                "Declare a straight segment between two named points. Reuse a point name to join it to another path.",
                "line Edge = A -- B\nline Edge = A --- B",
                "Use --- for a dashed stroke.",
            ),
            Self::Arc => (
                "Declare an arc from A to B about center O. Both endpoints stay the same distance from O.",
                "arc Cap = A -- B around O\narc Cap = A -- B",
                "Omit the center when along or continue supplies it. Use --- for a dashed stroke.",
            ),
            Self::Circle => (
                "Declare a full circle. Set its center and size in the constrain block.",
                "circle H\ncircle H, J",
                "Use .center with .radius or .diameter to define it.",
            ),
            Self::Ellipse => (
                "Start with a center O and perpendicular semiaxis tips A and B. A marks the major semiaxis.",
                "ellipse Bore = O axes A B\nellipse Rim = Bore from P to Q",
                "Use an existing ellipse to trim a path between two points on it.",
            ),
            Self::Parabola => (
                "Declare a bounded parabola with vertex V, focus F, and endpoints P and Q.",
                "parabola Reflector = V focus F from P to Q",
                "The axis points from V toward F. Use .focal to constrain their distance.",
            ),
            Self::Hyperbola => (
                "Declare a bounded hyperbola with center O. A is the vertex of the selected branch and B is the conjugate semiaxis tip.",
                "hyperbola Rim = O axes A B from P to Q",
                "P and Q set the interval along the branch toward A.",
            ),
            Self::Spline => (
                "Declare a cubic Bézier with four control points. The first and last are endpoints, and the middle controls shape the path.",
                "spline Belt = controls A, B, C, D\nspline Rim = controls P, Q, R degree 2 weights 1, 0.7071, 1 knots 0, 0, 0, 1, 1, 1\nspline Trim = Belt from P to Q",
                "Supply degree, weights and knots for a rational spline, or name an existing spline to trim it.",
            ),
        };
        Card {
            title: self.label(),
            subtitle: if self == Self::Point {
                "Point declaration"
            } else {
                "Path declaration"
            },
            description,
            syntax: Snippet::new(syntax).with_entities(
                &["A", "B", "C", "D", "F", "O", "P", "Q", "R", "V"],
                &["Belt", "Bore", "Boundary", "Cap", "Edge"],
            ),
            footnote: Footnote::Note(note),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_declaration_form_in_the_cards_parses() {
        let geometry = "    point A, B, C, D, F, O, P, Q, R, V\n";
        for kind in [
            Declaration::Point,
            Declaration::Line,
            Declaration::Arc,
            Declaration::Circle,
            Declaration::Ellipse,
            Declaration::Parabola,
            Declaration::Hyperbola,
            Declaration::Spline,
        ] {
            for row in kind.card().syntax.text.lines() {
                let guide = if row == "point A, B" {
                    ""
                } else if row.starts_with("point ") {
                    "    line Edge = A -- B\n    line Boundary = C -- D\n    arc Cap = B -- C around O\n"
                } else if row == "arc Cap = A -- B" {
                    "    arc Guide = C -- A around O\n"
                } else if row.starts_with("ellipse Rim ") {
                    "    ellipse Bore = O axes A B\n"
                } else if row.starts_with("spline Trim ") {
                    "    spline Belt = controls A, B, C, D\n"
                } else {
                    ""
                };
                let context = if row == "point A, B" {
                    ""
                } else if row.starts_with("point ") {
                    "    point A, B, C, D, O\n"
                } else {
                    geometry
                };
                let constraints = if row == "arc Cap = A -- B" {
                    "    constrain\n        continue Cap Guide\n"
                } else {
                    ""
                };
                let source =
                    format!("sketch declaration\n{context}{guide}    {row}\n{constraints}");
                geomera::parse(&source).unwrap_or_else(|error| panic!("{row}: {error}"));
            }
        }
    }
}
