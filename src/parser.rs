use super::*;
mod relations;

use relations::OperandReader;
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

enum Block {
    Constraints { indent: Option<usize> },
    Render { indent: Option<usize> },
}

struct PendingLine<'a> {
    line: usize,
    declaration: Declaration,
    start: &'a str,
    end: &'a str,
    style: LineStyle,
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
        if indent < body_indent {
            return Err(syntax(line, "unexpected indentation"));
        }
        if indent > body_indent {
            match &mut block {
                Some(Block::Constraints { indent: base }) => {
                    collect_constraint(
                        &mut pending_constraints,
                        *base.get_or_insert(indent),
                        indent,
                        line,
                        tokens,
                    )?;
                }
                Some(Block::Render { indent: base }) => {
                    if indent != *base.get_or_insert(indent) {
                        return Err(syntax(line, "unexpected indentation"));
                    }
                    parse_render_option(&mut sketch.render, line, &tokens)?;
                }
                None => return Err(syntax(line, "unexpected indentation")),
            }
            continue;
        }

        block = None;
        let (construction, tokens) = match tokens.as_slice() {
            ["construction", rest @ ..] => (true, rest),
            tokens => (false, tokens),
        };
        match tokens {
            ["constrain"] if !construction => block = Some(Block::Constraints { indent: None }),
            ["render"] if !construction => block = Some(Block::Render { indent: None }),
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
                pending_lines.push(PendingLine {
                    line,
                    declaration: Declaration {
                        name: (*name).into(),
                        construction,
                    },
                    start,
                    end,
                    style,
                });
            }
            _ => {
                return Err(syntax(
                    line,
                    "expected units, point, line, circle, constrain or render",
                ));
            }
        }
    }
    for PendingLine {
        line,
        declaration,
        start,
        end,
        style,
    } in pending_lines
    {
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

fn collect_constraint<'a>(
    pending: &mut Vec<(usize, PendingConstraint<'a>)>,
    base_indent: usize,
    indent: usize,
    line: usize,
    tokens: Vec<&'a str>,
) -> Result<(), Diagnostic> {
    match indent.cmp(&base_indent) {
        std::cmp::Ordering::Less => Err(syntax(line, "unexpected indentation")),
        std::cmp::Ordering::Equal => {
            if pending.len() == MAX_CONSTRAINTS {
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
            pending.push((line, constraint));
            Ok(())
        }
        std::cmp::Ordering::Greater => {
            let Some((
                _,
                PendingConstraint::Rigid {
                    indent: member_indent,
                    members,
                    ..
                },
            )) = pending.last_mut()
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
            Ok(())
        }
    }
}

fn parse_render_option(
    render: &mut RenderOptions,
    line: usize,
    tokens: &[&str],
) -> Result<(), Diagnostic> {
    let [option, value] = tokens else {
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
        "dimensions" => render.dimensions = on,
        "construction" => render.construction = on,
        _ => return Err(syntax(line, "unknown render option")),
    }
    Ok(())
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
