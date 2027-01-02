//! Lexical spellings shared by the sketch parser and editor.
use crate::grid::{HEXAGONAL, SQUARE, TRIANGULAR};
use crate::parser::expression_tail;
use smallvec::SmallVec;
use std::ops::Range;

// Keep tuple boundaries available to the parser, completion, and source
// rewriting. Expression parsing validates the contents of each coordinate.
pub(crate) fn coordinate_tuple<'t, 's>(
    tokens: &'t [Token<'s>],
) -> Option<([&'t [Token<'s>]; 2], &'t [Token<'s>])> {
    use Symbol::{Close, Comma, Open};
    use Token::Punct;
    let [Punct(Open), body @ ..] = tokens else {
        return None;
    };
    if let [x, Punct(Comma), y, Punct(Close), tail @ ..] = body
        && !matches!((x, y), (Punct(_), _) | (_, Punct(_)))
    {
        return Some(([std::slice::from_ref(x), std::slice::from_ref(y)], tail));
    }
    let mut delimiters = top_level_tokens(body);
    let comma = delimiters.find(|(_, token)| matches!(token, Punct(Comma | Close)))?;
    if comma.1 != Punct(Comma) {
        return None;
    }
    let (end, _) = delimiters.find(|(_, token)| *token == Punct(Close))?;
    Some((
        [&body[..comma.0], &body[comma.0 + 1..end]],
        &body[end + 1..],
    ))
}

pub(crate) fn top_level_tokens<'s>(
    tokens: &[Token<'s>],
) -> impl Iterator<Item = (usize, Token<'s>)> {
    let mut depth: usize = 0;
    tokens
        .iter()
        .copied()
        .enumerate()
        .filter(move |&(_, token)| {
            let top_level = depth == 0;
            match token {
                Token::Punct(Symbol::Open) => depth += 1,
                Token::Punct(Symbol::Close) => depth = depth.saturating_sub(1),
                _ => {}
            }
            top_level
        })
}

pub(crate) fn measurement_factor<'t, 's>(
    tokens: &'t [Token<'s>],
    starts_measure: impl Fn(&[Token<'s>]) -> bool,
) -> Option<(&'t [Token<'s>], &'t [Token<'s>])> {
    top_level_tokens(tokens).find_map(|(index, token)| {
        let rest = &tokens[index + 1..];
        (index > 0 && token == Token::Punct(Symbol::Multiply) && starts_measure(rest))
            .then(|| (&tokens[..index], rest))
    })
}

