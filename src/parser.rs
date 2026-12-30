use super::*;
use planar::{Axis, Locus, PointRef, Symmetry};
use std::collections::HashMap;

const MAX_SOURCE_BYTES: usize = 64 * 1024;
const MAX_PARAMETERS: usize = 96;
const MAX_DECLARATIONS: usize = 192;
const MAX_CONSTRAINTS: usize = 192;

#[derive(Clone, Copy)]
enum Entity {
    Point(usize),
    Line(usize),
    Circle(usize),
}

#[derive(Clone, Copy)]
enum Block {
    Constraints,
    Render,
}

pub fn parse(source: &str) -> Result<Sketch, Diagnostic> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(diagnostic("sketch_limit", None, "source exceeds 64 KiB"));
    }
    let mut input = source.lines().enumerate().filter_map(|(index, text)| {
        let text = text.split('#').next().unwrap_or_default().trim_end();
        (!text.is_empty()).then_some((index + 1, text))
    });
    let Some((line, header)) = input.next() else {
        return Err(syntax(1, "expected 'sketch NAME'"));
    };
    if header.starts_with(char::is_whitespace) {
        return Err(syntax(line, "the sketch header must start at column 1"));
    }
    let header: Vec<_> = header.split_whitespace().collect();
    let ["sketch", name] = header.as_slice() else {
        return Err(syntax(line, "expected 'sketch NAME'"));
    };
    if !identifier(name) {
        return Err(syntax(line, "invalid sketch name"));
    }

    let mut sketch = Sketch {
        name: (*name).into(),
        units: Units::default(),
        points: Vec::new(),
        lines: Vec::new(),
        circles: Vec::new(),
        constraints: Vec::new(),
        render: RenderOptions::default(),
    };
    let mut entities = HashMap::new();
    let mut pending_lines = Vec::new();
    let mut pending_constraints = Vec::new();
    let mut body_indent = None;
    let mut block_indent = None;
    let mut block = None;
    let mut seen_units = false;
    for (line, text) in input {
        let content = text.trim_start();
        let indent = text.len() - content.len();
        if indent == 0 || text[..indent].bytes().any(|byte| byte != b' ') {
            return Err(syntax(line, "indent the sketch body with spaces"));
        }
        let body_indent = *body_indent.get_or_insert(indent);
        let tokens = tokenize(content);
        if indent != body_indent {
            if indent < body_indent || indent != *block_indent.get_or_insert(indent) {
                return Err(syntax(line, "unexpected indentation"));
            }
            match block {
                Some(Block::Constraints) => {
                    if pending_constraints.len() == MAX_CONSTRAINTS {
                        return Err(diagnostic(
                            "sketch_limit",
                            Some(line),
                            "at most 192 constraints are supported",
                        ));
                    }
                    pending_constraints.push((line, tokens));
                }
                Some(Block::Render) => {
                    let [option, value] = tokens.as_slice() else {
                        return Err(syntax(
                            line,
                            "expected 'dimensions on|off' or 'construction on|off'",
                        ));
                    };
                    let on = match *value {
                        "on" => true,
                        "off" => false,
                        _ => return Err(syntax(line, "expected 'on' or 'off'")),
                    };
                    match *option {
                        "dimensions" => sketch.render.dimensions = on,
                        "construction" => sketch.render.construction = on,
                        _ => return Err(syntax(line, "unknown render option")),
                    }
                }
                None => return Err(syntax(line, "unexpected indentation")),
            }
            continue;
        }

        block = None;
        block_indent = None;
        let (construction, tokens) = match tokens.as_slice() {
            ["construction", rest @ ..] => (true, rest),
            tokens => (false, tokens),
        };
        match tokens {
            ["constrain"] if !construction => block = Some(Block::Constraints),
            ["render"] if !construction => block = Some(Block::Render),
            ["units", unit] if !construction && !seen_units => {
                seen_units = true;
                sketch.units = match *unit {
                    "mm" => Units::Mm,
                    "cm" => Units::Cm,
                    "m" => Units::M,
                    "in" => Units::In,
                    _ => return Err(syntax(line, "expected units mm, cm, m or in")),
                };
            }
            ["point", names @ ..] | ["circle", names @ ..] => {
                let is_point = tokens[0] == "point";
                if names.is_empty() || names.len() % 2 == 0 {
                    return Err(syntax(line, "expected a comma-separated list of names"));
                }
                for (index, name) in names.iter().enumerate() {
                    if index % 2 == 1 {
                        if *name != "," {
                            return Err(syntax(line, "expected ',' between names"));
                        }
                        continue;
                    }
                    if 2 * sketch.points.len()
                        + 3 * sketch.circles.len()
                        + if is_point { 2 } else { 3 }
                        > MAX_PARAMETERS
                    {
                        return Err(diagnostic(
                            "sketch_limit",
                            Some(line),
                            "at most 96 geometric parameters are supported",
                        ));
                    }
                    let entity = if is_point {
                        Entity::Point(sketch.points.len())
                    } else {
                        Entity::Circle(sketch.circles.len())
                    };
                    declare(&mut entities, name, entity, line)?;
                    let declarations = if is_point {
                        &mut sketch.points
                    } else {
                        &mut sketch.circles
                    };
                    declarations.push(Declaration {
                        name: (*name).into(),
                        construction,
                    });
                }
            }
            ["line", name, "=", start, operator @ ("--" | "---"), end] => {
                declare(&mut entities, name, Entity::Line(pending_lines.len()), line)?;
                let style = if *operator == "---" {
                    LineStyle::Dashed
                } else {
                    LineStyle::Default
                };
                pending_lines.push((
                    line,
                    Declaration {
                        name: (*name).into(),
                        construction,
                    },
                    *start,
                    *end,
                    style,
                ));
            }
            _ => {
                return Err(syntax(
                    line,
                    "expected units, point, line, circle, constrain or render",
                ));
            }
        }
    }
    for (line, declaration, start, end, style) in pending_lines {
        let start = point(&entities, start, line)?;
        let end = point(&entities, end, line)?;
        if start == end {
            return Err(syntax(line, "a line needs two distinct point names"));
        }
        sketch.lines.push(Line {
            declaration,
            start,
            end,
            style,
        });
    }
    for (line, tokens) in pending_constraints {
        let (soft, tokens) = match tokens.as_slice() {
            ["prefer", rest @ ..] => (true, rest),
            tokens => (false, tokens),
        };
        let relation = OperandReader {
            entities: &entities,
            sketch: &sketch,
            line,
        }
        .relation(tokens)?;
        sketch.constraints.push(Constraint {
            line,
            soft,
            relation,
        });
    }
    Ok(sketch)
}

