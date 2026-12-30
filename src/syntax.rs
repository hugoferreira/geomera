//! Lexical spellings shared by the sketch parser and editor.
use crate::grid::{HEXAGONAL, SQUARE, TRIANGULAR};
use std::ops::Range;

macro_rules! spellings {
    ($name:ident { $($variant:ident => $text:tt),+ $(,)? } $(; $catalog:ident)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum $name { $($variant),+ }

        impl $name {
            spellings!(@catalog [$($variant),+] $($catalog)?);

            pub(super) fn parse(text: &str) -> Option<Self> {
                match text {
                    $( $text => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn spelling(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }
    };
    (@catalog [$($variant:ident),+] $catalog:ident) => {
        const $catalog: &'static [Self] = &[$(Self::$variant),+];
    };
    (@catalog [$($variant:ident),+]) => {};
}

const RADIUS: &str = "radius";

spellings!(Keyword {
    Sketch => "sketch",
    Units => "units",
    Grid => "grid",
    Snap => "snap",
    Square => SQUARE,
    Triangular => TRIANGULAR,
    Hexagonal => HEXAGONAL,
    Point => "point",
    Line => "line",
    Circle => "circle",
    Arc => "arc",
    Construction => "construction",
    Constrain => "constrain",
    Render => "render",
    Dimension => "dimension",
    Dimensions => "dimensions",
    Centerline => "centerline",
    Centermark => "centermark",
    Cutline => "cutline",
    Hatch => "hatch",
    Spacing => "spacing",
    On => "on",
    Off => "off",
    Prefer => "prefer",
    Rigid => "rigid",
    Origin => "origin",
    XAxis => "x_axis",
    YAxis => "y_axis",
    Horizontal => "horizontal",
    Vertical => "vertical",
    Parallel => "parallel",
    Perpendicular => "perpendicular",
    Length => "length",
    Distance => "distance",
    Angle => "angle",
    Gap => "gap",
    Tangent => "tangent",
    Collinear => "collinear",
    Symmetric => "symmetric",
    Midpoint => "midpoint",
    Along => "along",
    At => "at",
    Left => "left",
    Right => "right",
    Above => "above",
    Below => "below",
    Internal => "internal",
    External => "external",
    Supporting => "supporting",
    About => "about",
    Around => "around",
    Reversed => "reversed",
    Radius => RADIUS,
}; ALL);

impl Keyword {
    fn help(self) -> (&'static str, &'static str) {
        match self {
            Self::Sketch => ("sketch bracket", "Start a sketch and give it a name."),
            Self::Units => (
                "units mm",
                "Set the units for coordinates and lengths. Choose mm, cm, m, or in.",
            ),
            Self::Grid => (
                "grid 5",
                "Set the grid spacing in sketch units. The default shape is square.",
            ),
            Self::Snap => (
                "snap A, B, Hole.center",
                "Require the listed point references to lie on the declared grid.",
            ),
            Self::Square => ("grid 5 square", "Use the default square grid."),
            Self::Triangular => (
                "grid 5 triangular",
                "Use the vertices of equilateral triangles as grid sites.",
            ),
            Self::Hexagonal => (
                "grid 5 hexagonal",
                "Use the corners of a honeycomb as grid sites.",
            ),
            Self::Point => (
                "point A, B",
                "Declare named points. Constraints determine their positions.",
            ),
            Self::Line => (
                "line AB = A -- B",
                "Declare a finite segment between two named points.",
            ),
            Self::Circle => (
                "circle Hole",
                "Declare a circle whose center and size can be constrained.",
            ),
            Self::Arc => (
                "arc Cap = A -- B around O",
                "Declare a circular arc with two endpoints and a center.",
            ),
            Self::Construction => (
                "construction line Guide = A -- B",
                "Mark geometry as a reference for constraints. Construction geometry is excluded from profiles and hidden by default.",
            ),
            Self::Constrain => (
                "constrain",
                "Start a block of relationships that determine the sketch geometry.",
            ),
            Self::Render => (
                "render",
                "Start a block of drawing options, annotations, and hatching.",
            ),
            Self::Dimension => (
                "dimension length AB above",
                "Annotate one solved measurement. A dimension row adds no constraint.",
            ),
            Self::Dimensions => (
                "dimensions on",
                "Show automatic dimensions, or toggle the visibility of explicit dimension rows.",
            ),
            Self::Centerline => (
                "centerline A B",
                "Draw a long–short centerline between two solved point references.",
            ),
            Self::Centermark => (
                "centermark Hole",
                "Draw a cross at the solved center of a circle or arc.",
            ),
            Self::Cutline => (
                "cutline B Bottom Top left",
                "Mark a cutting plane with matching labels and arrows pointing to the chosen side of the directed span.",
            ),
            Self::Hatch => (
                "hatch Wall",
                "Fill the selected closed profile with strokes, leaving holes clear. Name a curve on its outer boundary.",
            ),
            Self::Spacing => (
                "hatch Wall spacing 2",
                "Set the perpendicular distance between hatch strokes in sketch units.",
            ),
            Self::On => (
                "on P AB",
                "Place a point on a curve or axis. In a render setting, on enables the option.",
            ),
            Self::Off => ("dimensions off", "Hide the selected rendering option."),
            Self::Prefer => (
                "prefer A.y = 10",
                "Give the solver a soft target for choosing among feasible shapes.",
            ),
            Self::Rigid => (
                "rigid",
                "Preserve a group's shape and handedness while letting it move and rotate.",
            ),
            Self::Origin => ("A = origin", "Use the point at (0, 0)."),
            Self::XAxis => (
                "on P x_axis",
                "Refer to the built-in horizontal axis when no entity has this name.",
            ),
            Self::YAxis => (
                "on P y_axis",
                "Refer to the built-in vertical axis when no entity has this name.",
            ),
            Self::Horizontal => (
                "horizontal AB",
                "Give the endpoints of a segment, or two named points, the same Y coordinate.",
            ),
            Self::Vertical => (
                "vertical AB",
                "Give the endpoints of a segment, or two named points, the same X coordinate.",
            ),
            Self::Parallel => (
                "parallel AB CD",
                "Give two segments parallel supporting directions.",
            ),
            Self::Perpendicular => (
                "perpendicular AB CD",
                "Make the directions of two segments meet at a right angle.",
            ),
            Self::Length => (
                "length AB = 80",
                "Measure the length along a segment or circular arc.",
            ),
            Self::Distance => (
                "distance A B = 10",
                "Measure a distance between points, a signed offset from a line, or a projection along a direction.",
            ),
            Self::Angle => (
                "angle AB CD = 30",
                "Measure a turn in degrees. Positive angles turn clockwise. In a hatch row, angle sets the stroke direction.",
            ),
            Self::Gap => (
                "gap AB H right = 3",
                "Measure boundary clearance or the signed offset between parallel supporting lines.",
            ),
            Self::Tangent => (
                "tangent AB H",
                "Require curves to touch with a common tangent.",
            ),
            Self::Collinear => (
                "collinear A B C",
                "Place three points or two segments on one supporting line.",
            ),
            Self::Symmetric => (
                "symmetric A B about x_axis",
                "Relate geometry by reflection about a line or by central symmetry around a point.",
            ),
            Self::Midpoint => (
                "M = midpoint(A, B)",
                "Use the point halfway between two points or halfway along an arc's sweep.",
            ),
            Self::Along => (
                "distance A B along x_axis = 10",
                "Project the displacement onto the named direction.",
            ),
            Self::At => (
                "tangent AB H at P",
                "Name the point where the two operands make contact.",
            ),
            Self::Left => (
                "dimension length Edge left",
                "Choose the left side of a directed contact line or the negative X side of a dimension.",
            ),
            Self::Right => (
                "dimension length Edge right",
                "Choose the right side of a directed contact line or the positive X side of a dimension.",
            ),
            Self::Above => (
                "dimension length AB above 12",
                "Place the dimension on the positive Y side. An optional number fixes the perpendicular offset in sketch units.",
            ),
            Self::Below => (
                "dimension length AB below",
                "Place the dimension on the negative Y side. An optional number fixes the perpendicular offset in sketch units.",
            ),
            Self::Internal => (
                "tangent Outer Inner internal",
                "Use the contact or clearance configuration where the first round curve encloses the second.",
            ),
            Self::External => (
                "tangent A B external",
                "Use the contact or clearance configuration on the outside of both round curves.",
            ),
            Self::Supporting => (
                "on P AB.support",
                "Use the whole supporting line or circle. The .support suffix makes the intended operand explicit.",
            ),
            Self::About => (
                "symmetric A B about x_axis",
                "Choose the line or axis used as the mirror.",
            ),
            Self::Around => (
                "arc Cap = A -- B around O",
                "Name an arc's center or the center of a central symmetry relation.",
            ),
            Self::Reversed => (
                "symmetric AB CD about x_axis reversed",
                "Exchange the second operand's endpoint correspondence in a symmetry relation.",
            ),
            Self::Radius => (
                "Hole = (2, 3) radius 1",
                "Set the radius of a circle after its fixed center.",
            ),
        }
    }
}

spellings!(Symbol {
    Equal => "=",
    AtLeast => ">=",
    Line => "--",
    DashedLine => "---",
    Open => "(",
    Close => ")",
    Comma => ",",
    Add => "+",
    Subtract => "-",
    Multiply => "*",
});

spellings!(Property {
    Start => "start",
    End => "end",
    Center => "center",
    Radius => RADIUS,
    Diameter => "diameter",
    Sweep => "sweep",
    Support => "support",
    X => "x",
    Y => "y",
}; ALL);

impl Property {
    pub(super) fn circle_size(text: &str) -> Option<(&str, Self)> {
        Self::split(text).filter(|(_, property)| matches!(property, Self::Radius | Self::Diameter))
    }

    pub(super) fn split(text: &str) -> Option<(&str, Self)> {
        let (name, property) = text.rsplit_once('.')?;
        Some((name, Self::parse(property)?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token<'a> {
    Word(Keyword),
    Punct(Symbol),
    Text(&'a str),
}

impl<'a> Token<'a> {
    pub(super) fn text(self) -> &'a str {
        match self {
            Self::Word(keyword) => keyword.spelling(),
            Self::Punct(symbol) => symbol.spelling(),
            Self::Text(text) => text,
        }
    }
}

impl Symbol {
    fn prefix(text: &str) -> Option<(Self, usize)> {
        [3, 2, 1].into_iter().find_map(|len| {
            let symbol = Self::parse(text.get(..len)?)?;
            Some((symbol, len))
        })
    }
}

fn number_prefix(text: &str, allow_sign: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let sign = usize::from(allow_sign && matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |offset: usize| {
        bytes[offset..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let integer = digits(sign);
    let mut end = sign + integer;
    let mut fraction = 0;
    if bytes.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        end += 1 + fraction;
    }
    if integer + fraction == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let size = digits(exponent);
        if size > 0 {
            end = exponent + size;
        }
    }
    Some(end)
}

pub(super) fn tokens(mut text: &str) -> impl Iterator<Item = (Token<'_>, Range<usize>)> {
    let total = text.len();
    text = text.trim_start();
    let first = total - text.len();
    let mut allow_sign = true;
    let mut after_close = false;
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let start = total - text.len();
        if let Some(len) = number_prefix(text, allow_sign) {
            let (number, rest) = text.split_at(len);
            text = rest;
            allow_sign = false;
            after_close = false;
            return Some((Token::Text(number), start..start + len));
        }
        if let Some((mut symbol, mut len)) = Symbol::prefix(text) {
            if symbol == Symbol::Line && !allow_sign && number_prefix(&text[1..], true).is_some() {
                // A connector cannot lead into a number, but subtraction can.
                (symbol, len) = (Symbol::Subtract, 1);
            }
            text = &text[len..];
            allow_sign = !matches!(symbol, Symbol::Close);
            after_close = symbol == Symbol::Close;
            return Some((Token::Punct(symbol), start..start + len));
        }
        let len = text
            .char_indices()
            .skip(1)
            .find(|&(index, ch)| ch.is_whitespace() || Symbol::prefix(&text[index..]).is_some())
            .map_or(text.len(), |(index, _)| index);
        let (spelling, rest) = text.split_at(len);
        text = rest;
        let token = Keyword::parse(spelling)
            .map(Token::Word)
            .unwrap_or(Token::Text(spelling));
        allow_sign = start == first && token == Token::Word(Keyword::Grid)
            || after_close && token == Token::Word(Keyword::Radius);
        after_close = false;
        Some((token, start..start + len))
    })
}

/// The byte range and kind of a source highlight in a single sketch line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceHighlight {
    Keyword(Range<usize>),
    Comment(Range<usize>),
}

/// Contextual help for a keyword at a byte column in a source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceKeywordHelp {
    pub bytes: Range<usize>,
    pub example: &'static str,
    pub description: &'static str,
}

/// Spellings recognized as sketch language keywords.
pub fn source_keywords() -> impl Iterator<Item = &'static str> {
    Keyword::ALL.iter().copied().map(Keyword::spelling)
}

/// Spellings recognized after an entity name and a dot.
pub fn source_properties() -> impl Iterator<Item = &'static str> {
    Property::ALL.iter().copied().map(Property::spelling)
}

/// Find keyword help using the same source roles as syntax highlighting.
pub fn source_keyword_help(line: &str, byte: usize) -> Option<SourceKeywordHelp> {
    let (keyword, bytes) = keyword_spans(line)
        .into_iter()
        .find(|(_, bytes)| bytes.contains(&byte))?;
    let (example, description) = keyword.help();
    Some(SourceKeywordHelp {
        bytes,
        example,
        description,
    })
}

/// Highlight statement keywords without treating keyword-named operands as reserved.
pub fn source_highlights(line: &str) -> impl Iterator<Item = SourceHighlight> {
    keyword_spans(line)
        .into_iter()
        .map(|(_, range)| SourceHighlight::Keyword(range))
        .chain(
            line.find('#')
                .map(|offset| SourceHighlight::Comment(offset..line.len())),
        )
}

fn keyword_spans(line: &str) -> Vec<(Keyword, Range<usize>)> {
    use Keyword as K;
    use Token::{Punct, Word};

    let code = line.split('#').next().unwrap_or_default();
    let (tokens, spans): (Vec<_>, Vec<_>) = tokens(code).unzip();
    let mut marked = Vec::new();
    let mut mark = |index: usize| {
        if let Some(&Word(keyword)) = tokens.get(index) {
            marked.push((keyword, spans[index].clone()));
        }
    };
    let start = usize::from(
        matches!(tokens.first(), Some(Word(K::Prefer | K::Construction)))
            && !matches!(tokens.get(1), Some(Punct(Symbol::Equal))),
    );
    if start == 1 {
        mark(0);
    }
    let statement = &tokens[start..];
    if !matches!(statement.get(1), Some(Punct(Symbol::Equal))) {
        mark(start);
    }

    let mut modifier = |index| mark(start + index);
    match statement {
        [
            Word(K::Grid),
            Token::Text(spacing),
            Word(K::Square | K::Triangular | K::Hexagonal),
        ] if spacing.parse::<f64>().is_ok() => modifier(2),
        [
            Word(K::Arc),
            _,
            Punct(Symbol::Equal),
            _,
            Punct(Symbol::Line | Symbol::DashedLine),
            _,
            Word(K::Around),
            ..,
        ] => modifier(6),
        [_, Punct(Symbol::Equal), values @ ..] if matches!(values, [Punct(Symbol::Open), ..]) => {
            for (index, pair) in values.windows(2).enumerate() {
                if matches!(pair, [Punct(Symbol::Close), Word(K::Around | K::Radius)]) {
                    modifier(index + 3);
                }
            }
        }
        [
            Word(K::Symmetric),
            _,
            _,
            Word(K::About | K::Around),
            _,
            rest @ ..,
        ] => {
            modifier(3);
            if matches!(rest, [Word(K::Reversed)]) {
                modifier(5);
            }
        }
        [Word(K::On), _, Word(K::Supporting), _] => modifier(2),
        [Word(K::Dimensions), Word(K::On | K::Off)] => modifier(1),
        [Word(K::Cutline), _, _, _, Word(K::Left | K::Right)] => modifier(4),
        [Word(K::Hatch), _, settings @ ..] => {
            let mut index = 0;
            while let [Word(K::Angle | K::Spacing), value @ ..] = &settings[index..] {
                modifier(index + 2);
                let sign = usize::from(matches!(
                    value.first(),
                    Some(Punct(Symbol::Add | Symbol::Subtract))
                ));
                if value.len() <= sign {
                    break;
                }
                index += 2 + sign;
            }
        }
        [Word(K::Dimension), measurement @ ..] => {
            if matches!(
                measurement.first(),
                Some(Word(K::Length | K::Distance | K::Angle))
            ) {
                modifier(1);
            }
            let side = match measurement {
                [Word(K::Length), _, ..] => 3,
                [Word(K::Distance), _, _, Word(K::Along), _, ..] => {
                    modifier(4);
                    6
                }
                [Word(K::Distance), _, _, ..] => 4,
                _ => return marked,
            };
            if matches!(
                statement.get(side),
                Some(Word(K::Above | K::Below | K::Left | K::Right))
            ) {
                modifier(side);
            }
        }
        [Word(K::Tangent), operands @ ..] => contact_modifiers(operands, &mut modifier),
        [Word(K::Gap), operands @ ..] => {
            let limit = operands
                .iter()
                .position(|token| *token == Punct(Symbol::Equal))
                .unwrap_or(operands.len());
            contact_modifiers(&operands[..limit], &mut modifier);
        }
        [Word(K::Distance), _, _, Word(K::Along), _, ..] => modifier(3),
        [Word(K::Angle), _, _, Word(K::At), _, ..] => modifier(3),
        [_, Punct(Symbol::Equal), Word(K::Origin)] => modifier(2),
        [
            _,
            Punct(Symbol::Equal),
            Word(K::Midpoint),
            Punct(Symbol::Open),
            ..,
        ] => modifier(2),
        _ => {}
    }
    // A measurement on the right-hand side has the same meaning as on the left.
    let measurement = matches!(
        statement.first(),
        Some(Word(K::Length | K::Distance | K::Angle))
    ) && !matches!(statement.get(1), Some(Punct(Symbol::Equal)));
    if (measurement
        || statement
            .first()
            .is_some_and(|token| Property::circle_size(token.text()).is_some()))
        && let Some(equal) = statement
            .iter()
            .position(|token| *token == Punct(Symbol::Equal))
    {
        let rhs = &statement[equal + 1..];
        let factor = if matches!(rhs, [_, Punct(Symbol::Multiply), ..]) {
            2
        } else {
            0
        };
        if matches!(
            rhs.get(factor..),
            Some([Word(K::Length | K::Distance | K::Angle), _, ..])
        ) {
            modifier(equal + 1 + factor);
            if matches!(
                rhs.get(factor..),
                Some([Word(K::Distance), _, _, Word(K::Along), _, ..])
            ) {
                modifier(equal + 4 + factor);
            }
        }
    }
    marked
}

fn contact_modifiers(tokens: &[Token<'_>], mark: &mut impl FnMut(usize)) {
    use Keyword as K;
    use Token::Word;

    let (pair, at) = match tokens {
        [pair @ .., Word(K::At), _] if pair.len() >= 2 => (pair, Some(pair.len() + 1)),
        tokens => (tokens, None),
    };
    match pair {
        [
            Word(K::Supporting),
            _,
            _,
            Word(K::Left | K::Right | K::Internal | K::External),
        ] => {
            mark(1);
            mark(4);
        }
        [
            first,
            _,
            Word(K::Left | K::Right | K::Internal | K::External),
        ] if *first != Word(K::Supporting) => mark(3),
        _ => {}
    }
    if let Some(at) = at {
        mark(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_keywords_and_comments_without_reserving_point_names() {
        let spans = source_highlights("    prefer distance A B=2 # check").collect::<Vec<_>>();
        assert_eq!(
            spans,
            [
                SourceHighlight::Keyword(4..10),
                SourceHighlight::Keyword(11..19),
                SourceHighlight::Comment(26..33)
            ]
        );
        assert_eq!(
            source_highlights("    distance = origin").collect::<Vec<_>>(),
            [SourceHighlight::Keyword(15..21)]
        );
    }

    #[test]
    fn grid_shape_help_follows_the_declaration_role() {
        let declaration = "    grid +2.5 hexagonal";
        let offset = declaration.find("hexagonal").unwrap();
        let help = source_keyword_help(declaration, offset).unwrap();
        assert_eq!(help.example, "grid 5 hexagonal");
        assert!(source_keyword_help("    point hexagonal", 10).is_none());
        assert!(source_keyword_help("    grid = origin", 4).is_none());
    }

    #[test]
    fn help_follows_keyword_roles_instead_of_matching_spelling() {
        let hatch = "    hatch hatch angle -30 spacing 2 # angle λ";
        let at = |line: &str, word: &str| source_keyword_help(line, line.find(word).unwrap());
        assert!(at(hatch, "hatch").unwrap().description.contains("profile"));
        assert!(
            at(hatch, "angle")
                .unwrap()
                .description
                .contains("clockwise")
        );
        assert!(
            at(hatch, "spacing")
                .unwrap()
                .description
                .contains("perpendicular")
        );
        assert!(source_keyword_help(hatch, hatch.find("hatch hatch").unwrap() + 6).is_none());
        assert!(source_keyword_help(hatch, hatch.rfind("angle").unwrap()).is_none());
        assert!(at("    line angle = A -- B", "angle").is_none());
        assert!(at("    dimension angle AB left", "left").is_none());
        assert!(at("    dimension length AB left", "left").is_some());
        assert!(at("    distance = length", "length").is_none());
        assert!(at("    length AB = 2*length CD+5", "length CD").is_some());
        assert!(at("    angle AB Cap at P = 30", "at P").is_some());
        assert!(at("    tangent supporting AB left", "left").is_none());
        assert!(at("    tangent AB H left at P", "left").is_some());
        assert!(at("    tangent AB H left at P", "at P").is_some());
        assert!(at("    construction off", "off").is_some());
        assert!(at("    C = midpoint(A, B)", "midpoint").is_some());
        assert!(at("    arc Cap = A -- B around O", "around").is_some());
    }

    #[test]
    fn highlights_assignment_modifiers_and_completes_only_current_keywords() {
        let line = "    prefer prefer = (4, 0) -- (0, 4) around (0, 0)";
        let spellings = source_highlights(line)
            .filter_map(|span| match span {
                SourceHighlight::Keyword(bytes) => Some(&line[bytes]),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(spellings, ["prefer", "around"]);
        let line = "    Hole = (2, 3) radius 1";
        let help = source_keyword_help(line, line.find("radius").unwrap()).unwrap();
        assert_eq!(help.example, "Hole = (2, 3) radius 1");
        assert!(!source_keywords().any(|word| word == "fix"));
    }

    #[test]
    fn recognizes_attached_punctuation_and_preserves_numeric_signs() {
        let tokens: Vec<_> = tokens("A=(+1e-2,-2) B---C length AB>=2")
            .map(|(token, _)| token)
            .collect();
        assert_eq!(
            tokens,
            [
                Token::Text("A"),
                Token::Punct(Symbol::Equal),
                Token::Punct(Symbol::Open),
                Token::Text("+1e-2"),
                Token::Punct(Symbol::Comma),
                Token::Text("-2"),
                Token::Punct(Symbol::Close),
                Token::Text("B"),
                Token::Punct(Symbol::DashedLine),
                Token::Text("C"),
                Token::Word(Keyword::Length),
                Token::Text("AB"),
                Token::Punct(Symbol::AtLeast),
                Token::Text("2"),
            ]
        );
    }
}