macro_rules! spellings {
    ($visibility:vis $name:ident { $($variant:ident => $text:tt),+ $(,)? } $(; $catalog:ident)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $visibility enum $name { $($variant),+ }

        impl $name {
            spellings!(@catalog [$($variant),+] $($catalog)?);

            pub(super) fn parse(text: &str) -> Option<Self> {
                match text {
                    $( $text => Some(Self::$variant),)+
                    _ => None,
                }
            }

            $visibility const fn spelling(self) -> &'static str {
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
const DIAMETER: &str = "diameter";

spellings!(pub(super) Keyword {
    Sketch => "sketch",
    Units => "units",
    Param => "param",
    Reference => "reference",
    Area => "area",
    Perimeter => "perimeter",
    Grid => "grid",
    Snap => "snap",
    Square => SQUARE,
    Triangular => TRIANGULAR,
    Hexagonal => HEXAGONAL,
    Point => "point",
    Line => "line",
    Circle => "circle",
    Arc => "arc",
    Ellipse => "ellipse",
    Parabola => "parabola",
    Hyperbola => "hyperbola",
    Spline => "spline",
    Controls => "controls",
    Degree => "degree",
    Weights => "weights",
    Knots => "knots",
    Smooth => "smooth",
    Derivative => "derivative",
    Curvature => "curvature",
    Focus => "focus",
    Axes => "axes",
    From => "from",
    To => "to",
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
    Disabled => "disabled",
    Rigid => "rigid",
    Origin => "origin",
    XAxis => "X",
    YAxis => "Y",
    Horizontal => "horizontal",
    Vertical => "vertical",
    Parallel => "parallel",
    Perpendicular => "perpendicular",
    Length => "length",
    Distance => "distance",
    Offset => "offset",
    Projection => "projection",
    Diameter => DIAMETER,
    Angle => "angle",
    Gap => "gap",
    Tangent => "tangent",
    Refract => "refract",
    Across => "across",
    Ratio => "ratio",
    Collinear => "collinear",
    Symmetric => "symmetric",
    Midpoint => "midpoint",
    Intersection => "intersection",
    Extended => "extended",
    Along => "along",
    Before => "before",
    Continue => "continue",
    At => "at",
    Of => "of",
    Left => "left",
    Right => "right",
    Above => "above",
    Below => "below",
    Internal => "internal",
    External => "external",
    About => "about",
    Around => "around",
    Reversed => "reversed",
    Radius => RADIUS,
}; ALL);

impl Keyword {
    pub(super) fn is_axis(self) -> bool {
        matches!(self, Self::XAxis | Self::YAxis)
    }

    fn help(self) -> (&'static str, &'static str) {
        match self {
            Self::Sketch => ("sketch bracket", "Start a sketch and give it a name."),
            Self::Param => (
                "param width = 80",
                "Give a constant expression a name for reuse in geometry and drawing.",
            ),
            Self::Reference => (
                "reference span = Edge.length",
                "Name a read-only measurement of the solved sketch.",
            ),
            Self::Area => (
                "reference material = area(Plate)",
                "Measure material area inside a closed profile, excluding its holes.",
            ),
            Self::Perimeter => (
                "reference perimeter = perimeter(Plate)",
                "Measure the length of a profile's outer boundary and hole boundaries.",
            ),
            Self::Units => (
                "units mm",
                "Set the units for coordinates and lengths. Choose mm, cm, m, or in.",
            ),
            Self::Grid => (
                "grid 5",
                "Set the grid spacing with a length expression. The default shape is square.",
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
                "Declare named points. Use an initializer such as point M = midpoint(A, B) to add a hard placement.",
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
                "Declare a circular arc that travels counterclockwise from its first point to its second by default.",
            ),
            Self::Ellipse | Self::Axes => (
                "ellipse Bore = O axes A B",
                "Name the center O and the major and minor semiaxis tips A and B.",
            ),
            Self::Parabola | Self::Focus => (
                "parabola Rim = V focus F from P to Q",
                "Trim a parabola defined by a vertex V and focus F.",
            ),
            Self::Spline | Self::Controls => (
                "spline Belt = controls A, B, C, D",
                "Declare a clamped cubic spline with four named control points.",
            ),
            Self::Degree | Self::Weights | Self::Knots => (
                "spline Rim = controls A, B, C degree 2 weights 1, 0.7071067811865476, 1 knots 0, 0, 0, 1, 1, 1",
                "Define the degree, positive control weights, and clamped knot vector with unitless expressions.",
            ),
            Self::Smooth | Self::Derivative | Self::Curvature => (
                "smooth First Next tangent",
                "Join two spline ends with oriented tangents and optional derivative or signed curvature continuity.",
            ),
            Self::Hyperbola => (
                "hyperbola Rim = O axes A B from P to Q",
                "Trim the hyperbola branch toward vertex A from center O.",
            ),
            Self::From | Self::To => (
                "ellipse Rim = Bore from P to Q",
                "Give the ordered endpoints of a path taken from a guide.",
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
                "dimension AB.length above",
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
                "Fill the selected closed profile with strokes, leaving holes clear. Name a path on its outer boundary.",
            ),
            Self::Spacing => (
                "hatch Wall spacing 2",
                "Set the perpendicular distance between hatch strokes with a positive length expression.",
            ),
            Self::On => (
                "on P AB",
                "Place a point on a path or axis. In a render setting, on enables the option.",
            ),
            Self::Off => ("dimensions off", "Hide the selected rendering option."),
            Self::Disabled => (
                "disabled AB.length = 80",
                "Keep a constraint in the source without applying it to the sketch.",
            ),
            Self::Prefer => (
                "prefer A.y = 10",
                "Give the solver a soft target for choosing among feasible shapes.",
            ),
            Self::Rigid => (
                "rigid",
                "Preserve a group's shape and handedness while letting it move and rotate.",
            ),
            Self::Origin => ("A = origin", "Use the point at (0, 0)."),
            Self::XAxis => ("on P X", "Use the built-in horizontal axis."),
            Self::YAxis => ("on P Y", "Use the built-in vertical axis."),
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
                "AB.length = 80",
                "Measure the length along a segment or circular arc.",
            ),
            Self::Distance => (
                "distance(A, B) = 10",
                "Measure unsigned distance between two points. Use origin as an operand to measure from it.",
            ),
            Self::Diameter => (
                "dimension diameter(Lower, Upper, Y) right",
                "Draw an unsigned diameter across a section between two opposite points.",
            ),
            Self::Offset => (
                "offset(P, Edge) = -5",
                "Measure signed perpendicular distance from a directed supporting line or axis. Left is positive.",
            ),
            Self::Projection => (
                "projection(A, B, X) = -5",
                "Measure the signed component from A to B along a directed line or axis.",
            ),
            Self::Angle => (
                "angle(AB, CD) = 30\nangle(Edge, Cap, P) = -90",
                "Measure a turn in degrees. Positive angles turn clockwise. In a hatch row, angle sets the stroke direction.",
            ),
            Self::Gap => (
                "gap(AB, H, right) = 3",
                "Measure boundary clearance or the signed offset between parallel supporting lines.",
            ),
            Self::Refract | Self::Across | Self::Ratio => (
                "refract Incoming Outgoing at Hit across Surface ratio 1.5",
                "Transmit a directed ray through a straight interface using the outgoing index divided by the incoming index.",
            ),
            Self::Tangent => (
                "tangent AB H",
                "Require paths to touch with a common tangent.",
            ),
            Self::Collinear => (
                "collinear A B C",
                "Place three points or two segments on one supporting line.",
            ),
            Self::Symmetric => (
                "symmetric A B about X",
                "Relate geometry by reflection about a line or by central symmetry around a point.",
            ),
            Self::Midpoint => (
                "M = midpoint(A, B)",
                "Use the point halfway between two points or halfway along an arc's sweep.",
            ),
            Self::Intersection => (
                "point P = intersection(Edge, Cap.support)",
                "Declare a point on both operands. Use .support to extend a line or use an arc's full circle.",
            ),
            Self::Extended => (
                "point Hit = extended(Guide, Boundary)",
                "Follow a line or arc past its end to a point or the nearest forward hit on a bounded path.",
            ),
            Self::Continue => (
                "continue Tail Guide",
                "Join a line or arc tail at the guide's end and follow its direction.",
            ),
            Self::Before => (
                "before P Q on Cap",
                "Place P strictly before Q along a bounded arc’s solved sweep.",
            ),
            Self::Along => (
                "along KeptLine LineGuide\nalong KeptArc ArcGuide",
                "Keep a line or arc on a contiguous part of a guide of the same kind, following its direction.",
            ),
            Self::At => (
                "tangent AB H at P",
                "Name the point where the two operands make contact.",
            ),
            Self::Of => (
                "left P of Edge",
                "Name the directed supporting line for a point's side constraint.",
            ),
            Self::Left => (
                "dimension Edge.length left",
                "Choose the left side of a directed contact line or the negative X side of a dimension.",
            ),
            Self::Right => (
                "dimension Edge.length right",
                "Choose the right side of a directed contact line or the positive X side of a dimension.",
            ),
            Self::Above => (
                "dimension AB.length above 12",
                "Place the dimension on the positive Y side. An optional number fixes the perpendicular offset in sketch units.",
            ),
            Self::Below => (
                "dimension AB.length below",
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
            Self::About => (
                "symmetric A B about X",
                "Choose the line or axis used as the mirror.",
            ),
            Self::Around => (
                "arc Cap = A -- B around O",
                "Name an arc's center or the center of a central symmetry relation.",
            ),
            Self::Reversed => (
                "symmetric AB CD about X reversed",
                "Exchange the second operand's endpoint correspondence in a symmetry relation.",
            ),
            Self::Radius => (
                "Hole = (2, 3) radius 1",
                "Set the radius of a circle after its fixed center.",
            ),
        }
    }
}

spellings!(pub(super) Symbol {
    Equal => "=",
    AtLeast => ">=",
    AtMost => "<=",
    Line => "--",
    DashedLine => "---",
    Open => "(",
    Close => ")",
    Comma => ",",
    Add => "+",
    Subtract => "-",
    Multiply => "*",
    Divide => "/",
}; ALL);

spellings!(pub Property {
    Start => "start",
    End => "end",
    Center => "center",
    Radius => RADIUS,
    Diameter => DIAMETER,
    Length => "length",
    Sweep => "sweep",
    Major => "major",
    Minor => "minor",
    Focus1 => "focus1",
    Focus2 => "focus2",
    Focus => "focus",
    Vertex => "vertex",
    Focal => "focal",
    Transverse => "transverse",
    Conjugate => "conjugate",
    Support => "support",
    X => "x",
    Y => "y",
}; ALL);

impl Property {
    pub(super) fn measured_size(text: &str) -> Option<(&str, Self)> {
        Self::split(text).filter(|(_, property)| {
            matches!(
                property,
                Self::Radius
                    | Self::Diameter
                    | Self::Length
                    | Self::Major
                    | Self::Minor
                    | Self::Focal
                    | Self::Transverse
                    | Self::Conjugate
            )
        })
    }

    pub(super) const fn allows_dimension_placement(self) -> bool {
        matches!(
            self,
            Self::Length
                | Self::Major
                | Self::Minor
                | Self::Focal
                | Self::Transverse
                | Self::Conjugate
        )
    }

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

#[derive(Clone, Copy)]
pub(super) enum MeasurementOperand {
    Point,
    Direction,
    Locus,
    OuterPath,
    Contact,
}

#[derive(Clone, Copy)]
enum MeasurementFamily {
    Linear,
    Angle,
    Diameter,
    Profile,
    Clearance,
}

#[derive(Clone, Copy)]
pub(super) enum MeasurementContext {
    LinearTarget,
    AngleTarget,
    Dimension,
    Reference,
}

impl MeasurementContext {
    pub(super) const fn accepts(self, keyword: Keyword) -> bool {
        use MeasurementFamily::*;
        let Some(signature) = keyword.measurement_signature() else {
            return false;
        };
        match self {
            Self::LinearTarget => matches!(signature.family, Linear),
            Self::AngleTarget => matches!(signature.family, Angle),
            Self::Dimension => matches!(signature.family, Linear | Angle | Diameter),
            Self::Reference => !matches!(signature.family, Clearance),
        }
    }

    pub(super) fn keywords(self) -> &'static [Keyword] {
        let (keywords, len) = match self {
            Self::LinearTarget => &const { Self::LinearTarget.collect_keywords() },
            Self::AngleTarget => &const { Self::AngleTarget.collect_keywords() },
            Self::Dimension => &const { Self::Dimension.collect_keywords() },
            Self::Reference => &const { Self::Reference.collect_keywords() },
        };
        &keywords[..*len]
    }

    const fn collect_keywords(self) -> ([Keyword; MEASUREMENT_CALLS.len()], usize) {
        let mut keywords = [Keyword::Sketch; MEASUREMENT_CALLS.len()];
        let mut len = 0;
        let mut index = 0;
        while index < MEASUREMENT_CALLS.len() {
            let keyword = MEASUREMENT_CALLS[index];
            if self.accepts(keyword) {
                keywords[len] = keyword;
                len += 1;
            }
            index += 1;
        }
        (keywords, len)
    }
}

pub(super) struct MeasurementSignature {
    pub example: &'static str,
    family: MeasurementFamily,
    operands: &'static [MeasurementOperand],
    required: usize,
}

impl MeasurementSignature {
    pub(super) fn operand(
        &self,
        index: usize,
        directions_only: bool,
    ) -> Option<MeasurementOperand> {
        if directions_only && matches!(self.family, MeasurementFamily::Angle) {
            return (index < self.required).then_some(MeasurementOperand::Direction);
        }
        self.operands.get(index).copied()
    }
}

macro_rules! measurement_calls {
    ($($keyword:ident: $family:ident $example:literal [$($role:ident),+] $(+ $optional:ident)?;)*) => {
        const MEASUREMENT_CALLS: &[Keyword] = &[$(Keyword::$keyword),*];

        impl Keyword {
            pub(super) const fn measurement_signature(self) -> Option<&'static MeasurementSignature> {
                match self {
                    $(Self::$keyword => Some(const { &MeasurementSignature {
                        example: $example,
                        family: MeasurementFamily::$family,
                        operands: &[$(MeasurementOperand::$role,)+ $(MeasurementOperand::$optional)?],
                        required: [$(MeasurementOperand::$role),+].len(),
                    } }),)*
                    _ => None,
                }
            }
        }
    };
}

measurement_calls! {
    Distance: Linear "distance(A, B)" [Point, Point];
    Offset: Linear "offset(P, DIRECTION)" [Point, Direction];
    Projection: Linear "projection(A, B, DIRECTION)" [Point, Point, Direction];
    Angle: Angle "angle(FROM, TO) or angle(FIRST, SECOND, POINT)" [Locus, Locus] + Point;
    Gap: Clearance "gap(FIRST, SECOND) or gap(FIRST, SECOND, BRANCH)" [Contact, Contact] + Contact;
    Diameter: Diameter "diameter(A, B) or diameter(A, B, DIRECTION)" [Point, Point] + Direction;
    Area: Profile "area(OUTER_PATH)" [OuterPath];
    Perimeter: Profile "perimeter(OUTER_PATH)" [OuterPath];
}

/// Read a measurement call or the prefix of one in an unfinished source row.
/// Measurement operands are references or branch names, each one token.
pub(super) enum MeasurementArguments<'source, 'tokens> {
    Complete(SmallVec<[Token<'source>; 3]>, &'tokens [Token<'source>]),
    Incomplete(SmallVec<[Token<'source>; 3]>),
    Invalid,
}

pub(super) fn measurement_arguments<'source, 'tokens>(
    operation: Keyword,
    tokens: &'tokens [Token<'source>],
) -> MeasurementArguments<'source, 'tokens> {
    use MeasurementArguments::{Complete, Incomplete, Invalid};
    use Token::Punct;
    let Some(signature) = operation.measurement_signature() else {
        return Invalid;
    };
    let [Punct(Symbol::Open), remaining @ ..] = tokens else {
        return Invalid;
    };
    let mut remaining = remaining;
    let mut operands = SmallVec::new();
    let max_arity = signature.operands.len();
    loop {
        match remaining {
            [] => return Incomplete(operands),
            [operand, tail @ ..] if !matches!(operand, Punct(_)) => {
                operands.push(*operand);
                match tail {
                    [Punct(Symbol::Close), tail @ ..]
                        if (signature.required..=max_arity).contains(&operands.len()) =>
                    {
                        return Complete(operands, tail);
                    }
                    [Punct(Symbol::Comma), tail @ ..] if operands.len() < max_arity => {
                        remaining = tail;
                    }
                    _ => return Invalid,
                }
            }
            _ => return Invalid,
        }
    }
}

impl Symbol {
    const fn prefix_len(bytes: &[u8]) -> usize {
        match bytes {
            [b'-', b'-', b'-', ..] => 3,
            [b'-', b'-', ..] | [b'>' | b'<', b'=', ..] => 2,
            [b'=' | b'-' | b'(' | b')' | b',' | b'+' | b'*' | b'/', ..] => 1,
            _ => 0,
        }
    }

    fn prefix(text: &str) -> Option<(Self, usize)> {
        let len = Self::prefix_len(text.as_bytes());
        Some((Self::parse(&text[..len])?, len))
    }
}

// Any new operator must make it through the byte dispatch before spelling lookup.
const _: () = {
    let mut index = 0;
    while index < Symbol::ALL.len() {
        let spelling = Symbol::ALL[index].spelling().as_bytes();
        assert!(Symbol::prefix_len(spelling) == spelling.len());
        index += 1;
    }
};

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

fn ascii_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

fn trim_space(text: &str) -> &str {
    let bytes = text.as_bytes();
    let skip = bytes.iter().take_while(|&&byte| ascii_space(byte)).count();
    let text = &text[skip..];
    if bytes.get(skip).is_some_and(|byte| !byte.is_ascii()) {
        text.trim_start()
    } else {
        text
    }
}

fn word_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut end = 0;
    while let Some(&byte) = bytes.get(end) {
        if byte.is_ascii() {
            if end != 0 && (ascii_space(byte) || Symbol::prefix_len(&bytes[end..]) != 0) {
                break;
            }
            end += 1;
        } else {
            // `end` advances by complete Unicode scalar values.
            let ch = text[end..].chars().next().expect("remaining token text");
            if ch.is_whitespace() {
                break;
            }
            end += ch.len_utf8();
        }
    }
    end
}

pub(super) fn tokens(mut text: &str) -> impl Iterator<Item = (Token<'_>, Range<usize>)> {
    let total = text.len();
    text = trim_space(text);
    let first = total - text.len();
    let mut allow_sign = true;
    let mut after_close = false;
    std::iter::from_fn(move || {
        text = trim_space(text);
        if text.is_empty() {
            return None;
        }
        let start = total - text.len();
        if matches!(text.as_bytes()[0], b'0'..=b'9' | b'.' | b'+' | b'-')
            && let Some(len) = number_prefix(text, allow_sign)
        {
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
        let len = word_len(text);
        let (spelling, rest) = text.split_at(len);
        text = rest;
        // The single-letter sketch axes are uppercase.
        let token = (spelling.len() == 1 || spelling.as_bytes()[0].is_ascii_lowercase())
            .then(|| Keyword::parse(spelling))
            .flatten()
            .map(Token::Word)
            .unwrap_or(Token::Text(spelling));
        allow_sign = start == first && token == Token::Word(Keyword::Grid)
            || after_close && token == Token::Word(Keyword::Radius);
        after_close = false;
        Some((token, start..start + len))
    })
}

pub(super) type LineTokens<'a> = SmallVec<[Token<'a>; 16]>;
pub(super) type TokenSpans = SmallVec<[Range<usize>; 16]>;

pub(super) fn rhs_start(tokens: &[Token<'_>]) -> usize {
    tokens
        .iter()
        .position(|token| *token == Token::Punct(Symbol::Equal))
        .map_or(tokens.len(), |index| index + 1)
}

pub(super) fn line_tokens(line: &str) -> (LineTokens<'_>, TokenSpans) {
    tokens(line).unzip()
}

/// The byte range and kind of a source highlight in a single sketch line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceHighlight {
    Keyword(Range<usize>),
    /// A keyword introducing a point or path declaration.
    DeclarationKeyword(Range<usize>, SourceDeclarationKind),
    XAxis(Range<usize>),
    YAxis(Range<usize>),
    /// A parameter, reference, or sketch name at its declaration.
    Declaration(Range<usize>),
    /// A path name at its declaration.
    PathDeclaration(Range<usize>),
    /// A use of a declared path name, including the name before a property suffix.
    Path(Range<usize>),
    /// A point name at its declaration.
    PointDeclaration(Range<usize>),
    /// A use of a declared point name.
    Point(Range<usize>),
    /// A use of the built-in origin.
    Origin(Range<usize>),
    Number(Range<usize>),
    /// The `x` suffix of a coordinate property.
    XCoordinate(Range<usize>),
    /// The `y` suffix of a coordinate property.
    YCoordinate(Range<usize>),
    /// The `center` suffix of a point reference.
    Center(Range<usize>),
    Property(Range<usize>, Property),
    Operator(Range<usize>),
    Comment(Range<usize>),
}

impl SourceHighlight {
    /// The highlighted byte range within the source line.
    pub fn bytes(&self) -> &Range<usize> {
        match self {
            Self::Keyword(bytes)
            | Self::DeclarationKeyword(bytes, _)
            | Self::XAxis(bytes)
            | Self::YAxis(bytes)
            | Self::Declaration(bytes)
            | Self::PathDeclaration(bytes)
            | Self::Path(bytes)
            | Self::PointDeclaration(bytes)
            | Self::Point(bytes)
            | Self::Origin(bytes)
            | Self::Number(bytes)
            | Self::XCoordinate(bytes)
            | Self::YCoordinate(bytes)
            | Self::Center(bytes)
            | Self::Property(bytes, _)
            | Self::Operator(bytes)
            | Self::Comment(bytes) => bytes,
        }
    }

    /// The property identified by a suffix highlight.
    pub fn property(&self) -> Option<Property> {
        match self {
            Self::Center(_) => Some(Property::Center),
            Self::XCoordinate(_) => Some(Property::X),
            Self::YCoordinate(_) => Some(Property::Y),
            Self::Property(_, property) => Some(*property),
            _ => None,
        }
    }
}

impl Property {
    fn suffix_highlight(self, bytes: Range<usize>) -> SourceHighlight {
        match self {
            Self::Center => SourceHighlight::Center(bytes),
            Self::X => SourceHighlight::XCoordinate(bytes),
            Self::Y => SourceHighlight::YCoordinate(bytes),
            _ => SourceHighlight::Property(bytes, self),
        }
    }
}

struct QualifiedProperties<'a> {
    receiver: &'a str,
    point_property: Option<(Property, Range<usize>)>,
    suffix: (Property, Range<usize>),
}

impl<'a> QualifiedProperties<'a> {
    fn parse(spelling: &'a str, start: usize) -> Option<Self> {
        let (receiver, property) = Property::split(spelling)?;
        let suffix = start + receiver.len() + 1..start + spelling.len();
        // A coordinate can qualify a named point of a path, as in H.center.x.
        let (receiver, point_property) = match (property, Property::split(receiver)) {
            (
                Property::X | Property::Y,
                Some((
                    entity,
                    point @ (Property::Start
                    | Property::End
                    | Property::Center
                    | Property::Focus
                    | Property::Vertex),
                )),
            ) => (
                entity,
                Some((point, start + entity.len() + 1..suffix.start - 1)),
            ),
            _ => (receiver, None),
        };
        Some(Self {
            receiver,
            point_property,
            suffix: (property, suffix),
        })
    }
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
    Keyword::ALL
        .iter()
        .copied()
        .filter(|keyword| *keyword != Keyword::Length)
        .map(Keyword::spelling)
}

/// Spellings recognized after an entity name and a dot.
pub fn source_properties() -> impl Iterator<Item = &'static str> {
    Property::ALL.iter().copied().map(Property::spelling)
}

/// Find keyword help using the same source roles as syntax highlighting.
pub fn source_keyword_help(line: &str, byte: usize) -> Option<SourceKeywordHelp> {
    let code = line.split('#').next().unwrap_or_default();
    let (parts, spans) = line_tokens(code);
    if let Some(index) = spans.iter().position(|span| span.contains(&byte))
        && let Token::Word(keyword) = parts[index]
        && (keyword.is_axis() || keyword_indices(&parts).contains(&index))
    {
        let bytes = spans[index].clone();
        let (example, description) = match (parts.first(), keyword) {
            (Some(Token::Word(Keyword::Hatch)), Keyword::Angle) => (
                "hatch Wall angle 45 spacing 2",
                "Set the hatch direction in degrees. Positive angles turn clockwise.",
            ),
            (_, Keyword::From | Keyword::To)
                if matches!(
                    parts.as_slice(),
                    [Token::Word(Keyword::Line), ..]
                        | [
                            Token::Word(Keyword::Construction),
                            Token::Word(Keyword::Line),
                            ..
                        ]
                ) =>
            {
                (
                    "line Edge = Guide from A to B",
                    "Place the ordered endpoints on the supporting line. Either endpoint can extend past the guide.",
                )
            }
            (_, Keyword::From | Keyword::To)
                if matches!(
                    parts.as_slice(),
                    [Token::Word(Keyword::Arc), ..]
                        | [
                            Token::Word(Keyword::Construction),
                            Token::Word(Keyword::Arc),
                            ..
                        ]
                ) =>
            {
                (
                    "arc Kept = Guide from P to Q",
                    "Follow the guide’s circle and sweep direction from P to Q. Either endpoint can lie past the guide.",
                )
            }
            (Some(Token::Word(Keyword::Cutline)), Keyword::Left | Keyword::Right) => (
                "cutline B Bottom Top left",
                "Point both arrows to this side as you travel from the first point to the second.",
            ),
            _ => keyword.help(),
        };
        return Some(SourceKeywordHelp {
            bytes,
            example,
            description,
        });
    }
    parts.into_iter().zip(spans).find_map(|(token, bytes)| {
        let properties = QualifiedProperties::parse(token.text(), bytes.start)?;
        let (property, suffix) = properties
            .point_property
            .into_iter()
            .chain(std::iter::once(properties.suffix))
            .find(|(_, span)| span.contains(&byte))?;
        let (example, description) = match property {
            Property::Center => (
                "H.center = A",
                "Use the center of a circle, arc, ellipse, or hyperbola as a point.",
            ),
            Property::Length => (
                "Edge.length = 20",
                "Measure or drive the length along a line or circular arc.",
            ),
            Property::Radius => ("H.radius = 5", "Measure or set the radius in sketch units."),
            Property::Diameter => (
                "H.diameter = 10",
                "Measure or set the diameter across the circle or arc.",
            ),
            Property::Start => (
                "P = Edge.start",
                "Refer to the first endpoint of a line or arc.",
            ),
            Property::End => (
                "P = Cap.end",
                "Refer to the last endpoint of a line or arc.",
            ),
            Property::Sweep => (
                "Cap.sweep = -90",
                "Set or display an arc's sweep. Positive angles are clockwise.",
            ),
            Property::Major => (
                "Bore.major = 4",
                "Measure or drive the major semiaxis length.",
            ),
            Property::Minor => (
                "Bore.minor = 2",
                "Measure or drive the minor semiaxis length.",
            ),
            Property::Focus1 | Property::Focus2 => (
                "P = Bore.focus1",
                "Place a point at a focus of an ellipse or hyperbola.",
            ),
            Property::Focus => ("P = Rim.focus", "Reference a parabola’s named focus."),
            Property::Vertex => (
                "P = Rim.vertex",
                "Reference the declared vertex of a parabola or hyperbola.",
            ),
            Property::Focal => (
                "Rim.focal = 2",
                "Drive or measure the vertex-to-focus distance.",
            ),
            Property::Transverse | Property::Conjugate => (
                "Rim.transverse = 3",
                "Drive or measure the transverse or conjugate semiaxis length of a hyperbola.",
            ),
            Property::Support => (
                "on P Cap.support",
                "Use the full supporting circle or line beyond the drawn span.",
            ),
            Property::X => (
                "P.x = 12",
                "Measure or set the horizontal coordinate relative to the origin.",
            ),
            Property::Y => (
                "P.y = 8",
                "Measure or set the vertical coordinate relative to the origin.",
            ),
        };
        Some(SourceKeywordHelp {
            bytes: suffix,
            example,
            description,
        })
    })
}

/// Highlight statement keywords without treating keyword-named operands as reserved.
pub fn source_highlights(line: &str) -> impl Iterator<Item = SourceHighlight> {
    source_highlights_with_points(line, |_| false)
}

/// Point names declared on a source line, including unfinished intersection declarations.
pub fn source_point_names(line: &str) -> impl Iterator<Item = &str> {
    declared_entity_names(line, Some(SourceEntityKind::Point)).map(|(name, _)| name)
}

/// Path names declared on a source line.
pub fn source_path_names(line: &str) -> impl Iterator<Item = &str> {
    declared_entity_names(line, Some(SourceEntityKind::Path)).map(|(name, _)| name)
}

/// The entity roles distinguished by source highlighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceEntityKind {
    Point,
    /// A line, circle, arc, conic, or spline.
    Path,
}

/// The point or path declaration introduced by a keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceDeclarationKind {
    Point,
    Line,
    Arc,
    Circle,
    Ellipse,
    Parabola,
    Hyperbola,
    Spline,
}

impl SourceDeclarationKind {
    pub(super) fn declared_by(keyword: Keyword) -> Option<Self> {
        use Keyword as K;
        match keyword {
            K::Point => Some(Self::Point),
            K::Line => Some(Self::Line),
            K::Arc => Some(Self::Arc),
            K::Circle => Some(Self::Circle),
            K::Ellipse => Some(Self::Ellipse),
            K::Parabola => Some(Self::Parabola),
            K::Hyperbola => Some(Self::Hyperbola),
            K::Spline => Some(Self::Spline),
            _ => None,
        }
    }

    fn entity_kind(self) -> SourceEntityKind {
        match self {
            Self::Point => SourceEntityKind::Point,
            _ => SourceEntityKind::Path,
        }
    }
}

impl SourceEntityKind {
    fn reference_highlight(self, bytes: Range<usize>) -> SourceHighlight {
        match self {
            Self::Point => SourceHighlight::Point(bytes),
            Self::Path => SourceHighlight::Path(bytes),
        }
    }

    fn declaration_highlight(self, bytes: Range<usize>) -> SourceHighlight {
        match self {
            Self::Point => SourceHighlight::PointDeclaration(bytes),
            Self::Path => SourceHighlight::PathDeclaration(bytes),
        }
    }
}

/// Names and kinds of entities declared on a source line.
pub fn source_entity_names(line: &str) -> impl Iterator<Item = (&str, SourceEntityKind)> {
    declared_entity_names(line, None)
}

fn declared_entity_names(
    line: &str,
    only: Option<SourceEntityKind>,
) -> impl Iterator<Item = (&str, SourceEntityKind)> {
    use Token::{Punct, Word};

    fn name((token, kind): (Token<'_>, SourceEntityKind)) -> Option<(&str, SourceEntityKind)> {
        match token {
            Punct(_) => None,
            token => Some((token.text(), kind)),
        }
    }

    let mut tokens = tokens(line.split('#').next().unwrap_or_default()).map(|(token, _)| token);
    let head = match tokens.next() {
        Some(Word(Keyword::Construction)) => tokens.next(),
        head => head,
    };
    let kind = match head {
        Some(Word(keyword)) => {
            SourceDeclarationKind::declared_by(keyword).map(SourceDeclarationKind::entity_kind)
        }
        _ => None,
    }
    .filter(|&kind| only.is_none_or(|expected| kind == expected));
    let accepts_list = matches!(head, Some(Word(Keyword::Point | Keyword::Circle)));
    let first = kind.and_then(|kind| tokens.next().map(|token| (token, kind)));
    let rest = std::iter::from_fn(move || {
        let (_, kind) = first?;
        if !accepts_list || tokens.next() != Some(Punct(Symbol::Comma)) {
            return None;
        }
        name((tokens.next()?, kind))
    });
    first.and_then(name).into_iter().chain(rest.fuse())
}

/// Highlight source using the point names collected from the sketch declarations.
pub fn source_highlights_with_points<'a>(
    line: &'a str,
    is_point: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = SourceHighlight> + 'a {
    source_highlights_with_entity_kinds(line, move |name| {
        is_point(name).then_some(SourceEntityKind::Point)
    })
}

/// Highlight source using the entity names collected from sketch declarations.
pub fn source_highlights_with_entities<'a>(
    line: &'a str,
    is_point: impl Fn(&str) -> bool + 'a,
    is_path: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = SourceHighlight> + 'a {
    source_highlights_with_entity_kinds(line, move |name| {
        if is_point(name) {
            Some(SourceEntityKind::Point)
        } else {
            is_path(name).then_some(SourceEntityKind::Path)
        }
    })
}

