use super::*;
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
        let relation = parse_relation(&entities, tokens, line)?;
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

fn parse_relation(
    entities: &HashMap<String, Entity>,
    tokens: &[&str],
    line: usize,
) -> Result<Relation, Diagnostic> {
    let point = |name| point(entities, name, line);
    let segment = |name: &str| match entities.get(name) {
        Some(Entity::Line(index)) => Ok(*index),
        _ => Err(syntax(
            line,
            format!("expected a declared line named '{name}'"),
        )),
    };
    let circle = |name: &str, property: &str| {
        let name = name
            .strip_suffix(property)
            .ok_or_else(|| syntax(line, format!("expected a circle followed by '{property}'")))?;
        match entities.get(name) {
            Some(Entity::Circle(index)) => Ok(*index),
            _ => Err(syntax(
                line,
                format!("expected a declared circle named '{name}'"),
            )),
        }
    };
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|number| number.abs() <= 1e9)
            .ok_or_else(|| {
                syntax(
                    line,
                    format!("expected a finite number within ±1e9, got '{text}'"),
                )
            })
    };
    let dimension = |text| {
        let number = number(text)?;
        if number < 1e-6 {
            return Err(syntax(line, "dimensions must be at least 0.000001"));
        }
        Ok(number)
    };
    Ok(match tokens {
        [p, "=", "origin"] => Relation::Fix(point(p)?, Position::new(0.0, 0.0)),
        [p, "=", "(", x, ",", y, ")"] => {
            Relation::Fix(point(p)?, Position::new(number(x)?, number(y)?))
        }
        ["horizontal", name] => Relation::Horizontal(segment(name)?),
        ["vertical", name] => Relation::Vertical(segment(name)?),
        ["parallel", a, b] => Relation::Parallel(segment(a)?, segment(b)?),
        ["perpendicular", a, b] => Relation::Perpendicular(segment(a)?, segment(b)?),
        ["length", name, "=", value] => Relation::Length(segment(name)?, dimension(value)?),
        ["length", name, ">=", value] => Relation::MinLength(segment(name)?, dimension(value)?),
        [name, "=", "midpoint", "(", a, ",", b, ")"] => {
            Relation::Midpoint(circle(name, ".center")?, point(a)?, point(b)?)
        }
        [name, "=", value] if name.ends_with(".center") => {
            Relation::Center(circle(name, ".center")?, point(value)?)
        }
        [name, "=", value] if name.ends_with(".diameter") => {
            Relation::Diameter(circle(name, ".diameter")?, dimension(value)?)
        }
        _ => return Err(syntax(line, "unrecognized constraint")),
    })
}
