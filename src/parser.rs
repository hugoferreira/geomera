use super::*;
use planar::{
    Angle, AngleTarget, Axis, CircleBranch, Gap, Locus, Measure, MeasureTarget, PointRef, Pose,
    RigidPose, Side, Symmetry,
};
use std::collections::{HashMap, HashSet};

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

enum PendingConstraint<'a> {
    Statement(Vec<&'a str>),
    Rigid {
        soft: bool,
        indent: Option<usize>,
        members: Vec<(usize, Vec<&'a str>)>,
    },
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
            if matches!(block, Some(Block::Constraints))
                && block_indent.is_some_and(|base| indent > base)
            {
                let Some((
                    _,
                    PendingConstraint::Rigid {
                        indent: member_indent,
                        members,
                        ..
                    },
                )) = pending_constraints.last_mut()
                else {
                    return Err(syntax(line, "unexpected indentation"));
                };
                if indent != *member_indent.get_or_insert(indent) {
                    return Err(syntax(line, "inconsistent rigid group indentation"));
                }
                if members.len() == MAX_PARAMETERS {
                    return Err(diagnostic(
                        "sketch_limit",
                        Some(line),
                        "too many rigid group members",
                    ));
                }
                members.push((line, tokens));
                continue;
            }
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
                    let constraint = match tokens.as_slice() {
                        ["rigid"] | ["prefer", "rigid"] => PendingConstraint::Rigid {
                            soft: tokens.len() == 2,
                            indent: None,
                            members: Vec::new(),
                        },
                        _ => PendingConstraint::Statement(tokens),
                    };
                    pending_constraints.push((line, constraint));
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
    for (line, pending) in pending_constraints {
        let reader = OperandReader {
            entities: &entities,
            sketch: &sketch,
            line,
        };
        let (soft, relation) = match pending {
            PendingConstraint::Statement(tokens) => match tokens.as_slice() {
                ["prefer", rest @ ..] => (true, reader.relation(rest)?),
                _ => (false, reader.relation(&tokens)?),
            },
            PendingConstraint::Rigid { soft, members, .. } => (soft, reader.rigid(&members)?),
        };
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
        Ok(match (name, self.entities.get(name)) {
            ("x_axis", None) => Locus::XAxis,
            ("y_axis", None) => Locus::YAxis,
            _ => Locus::Line(self.segment(name)?),
        })
    }

    fn locus(&self, name: &str) -> Result<Locus, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(Locus::Segment(*index)),
            Some(Entity::Circle(index)) => Ok(Locus::Circle(*index)),
            _ => self.supporting_line(name),
        }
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

    fn measure(&self, tokens: &[&str]) -> Result<Measure, Diagnostic> {
        let p = |name| self.point_ref(name);
        Ok(match tokens {
            ["length", name] => Measure::Length(self.segment(name)?),
            ["distance", point] => Measure::Distance(PointRef::Origin, p(point)?),
            ["distance", a, b]
                if matches!(self.entities.get(*b), Some(Entity::Line(_)))
                    || (matches!(*b, "x_axis" | "y_axis") && !self.entities.contains_key(*b)) =>
            {
                Measure::Offset(p(a)?, self.supporting_line(b)?)
            }
            ["distance", a, b] => Measure::Distance(p(a)?, p(b)?),
            ["distance", a, b, "along", axis] => {
                Measure::Projection(p(a)?, p(b)?, self.supporting_line(axis)?)
            }
            [property] if property.ends_with(".radius") => {
                Measure::Radius(self.circle(property.strip_suffix(".radius").unwrap())?)
            }
            [property] if property.ends_with(".diameter") => {
                Measure::Diameter(self.circle(property.strip_suffix(".diameter").unwrap())?)
            }
            _ => return Err(self.error("expected a length, distance, radius or diameter")),
        })
    }

    fn target_measure(&self, tokens: &[&str]) -> Result<MeasureTarget, Diagnostic> {
        let (tokens, factor) = match tokens {
            [factor, "*", rest @ ..] => (rest, self.number(factor)?),
            _ => (tokens, 1.0),
        };
        let (tokens, offset) = match tokens {
            [rest @ .., "+", value] => (rest, self.number(value)?),
            [rest @ .., "-", value] => (rest, -self.number(value)?),
            _ => (tokens, 0.0),
        };
        Ok(MeasureTarget {
            measure: Some(self.measure(tokens)?),
            factor,
            offset,
        })
    }

    fn measure_relation(&self, lhs: &[&str], rhs: &[&str]) -> Result<Relation, Diagnostic> {
        let measure = self.measure(lhs)?;
        let target = match rhs {
            [number] if !number.ends_with(".radius") && !number.ends_with(".diameter") => {
                match measure {
                    Measure::Length(line) => {
                        return Ok(Relation::Length(line, self.dimension(number)?));
                    }
                    Measure::Diameter(circle) => {
                        return Ok(Relation::Diameter(circle, self.dimension(number)?));
                    }
                    Measure::Radius(circle) => {
                        return Ok(Relation::Diameter(circle, 2.0 * self.dimension(number)?));
                    }
                    _ => {}
                }
                let value = self.number(number)?;
                if matches!(measure, Measure::Distance(..)) && value < 0.0 {
                    return Err(self.error("point distance must be nonnegative"));
                }
                MeasureTarget {
                    measure: None,
                    factor: 0.0,
                    offset: value,
                }
            }
            tokens => self.target_measure(tokens)?,
        };
        Ok(Relation::Planar(Planar::Measure(measure, target)))
    }

    fn angle(&self, tokens: &[&str]) -> Result<Angle, Diagnostic> {
        let (from, to) = match tokens {
            ["angle", to] => (Locus::XAxis, *to),
            ["angle", from, to] => (self.supporting_line(from)?, *to),
            _ => return Err(self.error("expected an angle with one or two directions")),
        };
        Ok(Angle {
            from,
            to: self.supporting_line(to)?,
        })
    }

    fn angle_relation(&self, lhs: &[&str], rhs: &[&str]) -> Result<Relation, Diagnostic> {
        let target = match rhs {
            [number] => AngleTarget::Degrees(self.number(number)?.rem_euclid(360.0)),
            tokens => AngleTarget::Angle(self.angle(tokens)?),
        };
        let relation = match lhs {
            ["angle", a, b, "at", p] => {
                Planar::ContactAngle(self.locus(a)?, self.locus(b)?, self.point_ref(p)?, target)
            }
            _ => Planar::Angle(self.angle(lhs)?, target),
        };
        Ok(Relation::Planar(relation))
    }

    fn gap(&self, operands: &[&str]) -> Result<Gap, Diagnostic> {
        let [a, b, modifiers @ ..] = operands else {
            return Err(self.error("expected two lines or circles"));
        };
        match (self.entities.get(*a), self.entities.get(*b)) {
            (Some(Entity::Line(first)), Some(Entity::Line(second))) if modifiers.is_empty() => {
                Ok(Gap::Lines {
                    first: *first,
                    second: *second,
                })
            }
            (Some(Entity::Line(line)), Some(Entity::Circle(circle)))
            | (Some(Entity::Circle(circle)), Some(Entity::Line(line))) => {
                let side = match modifiers {
                    [] => Side::Either,
                    ["left"] => Side::Left,
                    ["right"] => Side::Right,
                    _ => return Err(self.error("expected optional 'left' or 'right'")),
                };
                Ok(Gap::LineCircle {
                    line: *line,
                    circle: *circle,
                    side,
                })
            }
            (Some(Entity::Circle(first)), Some(Entity::Circle(second))) if first != second => {
                let branch = match modifiers {
                    ["external"] => CircleBranch::External,
                    ["internal"] => CircleBranch::Internal,
                    _ => {
                        return Err(self.error("expected 'external' or 'internal' between circles"));
                    }
                };
                Ok(Gap::Circles {
                    first: *first,
                    second: *second,
                    branch,
                })
            }
            _ => Err(self.error("expected a compatible pair of distinct lines or circles")),
        }
    }

    fn tangent(&self, operands: &[&str]) -> Result<Planar, Diagnostic> {
        let (operands, bounded) = match operands {
            ["supporting", rest @ ..] => (rest, false),
            tokens => (tokens, true),
        };
        let (operands, contact) = match operands {
            [rest @ .., "at", point] => (rest, Some(self.point_ref(point)?)),
            tokens => (tokens, None),
        };
        let pair = self.gap(operands)?;
        match pair {
            Gap::Lines { .. } => return Err(self.error("use 'collinear' for two lines")),
            Gap::Circles { .. } if !bounded => {
                return Err(self.error("'supporting' requires a line"));
            }
            _ => {}
        }
        Ok(Planar::Tangent {
            pair,
            contact,
            bounded,
        })
    }

    fn position(&self, x: &str, y: &str) -> Result<Position, Diagnostic> {
        Ok(Position::new(self.number(x)?, self.number(y)?))
    }

    fn fixed(&self, name: &str, values: &[&str]) -> Result<Planar, Diagnostic> {
        let mut pose = Pose::default();
        match values {
            ["(", x, ",", y, ")", "--", "(", u, ",", v, ")"] => {
                let line = &self.sketch.lines[self.segment(name)?];
                let a = self.position(x, y)?;
                let b = self.position(u, v)?;
                if b.minus(a).norm() <= 1e-9 {
                    return Err(self.error("a fixed line must have distinct endpoints"));
                }
                pose.points = vec![
                    (PointRef::Point(line.start), a),
                    (PointRef::Point(line.end), b),
                ];
            }
            ["(", x, ",", y, ")", "radius", radius] => {
                let circle = self.circle(name)?;
                pose.points
                    .push((PointRef::Center(circle), self.position(x, y)?));
                pose.radii.push((circle, self.dimension(radius)?));
            }
            _ => {
                return Err(self.error("expected two line endpoints or a circle center and radius"));
            }
        }
        Ok(Planar::Fixed(pose))
    }

    fn rigid(&self, members: &[(usize, Vec<&str>)]) -> Result<Relation, Diagnostic> {
        let mut pose = Pose::default();
        let mut points = HashSet::new();
        let mut radii = HashMap::new();
        for (line, member) in members {
            let reader = Self {
                line: *line,
                ..*self
            };
            match member.as_slice() {
                [name, "=", "(", x, ",", y, ")"] => {
                    let point = reader.point_ref(name)?;
                    if point == PointRef::Origin {
                        return Err(reader.error(
                            "a rigid group member must be a declared point, endpoint or center",
                        ));
                    }
                    if !points.insert(point) {
                        return Err(reader.error(format!("duplicate rigid group point '{name}'")));
                    }
                    pose.points.push((point, reader.position(x, y)?));
                }
                [property, "=", value]
                    if property.ends_with(".radius") || property.ends_with(".diameter") =>
                {
                    let (name, kind) = property.rsplit_once('.').unwrap();
                    let circle = reader.circle(name)?;
                    if radii.insert(circle, *line).is_some() {
                        return Err(
                            reader.error(format!("duplicate rigid group size for '{name}'"))
                        );
                    }
                    let size = reader.dimension(value)?;
                    pose.radii
                        .push((circle, if kind == "diameter" { size / 2.0 } else { size }));
                }
                _ => {
                    return Err(
                        reader.error("expected a point assignment or circle size in a rigid group")
                    );
                }
            }
        }
        if pose.points.is_empty() {
            return Err(self.error("a rigid group needs at least one reference point"));
        }
        for &(circle, _) in &pose.radii {
            if !points.contains(&PointRef::Center(circle)) {
                let name = &self.sketch.circles[circle].name;
                return Err(syntax(
                    radii[&circle],
                    format!("a rigid group must give '{name}.center' as well as its size"),
                ));
            }
        }
        Ok(Relation::Planar(Planar::Rigid(RigidPose::new(pose))))
    }

    fn relation(&self, tokens: &[&str]) -> Result<Relation, Diagnostic> {
        if let Some(equal) = tokens.iter().position(|token| *token == "=") {
            let (lhs, rhs) = (&tokens[..equal], &tokens[equal + 1..]);
            match lhs {
                ["gap", _, ..] => {
                    let [value] = rhs else {
                        return Err(self.error("expected a numeric gap"));
                    };
                    return Ok(Relation::Planar(Planar::Gap(
                        self.gap(&lhs[1..])?,
                        self.number(value)?,
                    )));
                }
                ["angle", _, ..] => return self.angle_relation(lhs, rhs),
                ["length" | "distance", _, ..] => return self.measure_relation(lhs, rhs),
                [property] if property.ends_with(".radius") || property.ends_with(".diameter") => {
                    return self.measure_relation(lhs, rhs);
                }
                _ => {}
            }
        }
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
            ["length", name, ">=", value] => {
                return Ok(Relation::MinLength(line(name)?, self.dimension(value)?));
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
            ["fix", name, "=", values @ ..] => self.fixed(name, values)?,
            ["tangent", operands @ ..] if !operands.starts_with(&["="]) => {
                self.tangent(operands)?
            }
            ["on", point, name] => Planar::On(p(point)?, self.locus(name)?),
            ["on", point, "supporting", name] => Planar::On(p(point)?, Locus::Line(line(name)?)),
            [axis @ ("horizontal" | "vertical"), a, b] => Planar::CoordinateDifference(
                if *axis == "horizontal" {
                    Axis::Y
                } else {
                    Axis::X
                },
                p(a)?,
                p(b)?,
                0.0,
            ),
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