#[derive(Clone, Copy)]
enum DeclarationKind {
    Sketch,
    Binding,
    Entity(SourceDeclarationKind),
}

impl DeclarationKind {
    fn highlight(self, bytes: Range<usize>) -> SourceHighlight {
        match self {
            Self::Sketch | Self::Binding => SourceHighlight::Declaration(bytes),
            Self::Entity(kind) => kind.entity_kind().declaration_highlight(bytes),
        }
    }
}

fn declaration_names(parts: &[Token<'_>]) -> Option<(DeclarationKind, Range<usize>)> {
    use Keyword as K;
    use Token::{Punct, Word};

    let head = usize::from(matches!(parts.first(), Some(Word(K::Construction))));
    let first_name = head + 1;
    if parts.get(first_name) == Some(&Punct(Symbol::Equal)) {
        return None;
    }
    let Word(keyword) = *parts.get(head)? else {
        return None;
    };
    let kind = match keyword {
        K::Sketch => DeclarationKind::Sketch,
        K::Param | K::Reference => DeclarationKind::Binding,
        entity => DeclarationKind::Entity(SourceDeclarationKind::declared_by(entity)?),
    };
    let is_list = match keyword {
        K::Point => parts.get(first_name + 1) != Some(&Punct(Symbol::Equal)),
        K::Circle => true,
        _ => false,
    };
    let end = if is_list { parts.len() } else { first_name + 1 };
    Some((kind, first_name..end))
}

/// Highlight source with a lookup of the kind of each declared entity name.
pub fn source_highlights_with_entity_kinds<'a>(
    line: &'a str,
    entity_kind: impl Fn(&str) -> Option<SourceEntityKind> + 'a,
) -> impl Iterator<Item = SourceHighlight> + 'a {
    use Keyword as K;
    let (code, comment) = line
        .split_once('#')
        .map_or((line, None), |(code, _)| (code, Some(code.len())));
    let (parts, spans) = line_tokens(code);
    let keywords = keyword_indices(&parts);
    let declaration = declaration_names(&parts);
    let declaration_keyword = match &declaration {
        Some((DeclarationKind::Entity(kind), names)) => Some((names.start - 1, *kind)),
        _ => None,
    };
    parts
        .into_iter()
        .zip(spans)
        .enumerate()
        .flat_map(move |(index, (token, bytes))| {
            let spelling = token.text();
            let declared_name = declaration
                .as_ref()
                .filter(|(_, names)| names.contains(&index))
                .map(|(kind, _)| *kind);
            let mut receiver = None;
            let mut point_property = None;
            let highlight = match (token, declared_name) {
                (Token::Word(K::XAxis), _) => Some(SourceHighlight::XAxis(bytes)),
                (Token::Word(K::YAxis), _) => Some(SourceHighlight::YAxis(bytes)),
                (Token::Word(K::Origin), kind)
                    if !matches!(kind, Some(DeclarationKind::Sketch)) =>
                {
                    Some(SourceHighlight::Origin(bytes))
                }
                _ if keywords.contains(&index) => Some(match declaration_keyword {
                    Some((head, kind)) if head == index => {
                        SourceHighlight::DeclarationKeyword(bytes, kind)
                    }
                    _ => SourceHighlight::Keyword(bytes),
                }),
                (Token::Punct(_), _) => Some(SourceHighlight::Operator(bytes)),
                (_, Some(kind)) => Some(kind.highlight(bytes)),
                _ if matches!(
                    spelling.as_bytes().first(),
                    Some(b'0'..=b'9' | b'.' | b'+' | b'-')
                ) && spelling.parse::<f64>().is_ok_and(f64::is_finite) =>
                {
                    Some(SourceHighlight::Number(bytes))
                }
                _ => {
                    if let Some(properties) = QualifiedProperties::parse(spelling, bytes.start) {
                        let name = properties.receiver;
                        let (property, suffix) = properties.suffix;
                        let name_end = bytes.start + name.len();
                        let name_bytes = bytes.start..name_end;
                        receiver = if matches!(property, Property::X | Property::Y)
                            && name == K::Origin.spelling()
                        {
                            Some(SourceHighlight::Origin(name_bytes))
                        } else {
                            entity_kind(name).map(|kind| kind.reference_highlight(name_bytes))
                        };
                        point_property = properties
                            .point_property
                            .map(|(property, range)| property.suffix_highlight(range));
                        Some(property.suffix_highlight(suffix))
                    } else {
                        entity_kind(spelling).map(|kind| kind.reference_highlight(bytes))
                    }
                }
            };
            receiver.into_iter().chain(point_property).chain(highlight)
        })
        .chain(comment.map(|start| SourceHighlight::Comment(start..line.len())))
}