fn syntax(line: usize, message: impl Into<String>) -> Diagnostic {
    diagnostic("invalid_source", Some(line), message)
}

fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn declare(
    entities: &mut HashMap<String, Entity>,
    name: &str,
    entity: Entity,
    line: usize,
) -> Result<(), Diagnostic> {
    if !identifier(name) {
        return Err(syntax(line, format!("invalid entity name '{name}'")));
    }
    if entities.len() == MAX_DECLARATIONS {
        return Err(diagnostic(
            "sketch_limit",
            Some(line),
            "at most 192 entities are supported",
        ));
    }
    if entities.insert(name.into(), entity).is_some() {
        return Err(syntax(line, format!("duplicate entity '{name}'")));
    }
    Ok(())
}

fn point(entities: &HashMap<String, Entity>, name: &str, line: usize) -> Result<usize, Diagnostic> {
    match entities.get(name) {
        Some(Entity::Point(index)) => Ok(*index),
        _ => Err(syntax(
            line,
            format!("expected a declared point named '{name}'"),
        )),
    }
}

fn tokenize(mut text: &str) -> Vec<&str> {
    fn punctuation(text: &str) -> usize {
        if text.starts_with("---") {
            3
        } else if text.starts_with("--") || text.starts_with(">=") {
            2
        } else {
            usize::from(text.starts_with([',', '(', ')', '=']))
        }
    }
    let mut tokens = Vec::new();
    loop {
        text = text.trim_start();
        if text.is_empty() {
            return tokens;
        }
        let length = match punctuation(text) {
            0 => text
                .char_indices()
                .skip(1)
                .find(|&(index, char)| char.is_whitespace() || punctuation(&text[index..]) != 0)
                .map_or(text.len(), |(index, _)| index),
            length => length,
        };
        let (token, rest) = text.split_at(length);
        tokens.push(token);
        text = rest;
    }
}

