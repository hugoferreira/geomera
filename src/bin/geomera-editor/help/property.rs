mod illustration;

use super::{Card, Footnote, Snippet};
use geomera::SourceProperty;
use illustration::Illustration;

pub(super) struct Property {
    kind: SourceProperty,
    pub(super) title: &'static str,
    description: &'static str,
    syntax: &'static str,
    note: Option<&'static str>,
    pub(super) illustration: Illustration,
}

impl Property {
    const fn new(
        kind: SourceProperty,
        title: &'static str,
        description: &'static str,
        syntax: &'static str,
        illustration: Illustration,
    ) -> Self {
        Self {
            kind,
            title,
            description,
            syntax,
            note: None,
            illustration,
        }
    }

    pub(super) fn for_kind(kind: SourceProperty) -> Option<&'static Self> {
        PROPERTIES.iter().find(|property| property.kind == kind)
    }

    pub(super) fn card(&self) -> Card {
        Card {
            title: self.title,
            subtitle: self.illustration.role(),
            description: self.description,
            syntax: Snippet::new(self.syntax).with_entities(
                &["A", "P"],
                &["Bore", "Cap", "Edge", "H", "Reflector", "Rim"],
            ),
            footnote: self.note.map_or(Footnote::None, Footnote::Note),
        }
    }
}

use Illustration::*;

static PROPERTIES: &[Property] = &[
    Property::new(
        SourceProperty::Start,
        ".start",
        "Use the first named endpoint of a line or a path with endpoints as a point reference.",
        "P = Edge.start\nP = Cap.start",
        PathStart,
    ),
    Property::new(
        SourceProperty::End,
        ".end",
        "Use the last named endpoint of a line or a path with endpoints as a point reference.",
        "P = Edge.end\nP = Cap.end",
        PathEnd,
    ),
    Property {
        note: Some("These examples place the center at A or on the X axis."),
        ..Property::new(
            SourceProperty::Center,
            ".center",
            "Use the center of a circle, circular arc, ellipse, or hyperbola wherever a point reference is accepted.",
            "H.center = A\non H.center X",
            Center,
        )
    },
    Property::new(
        SourceProperty::Length,
        ".length",
        "Measure or drive the length along a line or circular arc.",
        "Edge.length = 20",
        Length,
    ),
    Property::new(
        SourceProperty::Radius,
        ".radius",
        "Measure or constrain the distance from a circle or circular arc's center to its edge.",
        "H.radius = 5\nCap.radius = H.radius",
        Radius,
    ),
    Property::new(
        SourceProperty::Diameter,
        ".diameter",
        "Measure or constrain the distance across a circle or circular arc's supporting circle, through its center.",
        "H.diameter = 10\nCap.diameter = H.diameter",
        Diameter,
    ),
    Property::new(
        SourceProperty::Sweep,
        ".sweep",
        "Measure or constrain the signed turn from the start to the end of an arc or trimmed ellipse. Positive values turn clockwise.",
        "Cap.sweep = 90\nCap.sweep <= 180",
        Sweep,
    ),
    Property::new(
        SourceProperty::Major,
        ".major",
        "Measure or constrain the longer semiaxis of an ellipse, from its center to the major tip.",
        "Bore.major = 8",
        Major,
    ),
    Property::new(
        SourceProperty::Minor,
        ".minor",
        "Measure or constrain the shorter semiaxis of an ellipse, from its center to the minor tip.",
        "Bore.minor = 4",
        Minor,
    ),
    Property::new(
        SourceProperty::Focus1,
        ".focus1",
        "Place a point at the focus toward the named major tip of an ellipse or the selected vertex of a hyperbola.",
        "P = Bore.focus1\nP = Rim.focus1",
        Focus1,
    ),
    Property::new(
        SourceProperty::Focus2,
        ".focus2",
        "Place a point at the opposite focus of an ellipse or hyperbola, across the center from the named major tip or selected vertex.",
        "P = Bore.focus2\nP = Rim.focus2",
        Focus2,
    ),
    Property::new(
        SourceProperty::Focus,
        ".focus",
        "Use the named focus of a parabola as a point reference.",
        "A = Reflector.focus\non Reflector.focus X",
        Focus,
    ),
    Property::new(
        SourceProperty::Vertex,
        ".vertex",
        "Use the named vertex of a parabola or the vertex on the selected hyperbola branch as a point reference.",
        "A = Reflector.vertex\nA = Rim.vertex",
        Vertex,
    ),
    Property::new(
        SourceProperty::Focal,
        ".focal",
        "Measure or constrain the distance from a parabola's vertex to its focus.",
        "Reflector.focal = 3",
        Focal,
    ),
    Property::new(
        SourceProperty::Transverse,
        ".transverse",
        "Measure or constrain a hyperbola's transverse semiaxis length, from the center to the selected vertex.",
        "Rim.transverse = 6",
        Transverse,
    ),
    Property::new(
        SourceProperty::Conjugate,
        ".conjugate",
        "Measure or constrain a hyperbola's conjugate semiaxis length, perpendicular to its transverse semiaxis.",
        "Rim.conjugate = 4",
        Conjugate,
    ),
    Property::new(
        SourceProperty::Support,
        ".support",
        "Use the supporting line or circle, or extend a trimmed curve to its guide. A point on the support can lie beyond the drawn span.",
        "on P Edge.support\non P Cap.support",
        Support,
    ),
    Property::new(
        SourceProperty::X,
        ".x",
        "Measure or constrain the horizontal coordinate of a point reference, relative to the origin.",
        "P.x = 5\nH.center.x = 5",
        X,
    ),
    Property::new(
        SourceProperty::Y,
        ".y",
        "Measure or constrain the vertical coordinate of a point reference, relative to the origin.",
        "P.y = 4\nH.center.y = 4",
        Y,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recognized_source_property_has_a_card() {
        let mut cards: Vec<_> = PROPERTIES
            .iter()
            .map(|property| property.kind.spelling())
            .collect();
        let mut properties: Vec<_> = geomera::source_properties().collect();
        cards.sort_unstable();
        properties.sort_unstable();
        assert_eq!(cards, properties);
        for card in PROPERTIES {
            assert_eq!(card.title.strip_prefix('.'), Some(card.kind.spelling()));
        }
    }

    #[test]
    fn all_property_examples_parse() {
        let fixture = "\
sketch properties
    point A, B, O, P, Q, V, F
    line Edge = A -- B
    arc Cap = A -- B around O
    circle H
    ellipse Bore = O axes A B
    parabola Reflector = V focus F from P to Q
    hyperbola Rim = O axes A B from P to Q
    constrain
";
        for property in PROPERTIES {
            for example in property.syntax.lines() {
                let source = format!("{fixture}        {example}\n");
                geomera::parse(&source).unwrap_or_else(|error| panic!("{example}: {error}"));
            }
        }
    }
}