fn keyword_indices(tokens: &[Token<'_>]) -> SmallVec<[usize; 8]> {
    use Keyword as K;
    use Token::{Punct, Word};

    let mut marked = SmallVec::new();
    let mut mark = |index: usize| {
        if matches!(tokens.get(index), Some(Word(_))) {
            marked.push(index);
        }
    };
    let disabled = matches!(tokens, [Word(K::Disabled), next, ..] if *next != Punct(Symbol::Equal));
    let prefix = usize::from(disabled);
    let modifier_prefix = matches!(
        tokens.get(prefix..),
        Some([Word(K::Prefer | K::Construction), ..])
    ) && !matches!(tokens.get(prefix + 1), Some(Punct(Symbol::Equal)));
    let start = prefix + usize::from(modifier_prefix);
    for index in 0..start {
        mark(index);
    }
    let statement = &tokens[start..];
    if !matches!(statement.get(1), Some(Punct(Symbol::Equal))) {
        mark(start);
    }

    let mut modifier = |index| mark(start + index);
    match statement {
        [
            Word(K::Point),
            _,
            Punct(Symbol::Equal),
            Word(K::Intersection | K::Extended | K::Midpoint),
            Punct(Symbol::Open),
            ..,
        ] => modifier(3),
        [Word(K::Point), _, Punct(Symbol::Equal), Word(K::Origin)] => modifier(3),
        [Word(K::Grid), args @ ..]
            if matches!(
                expression_tail(args),
                Some([Word(K::Square | K::Triangular | K::Hexagonal)])
            ) =>
        {
            modifier(statement.len() - 1);
        }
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
        [
            Word(K::Ellipse),
            _,
            Punct(Symbol::Equal),
            _,
            Word(K::Axes),
            ..,
        ] => modifier(4),
        [
            Word(K::Line | K::Arc | K::Ellipse | K::Spline),
            _,
            Punct(Symbol::Equal),
            _,
            Word(K::From),
            _,
            Word(K::To),
            _,
        ] => {
            modifier(4);
            modifier(6);
        }
        [
            Word(K::Parabola),
            _,
            Punct(Symbol::Equal),
            _,
            Word(K::Focus),
            _,
            Word(K::From),
            _,
            Word(K::To),
            _,
        ] => {
            modifier(4);
            modifier(6);
            modifier(8);
        }
        [
            Word(K::Hyperbola),
            _,
            Punct(Symbol::Equal),
            _,
            Word(K::Axes),
            _,
            _,
            Word(K::From),
            _,
            Word(K::To),
            _,
        ] => {
            modifier(4);
            modifier(7);
            modifier(9);
        }
        [
            Word(K::Spline),
            _,
            Punct(Symbol::Equal),
            Word(K::Controls),
            ..,
        ] => {
            modifier(3);
            let mut end = 4;
            while matches!(statement.get(end + 1), Some(Punct(Symbol::Comma))) {
                end += 2;
            }
            if let Some([Word(K::Degree), degree @ ..]) = statement.get(end + 1..) {
                modifier(end + 1);
                if let Some([Word(K::Weights), weights @ ..]) = expression_tail(degree) {
                    let mut weights = weights;
                    modifier(statement.len() - weights.len() - 1);
                    while let Some(tail) = expression_tail(weights) {
                        match tail {
                            [Punct(Symbol::Comma), rest @ ..] => weights = rest,
                            [Word(K::Knots), ..] => {
                                modifier(statement.len() - tail.len());
                                break;
                            }
                            _ => break,
                        }
                    }
                }
            }
        }
        [
            Word(K::Smooth),
            _,
            _,
            Word(K::Tangent | K::Derivative | K::Curvature),
        ] => modifier(3),
        [Word(K::On), _, _, Word(K::At), ..] => modifier(3),
        [Word(K::Before), _, _, Word(K::On), _] => modifier(3),
        [Word(K::Left | K::Right), _, Word(K::Of), _] => modifier(2),
        [Word(K::Dimensions), Word(K::On | K::Off)] => modifier(1),
        [Word(K::Cutline), _, _, _, Word(K::Left | K::Right)] => modifier(4),
        [Word(K::Hatch), _, settings @ ..] => {
            let mut settings = settings;
            while let [Word(K::Angle | K::Spacing), value @ ..] = settings {
                modifier(statement.len() - settings.len());
                let Some(tail) = expression_tail(value) else {
                    break;
                };
                settings = tail;
            }
        }
        [Word(K::Dimension), measurement @ ..] => {
            let end = match measurement {
                [Word(op), args @ ..]
                    if *op != K::Angle
                        && op.measurement_signature().is_some()
                        && let MeasurementArguments::Complete(_, tail) =
                            measurement_arguments(*op, args) =>
                {
                    statement.len() - tail.len()
                }
                [Punct(Symbol::Open), _, Punct(Symbol::Close), ..] => 4,
                [property, ..] if Property::measured_size(property.text()).is_some() => 2,
                _ => statement.len(),
            };
            if matches!(
                statement.get(end),
                Some(Word(K::Above | K::Below | K::Left | K::Right))
            ) {
                modifier(end);
            }
        }
        [
            Word(K::Refract),
            _,
            _,
            Word(K::At),
            _,
            Word(K::Across),
            _,
            Word(K::Ratio),
            ..,
        ] => {
            modifier(3);
            modifier(5);
            modifier(7);
        }
        [Word(K::Tangent), operands @ ..] => contact_modifiers(operands, &mut modifier),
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
    for (index, pair) in statement.windows(2).enumerate() {
        let [Word(op), Punct(Symbol::Open)] = pair else {
            continue;
        };
        if op.measurement_signature().is_none() {
            continue;
        }
        if index != 0 {
            modifier(index);
        }
        if *op == K::Gap
            && let [
                _,
                Punct(Symbol::Comma),
                _,
                Punct(Symbol::Comma),
                Word(K::Left | K::Right | K::External | K::Internal),
                ..,
            ] = &statement[index + 2..]
        {
            modifier(index + 6);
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
    if let [_, _, Word(K::Left | K::Right | K::Internal | K::External)] = pair {
        mark(3);
    }
    if let Some(at) = at {
        mark(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipse_names_are_declarations_and_axis_words_stay_contextual() {
        let line = "ellipse Bore = axes axes from to";
        let selected: Vec<_> = source_highlights(line)
            .filter_map(|item| match item {
                SourceHighlight::Keyword(span)
                | SourceHighlight::DeclarationKeyword(span, _)
                | SourceHighlight::PathDeclaration(span) => Some(&line[span]),
                _ => None,
            })
            .collect();
        assert_eq!(selected, ["ellipse", "Bore", "axes"]);
    }

    #[test]
    fn lexer_preserves_unicode_whitespace_and_byte_spans() {
        let line = "\u{000b}\u{2003}length\u{00a0}αβ>=-2.5e-3";
        let spellings: Vec<_> = tokens(line)
            .map(|(token, bytes)| (token, &line[bytes]))
            .collect();
        assert_eq!(
            spellings,
            [
                (Token::Word(Keyword::Length), "length"),
                (Token::Text("αβ"), "αβ"),
                (Token::Punct(Symbol::AtLeast), ">="),
                (Token::Text("-2.5e-3"), "-2.5e-3"),
            ]
        );
        assert_eq!(word_len("A>B=C"), 3);
        assert_eq!(word_len("A\u{2003}B"), 1);
    }

    #[test]
    fn highlights_keywords_and_comments_without_reserving_point_names() {
        let line = "    prefer distance(A, B)=2 # check";
        let words: Vec<_> = source_highlights(line)
            .filter_map(|highlight| match highlight {
                SourceHighlight::Keyword(bytes) | SourceHighlight::Comment(bytes) => {
                    Some(&line[bytes])
                }
                _ => None,
            })
            .collect();
        assert_eq!(words, ["prefer", "distance", "# check"]);
        assert_eq!(
            source_highlights("    distance = origin").collect::<Vec<_>>(),
            [
                SourceHighlight::Operator(13..14),
                SourceHighlight::Origin(15..21)
            ]
        );
        assert_eq!(
            source_keyword_help("    distance = origin", 15)
                .unwrap()
                .example,
            "A = origin"
        );
    }

    #[test]
    fn highlights_only_builtin_origin_references_as_origin() {
        for source in [
            "distance(P, origin) = 2",
            "sketch = origin",
            "origin.x = 0",
            "origin.y = 0",
        ] {
            let origins: Vec<_> = source_highlights(source)
                .filter_map(|span| match span {
                    SourceHighlight::Origin(bytes) => Some(&source[bytes]),
                    _ => None,
                })
                .collect();
            assert_eq!(origins, ["origin"]);
        }
        assert_eq!(
            source_highlights("sketch origin").collect::<Vec<_>>(),
            [
                SourceHighlight::Keyword(0..6),
                SourceHighlight::Declaration(7..13)
            ]
        );
    }

    #[test]
    fn colors_declarations_properties_and_numbers_without_reserving_operand_names() {
        let declaration = "    circle radius, Hole";
        let names: Vec<_> = source_highlights(declaration)
            .filter_map(|span| match span {
                SourceHighlight::PathDeclaration(bytes) => Some(&declaration[bytes]),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["radius", "Hole"]);
        let line = "    Hole.radius=2.5 # Gap";
        assert_eq!(
            source_keyword_help(line, 10).unwrap().example,
            "H.radius = 5"
        );
        assert!(
            source_highlights(line).any(
                |span| matches!(span, SourceHighlight::Number(bytes) if &line[bytes.start..bytes.end] == "2.5")
            )
        );
    }

    #[test]
    fn path_names_cover_straight_and_curved_declarations() {
        for (source, name) in [
            ("line Edge = A -- B", "Edge"),
            ("construction circle Hole", "Hole"),
            ("arc Round = A -- B around O", "Round"),
            ("ellipse Rim = O axes A B", "Rim"),
            ("spline Blend = controls A, B, C, D", "Blend"),
        ] {
            assert_eq!(source_path_names(source).collect::<Vec<_>>(), [name]);
            assert_eq!(
                source_entity_names(source).collect::<Vec<_>>(),
                [(name, SourceEntityKind::Path)]
            );
        }
        assert!(source_path_names("point A").next().is_none());
    }

    #[test]
    fn highlights_path_references_separately_from_declarations() {
        use SourceHighlight::{
            Center, DeclarationKeyword, Keyword, Operator, Path, PathDeclaration,
        };

        let entity_kind = |name: &str| (name == "H").then_some(SourceEntityKind::Path);
        for (line, expected) in [
            (
                "circle H",
                vec![
                    DeclarationKeyword(0..6, SourceDeclarationKind::Circle),
                    PathDeclaration(7..8),
                ],
            ),
            (
                "circle H, G",
                vec![
                    DeclarationKeyword(0..6, SourceDeclarationKind::Circle),
                    PathDeclaration(7..8),
                    Operator(8..9),
                    PathDeclaration(10..11),
                ],
            ),
            ("on P H", vec![Keyword(0..2), Path(5..6)]),
            (
                "H.center = A",
                vec![Path(0..1), Center(2..8), Operator(9..10)],
            ),
        ] {
            assert_eq!(
                source_highlights_with_entity_kinds(line, entity_kind).collect::<Vec<_>>(),
                expected,
            );
        }
    }

    #[test]
    fn sketch_parameter_and_reference_names_are_declarations() {
        for (line, name) in [
            ("sketch sample", "sample"),
            ("param span = 20", "span"),
            ("reference perimeter = AB.length", "perimeter"),
        ] {
            let names: Vec<_> = source_highlights(line)
                .filter_map(|span| match span {
                    SourceHighlight::Declaration(bytes) => Some(&line[bytes]),
                    _ => None,
                })
                .collect();
            assert_eq!(names, [name]);
        }
    }

    #[test]
    fn highlights_point_references_separately_from_declarations() {
        use SourceHighlight::{Point, PointDeclaration};

        let entity_kind = |name: &str| matches!(name, "A" | "B").then_some(SourceEntityKind::Point);
        for (line, expected) in [
            (
                "point A, B",
                vec![PointDeclaration(6..7), PointDeclaration(9..10)],
            ),
            ("point A = intersection(X, Y)", vec![PointDeclaration(6..7)]),
            ("A.x = 2", vec![Point(0..1)]),
            ("A = origin", vec![Point(0..1)]),
        ] {
            let points: Vec<_> = source_highlights_with_entity_kinds(line, entity_kind)
                .filter(|span| matches!(span, Point(_) | PointDeclaration(_)))
                .collect();
            assert_eq!(points, expected, "{line}");
        }
    }

    #[test]
    fn highlights_coordinate_suffixes_separately_from_their_point_names() {
        use SourceHighlight::{Number, Operator, Origin, Point, XCoordinate, YCoordinate};

        for (line, expected) in [
            (
                "A.x = 2",
                [Point(0..1), XCoordinate(2..3), Operator(4..5), Number(6..7)],
            ),
            (
                "origin.y = 0",
                [
                    Origin(0..6),
                    YCoordinate(7..8),
                    Operator(9..10),
                    Number(11..12),
                ],
            ),
        ] {
            let spans: Vec<_> = source_highlights_with_points(line, |name| name == "A").collect();
            assert_eq!(spans, expected, "{line}");
        }
    }

    #[test]
    fn highlights_carry_the_kind_of_every_property() {
        for &property in Property::ALL {
            let suffix = property.spelling();
            let line = format!("H.{suffix}");
            let highlights = source_highlights(&line).collect::<Vec<_>>();
            assert_eq!(highlights.len(), 1, "{line}");
            assert_eq!(highlights[0].property(), Some(property), "{line}");
            assert_eq!(&line[highlights[0].bytes().clone()], suffix);
        }
    }

    #[test]
    fn coordinates_on_path_points_highlight_both_properties_and_the_path() {
        use SourceHighlight::{Center, Path, XCoordinate};

        let highlighted = |line| {
            source_highlights_with_entities(line, |_| false, |name| name == "H").collect::<Vec<_>>()
        };
        assert_eq!(
            highlighted("H.center.x"),
            [Path(0..1), Center(2..8), XCoordinate(9..10)],
        );
        assert_eq!(source_keyword_help("H.center.x", 2).unwrap().bytes, 2..8);
        assert_eq!(source_keyword_help("H.center.x", 9).unwrap().bytes, 9..10);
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
    fn section_diameter_help_distinguishes_the_modifier_from_point_names() {
        let line = "    dimension diameter(diameter, B, Y) right 6";
        let keywords: Vec<_> = source_highlights(line)
            .filter_map(|span| match span {
                SourceHighlight::Keyword(bytes) => Some(&line[bytes]),
                _ => None,
            })
            .collect();
        assert_eq!(keywords, ["dimension", "diameter", "right"]);
        let first = line.find("diameter").unwrap();
        let second = line.rfind("diameter").unwrap();
        assert!(
            source_keyword_help(line, first)
                .unwrap()
                .example
                .contains("diameter")
        );
        assert!(source_keyword_help(line, second).is_none());
        let axis = line.find('Y').unwrap();
        assert_eq!(source_keyword_help(line, axis).unwrap().example, "on P Y");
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
        assert!(at("    dimension angle(X, AB) left", "left").is_none());
        assert!(at("    dimension AB.length left", "left").is_some());
        assert!(at("    distance = length", "length").is_none());
        assert!(at("    AB.length = 2*CD.length+5", "length+5").is_some());
        assert!(at("    angle(AB, Cap, P) = 30", "angle").is_some());
        assert!(at("    tangent supporting AB left", "supporting").is_none());
        assert!(at("    offset(P, Edge) = -5", "offset").is_some());
        assert!(at("    reference span = projection(A, B, X)", "projection").is_some());
        assert!(at("    line Kept = Guide from A to B", "from").is_some());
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
    fn bound_rows_highlight_both_operands_and_contact_modifiers() {
        for (source, expected) in [
            ("Rail.length<=offset(P, Guide)", &["offset"][..]),
            ("gap(Rail, Hole, left)>=3", &["gap", "left"][..]),
            ("right P of Rail", &["right", "of"][..]),
        ] {
            let words: Vec<_> = source_highlights(source)
                .filter_map(|item| match item {
                    SourceHighlight::Keyword(bytes) => Some(&source[bytes]),
                    _ => None,
                })
                .collect();
            assert_eq!(words, expected);
        }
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