struct OperandReader<'a> {
    entities: &'a HashMap<String, Entity>,
    sketch: &'a Sketch,
    line: usize,
}

impl OperandReader<'_> {
    fn error(&self, message: impl Into<String>) -> Diagnostic {
        syntax(self.line, message)
    }

    fn segment(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared line named '{name}'"))),
        }
    }

    fn circle(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Circle(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared circle named '{name}'"))),
        }
    }

    fn point_ref(&self, name: &str) -> Result<PointRef, Diagnostic> {
        if let Some(name) = name.strip_suffix(".center") {
            return Ok(PointRef::Center(self.circle(name)?));
        }
        if let Some((line, endpoint @ ("start" | "end"))) = name.rsplit_once('.') {
            let line = &self.sketch.lines[self.segment(line)?];
            return Ok(PointRef::Point(if endpoint == "start" {
                line.start
            } else {
                line.end
            }));
        }
        if let Some(Entity::Point(index)) = self.entities.get(name) {
            return Ok(PointRef::Point(*index));
        }
        if name == "origin" {
            return Ok(PointRef::Origin);
        }
        Err(self.error(format!("expected a point reference, got '{name}'")))
    }

    fn supporting_line(&self, name: &str) -> Result<Locus, Diagnostic> {
        Ok(match name {
            "x_axis" => Locus::XAxis,
            "y_axis" => Locus::YAxis,
            _ => Locus::Line(self.segment(name)?),
        })
    }

    fn number(&self, text: &str) -> Result<f64, Diagnostic> {
        text.parse::<f64>()
            .ok()
            .filter(|number| number.abs() <= 1e9)
            .ok_or_else(|| {
                self.error(format!(
                    "expected a finite number within ±1e9, got '{text}'"
                ))
            })
    }

    fn dimension(&self, text: &str) -> Result<f64, Diagnostic> {
        let number = self.number(text)?;
        if number < 1e-6 {
            return Err(self.error("dimensions must be at least 0.000001"));
        }
        Ok(number)
    }

    fn symmetric(
        &self,
        a: &str,
        b: &str,
        symmetry: Symmetry,
        reversed: bool,
    ) -> Result<Planar, Diagnostic> {
        match (self.entities.get(a), self.entities.get(b)) {
            (Some(Entity::Line(a)), Some(Entity::Line(b))) => {
                let (a, b) = (&self.sketch.lines[*a], &self.sketch.lines[*b]);
                let [start, end] = if reversed {
                    [b.end, b.start]
                } else {
                    [b.start, b.end]
                };
                Ok(Planar::Symmetric(
                    vec![
                        (PointRef::Point(a.start), PointRef::Point(start)),
                        (PointRef::Point(a.end), PointRef::Point(end)),
                    ],
                    symmetry,
                ))
            }
            _ if reversed => Err(self.error("'reversed' requires two lines")),
            _ => Ok(Planar::Symmetric(
                vec![(self.point_ref(a)?, self.point_ref(b)?)],
                symmetry,
            )),
        }
    }

    fn relation(&self, tokens: &[&str]) -> Result<Relation, Diagnostic> {
        let p = |name| self.point_ref(name);
        let line = |name| self.segment(name);
        let fixed = |target: PointRef, position| match target {
            PointRef::Point(index) => Relation::Fix(index, position),
            _ => Relation::Planar(Planar::FixPoint(target, position)),
        };
        let relation = match tokens {
            [point, "=", "origin"] => return Ok(fixed(p(point)?, Position::new(0.0, 0.0))),
            [point, "=", "(", x, ",", y, ")"] => {
                return Ok(fixed(
                    p(point)?,
                    Position::new(self.number(x)?, self.number(y)?),
                ));
            }
            ["horizontal", name] => return Ok(Relation::Horizontal(line(name)?)),
            ["vertical", name] => return Ok(Relation::Vertical(line(name)?)),
            ["parallel", a, b] => return Ok(Relation::Parallel(line(a)?, line(b)?)),
            ["perpendicular", a, b] => return Ok(Relation::Perpendicular(line(a)?, line(b)?)),
            ["length", name, "=", value] => {
                return Ok(Relation::Length(line(name)?, self.dimension(value)?));
            }
            ["length", name, ">=", value] => {
                return Ok(Relation::MinLength(line(name)?, self.dimension(value)?));
            }
            [name, "=", value] if name.ends_with(".diameter") => {
                let circle = self.circle(name.strip_suffix(".diameter").unwrap())?;
                return Ok(Relation::Diameter(circle, self.dimension(value)?));
            }
            [target, "=", "midpoint", "(", a, ",", b, ")"] => match (p(target)?, p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(a), PointRef::Point(b)) => {
                    return Ok(Relation::Midpoint(circle, a, b));
                }
                (target, a, b) => Planar::Midpoint(target, a, b),
            },
            [attribute, "=", value] if attribute.ends_with(".x") || attribute.ends_with(".y") => {
                let (point, axis) = attribute.rsplit_once('.').unwrap();
                Planar::CoordinateDifference(
                    if axis == "x" { Axis::X } else { Axis::Y },
                    PointRef::Origin,
                    p(point)?,
                    self.number(value)?,
                )
            }
            [a, "=", b] => match (p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(point)) => {
                    return Ok(Relation::Center(circle, point));
                }
                (a, b) => Planar::Coincident(a, b),
            },
            ["on", point, name] => {
                let locus = match self.entities.get(*name) {
                    Some(Entity::Line(index)) => Locus::Segment(*index),
                    Some(Entity::Circle(index)) => Locus::Circle(*index),
                    _ => self.supporting_line(name)?,
                };
                Planar::On(p(point)?, locus)
            }
            ["on", point, "supporting", name] => Planar::On(p(point)?, Locus::Line(line(name)?)),
            [axis @ ("horizontal" | "vertical"), a, b, rest @ ..] => {
                let value = match rest {
                    [] => 0.0,
                    ["=", value] => self.number(value)?,
                    _ => return Err(self.error("expected two points and an optional distance")),
                };
                Planar::CoordinateDifference(
                    if *axis == "horizontal" {
                        Axis::Y
                    } else {
                        Axis::X
                    },
                    p(a)?,
                    p(b)?,
                    value,
                )
            }
            ["collinear", a, b] => Planar::CollinearLines(line(a)?, line(b)?),
            ["collinear", a, b, c] => Planar::CollinearPoints(p(a)?, p(b)?, p(c)?),
            ["symmetric", a, b, "about", mirror, rest @ ..]
                if matches!(rest, [] | ["reversed"]) =>
            {
                self.symmetric(
                    a,
                    b,
                    Symmetry::Mirror(self.supporting_line(mirror)?),
                    !rest.is_empty(),
                )?
            }
            ["symmetric", a, b, "around", center, rest @ ..]
                if matches!(rest, [] | ["reversed"]) =>
            {
                self.symmetric(a, b, Symmetry::Central(p(center)?), !rest.is_empty())?
            }
            _ => return Err(self.error("unrecognized constraint")),
        };
        Ok(Relation::Planar(relation))
    }
}
