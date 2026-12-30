//! Lexical spellings shared by the sketch parser and editor.
use std::ops::Range;

macro_rules! spellings {
    ($name:ident { $($variant:ident => $text:tt),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum $name { $($variant),+ }

        impl $name {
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
}

const RADIUS: &str = "radius";

spellings!(Keyword {
    Sketch => "sketch",
    Units => "units",
    Point => "point",
    Line => "line",
    Circle => "circle",
    Arc => "arc",
    Construction => "construction",
    Constrain => "constrain",
    Render => "render",
    Dimension => "dimension",
    Dimensions => "dimensions",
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
    Fix => "fix",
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
});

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Property {
    Start,
    End,
    Center,
    Radius,
    Diameter,
    Sweep,
    Support,
    X,
    Y,
}

impl Property {
    pub(super) fn circle_size(text: &str) -> Option<(&str, Self)> {
        Self::split(text).filter(|(_, property)| matches!(property, Self::Radius | Self::Diameter))
    }

    pub(super) fn split(text: &str) -> Option<(&str, Self)> {
        let (name, property) = text.rsplit_once('.')?;
        let property = match property {
            "start" => Self::Start,
            "end" => Self::End,
            "center" => Self::Center,
            RADIUS => Self::Radius,
            "diameter" => Self::Diameter,
            "sweep" => Self::Sweep,
            "support" => Self::Support,
            "x" => Self::X,
            "y" => Self::Y,
            _ => return None,
        };
        Some((name, property))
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
        allow_sign = after_close && token == Token::Word(Keyword::Radius);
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

/// Highlight statement keywords without treating keyword-named operands as reserved.
pub fn source_highlights(line: &str) -> impl Iterator<Item = SourceHighlight> {
    let comment = line.find('#').unwrap_or(line.len());
    let mut tokens = tokens(&line[..comment]).peekable();
    let mut highlights = [None, None, None];
    for slot in &mut highlights[..2] {
        let Some((Token::Word(keyword), span)) = tokens.next() else {
            break;
        };
        if matches!(tokens.peek(), Some((Token::Punct(Symbol::Equal), _))) {
            break;
        }
        *slot = Some(SourceHighlight::Keyword(span));
        if !matches!(keyword, Keyword::Construction | Keyword::Prefer) {
            break;
        }
    }
    if comment < line.len() {
        highlights[2] = Some(SourceHighlight::Comment(comment..line.len()));
    }
    highlights.into_iter().flatten()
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
        assert_eq!(source_highlights("    distance = origin").next(), None);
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
