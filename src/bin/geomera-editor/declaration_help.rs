mod drawing;

use crate::constraint_help;
use eframe::egui::{self, Label, Ui};
use egui_pop_core::theme::Tokens;
use geomera::SourceEntityKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declaration {
    Point,
    Line,
    Arc,
    Circle,
    Ellipse,
    Parabola,
    Hyperbola,
    Spline,
}

struct Card {
    title: &'static str,
    description: &'static str,
    syntax: &'static str,
    note: &'static str,
}

impl Declaration {
    pub(super) fn paint_icon(self, painter: &egui::Painter, rect: egui::Rect, ink: egui::Color32) {
        drawing::icon(self, painter, rect, ink);
    }

    pub(super) fn at(line: &str, byte: usize) -> Option<Self> {
        let code = line.split('#').next()?;
        let mut head = code.trim_start();
        if let Some(rest) = head.strip_prefix("construction")
            && rest.starts_with(char::is_whitespace)
        {
            head = rest.trim_start();
        }
        let end = head.find(char::is_whitespace).unwrap_or(head.len());
        let start = code.len() - head.len();
        if !(start..=start + end).contains(&byte) || head[end..].trim_start().starts_with('=') {
            return None;
        }
        match &head[..end] {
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

    fn card(self) -> Card {
        let (title, description, syntax, note) = match self {
            Self::Point => (
                "Point",
                "Declare one or more named points. Constraints determine their positions.",
                "point A, B\npoint P = intersection(Edge, Cap.support)\npoint Hit = extended(Edge, Boundary)",
                "Use intersection to place a point on two paths, or extended to find a hit past a guide's end.",
            ),
            Self::Line => (
                "Line",
                "Declare a straight segment between two named points. Reuse a point name to join it to another path.",
                "line Edge = A -- B\nline Edge = A --- B",
                "Use --- for a dashed stroke.",
            ),
            Self::Arc => (
                "Circular arc",
                "Declare an arc from A to B about center O. Both endpoints stay the same distance from O.",
                "arc Cap = A -- B around O\narc Cap = A -- B",
                "Omit the center when along or continue supplies it. Use --- for a dashed stroke.",
            ),
            Self::Circle => (
                "Circle",
                "Declare a full circle. Set its center and size in the constrain block.",
                "circle H\ncircle H, J",
                "Use .center with .radius or .diameter to define it.",
            ),
            Self::Ellipse => (
                "Ellipse",
                "Start with a center O and perpendicular semiaxis tips A and B. A marks the major semiaxis.",
                "ellipse Bore = O axes A B\nellipse Rim = Bore from P to Q",
                "Use an existing ellipse to trim a path between two points on it.",
            ),
            Self::Parabola => (
                "Parabola",
                "Declare a bounded parabola with vertex V, focus F, and endpoints P and Q.",
                "parabola Reflector = V focus F from P to Q",
                "The axis points from V toward F. Use .focal to constrain their distance.",
            ),
            Self::Hyperbola => (
                "Hyperbola",
                "Declare a bounded hyperbola with center O. A is the vertex of the selected branch and B is the conjugate semiaxis tip.",
                "hyperbola Rim = O axes A B from P to Q",
                "P and Q set the interval along the branch toward A.",
            ),
            Self::Spline => (
                "Spline",
                "Declare a cubic Bézier with four control points. The first and last are endpoints, and the middle controls shape the path.",
                "spline Belt = controls A, B, C, D\nspline Rim = controls P, Q, R degree 2 weights 1, 0.7071, 1 knots 0, 0, 0, 1, 1, 1\nspline Trim = Belt from P to Q",
                "Supply degree, weights and knots for a rational spline, or name an existing spline to trim it.",
            ),
        };
        Card {
            title,
            description,
            syntax,
            note,
        }
    }

    pub(super) fn show(self, ui: &mut Ui, tokens: &Tokens) {
        let card = self.card();
        ui.set_width(constraint_help::width(ui.ctx()));
        ui.spacing_mut().item_spacing.y = 7.0;
        let subtitle = if self == Self::Point {
            "Point declaration"
        } else {
            "Path declaration"
        };
        constraint_help::header(ui, tokens, card.title, subtitle, |painter, rect, ink| {
            drawing::icon(self, painter, rect, ink);
        });
        ui.add(Label::new(card.description).wrap());
        constraint_help::inset(tokens).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let code =
                constraint_help::syntax_layout_with_entities(ui, tokens, card.syntax, |name| {
                    match name {
                        "A" | "B" | "C" | "D" | "F" | "O" | "P" | "Q" | "R" | "V" => {
                            Some(SourceEntityKind::Point)
                        }
                        "Belt" | "Bore" | "Boundary" | "Cap" | "Edge" => {
                            Some(SourceEntityKind::Path)
                        }
                        _ => None,
                    }
                });
            ui.add(Label::new(code).wrap());
        });
        ui.add(Label::new(eframe::egui::RichText::new(card.note).color(tokens.text.muted)).wrap());
        drawing::preview(self, ui, tokens);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declaration_hover_targets_the_keyword_and_works_during_edits() {
        for (source, word, expected) in [
            ("    point", "point", Some(Declaration::Point)),
            ("    line Edge = A -- B", "line", Some(Declaration::Line)),
            (
                "    construction arc Cap = A -- B",
                "arc",
                Some(Declaration::Arc),
            ),
            ("    circle H", "circle", Some(Declaration::Circle)),
            (
                "    ellipse Bore = O axes A B",
                "ellipse",
                Some(Declaration::Ellipse),
            ),
            (
                "    parabola Rim = V focus F from P to Q",
                "parabola",
                Some(Declaration::Parabola),
            ),
            (
                "    hyperbola Rim = O axes A B from P to Q",
                "hyperbola",
                Some(Declaration::Hyperbola),
            ),
            ("    spline", "spline", Some(Declaration::Spline)),
            ("    # line Edge = A -- B", "line", None),
            ("    line = origin", "line", None),
            ("    line Edge = A -- B", "Edge", None),
            ("    arc Cap = A -- B around O", "around", None),
        ] {
            let start = source.find(word).unwrap();
            assert_eq!(Declaration::at(source, start + 1), expected, "{source}");
            assert_eq!(
                Declaration::at(source, start + word.len()),
                expected,
                "{source}"
            );
        }
    }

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
            for row in kind.card().syntax.lines() {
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
