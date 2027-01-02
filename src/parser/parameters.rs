//! Constant, unit-checked expressions evaluated before constraint lowering.

use super::{Diagnostic, EntityNames, Punct, S, Token, Units, identifier, syntax};
use smallvec::SmallVec;
use std::collections::HashMap;

const MAX_EXPRESSION_DEPTH: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QuantityKind {
    Scalar,
    Length,
    Angle,
}

impl QuantityKind {
    fn name(self) -> &'static str {
        match self {
            Self::Scalar => "a unitless number",
            Self::Length => "a length",
            Self::Angle => "an angle",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Quantity {
    value: f64,
    kind: QuantityKind,
}

impl Quantity {
    pub(super) fn as_target(self, kind: QuantityKind, line: usize) -> Result<f64, Diagnostic> {
        if self.kind == kind || self.kind == QuantityKind::Scalar {
            Ok(self.value)
        } else {
            Err(syntax(
                line,
                format!("expected {}, got {}", kind.name(), self.kind.name()),
            ))
        }
    }
}

#[derive(Default)]
pub(super) struct Bindings<'source> {
    definitions: Vec<Definition<'source>>,
    indices: HashMap<&'source str, usize>,
}

struct Definition<'source> {
    name: &'source str,
    line: usize,
    tokens: Vec<Token<'source>>,
}

pub(super) type Values<'source> = HashMap<&'source str, Quantity>;

impl<'source> Bindings<'source> {
    pub(super) fn collect(
        &mut self,
        line: usize,
        name: &'source str,
        tokens: &[Token<'source>],
    ) -> Result<(), Diagnostic> {
        super::validate_name(name, "parameter", line)?;
        if self.indices.contains_key(name) {
            return Err(syntax(line, format!("duplicate parameter '{name}'")));
        }
        if self.definitions.len() == super::MAX_DECLARATIONS {
            return Err(super::diagnostic(
                "sketch_limit",
                Some(line),
                "at most 192 named parameters are supported",
            ));
        }
        self.indices.insert(name, self.definitions.len());
        self.definitions.push(Definition {
            name,
            line,
            tokens: tokens.to_vec(),
        });
        Ok(())
    }

    pub(super) fn resolve(
        &self,
        units: Units,
        entities: &EntityNames<'source>,
    ) -> Result<Values<'source>, Diagnostic> {
        let mut resolver = Resolver {
            bindings: self,
            entities,
            units,
            values: Values::new(),
            stack: Vec::new(),
        };
        for definition in &self.definitions {
            if entities.contains_key(definition.name) {
                return Err(syntax(
                    definition.line,
                    format!("'{}' is already an entity name", definition.name),
                ));
            }
            resolver.resolve(definition.name, definition.line)?;
        }
        Ok(resolver.values)
    }
}

struct Resolver<'definitions, 'source> {
    bindings: &'definitions Bindings<'source>,
    entities: &'definitions EntityNames<'source>,
    units: Units,
    values: Values<'source>,
    stack: Vec<&'source str>,
}

impl<'source> Resolver<'_, 'source> {
    fn resolve(&mut self, name: &'source str, line: usize) -> Result<Quantity, Diagnostic> {
        if let Some(&value) = self.values.get(name) {
            return Ok(value);
        }
        let definition = self
            .bindings
            .indices
            .get(name)
            .map(|&index| &self.bindings.definitions[index])
            .ok_or_else(|| unknown(name, line, self.entities))?;
        if let Some(start) = self.stack.iter().position(|&pending| pending == name) {
            let cycle = self.stack[start..]
                .iter()
                .copied()
                .chain([name])
                .collect::<Vec<_>>()
                .join(" -> ");
            return Err(syntax(line, format!("parameter cycle: {cycle}")));
        }
        self.stack.push(name);
        let value = evaluate(&definition.tokens, self.units, definition.line, |name| {
            self.resolve(name, definition.line)
        })?;
        self.stack.pop();
        self.values.insert(name, value);
        Ok(value)
    }
}

pub(super) fn unknown(name: &str, line: usize, entities: &EntityNames<'_>) -> Diagnostic {
    if entities.contains_key(name) {
        syntax(
            line,
            format!("'{name}' is an entity, so it cannot be used as a parameter"),
        )
    } else {
        syntax(line, format!("unknown parameter '{name}'"))
    }
}

pub(super) fn evaluate<'source>(
    tokens: &[Token<'source>],
    units: Units,
    line: usize,
    lookup: impl FnMut(&'source str) -> Result<Quantity, Diagnostic>,
) -> Result<Quantity, Diagnostic> {
    evaluate_expression(tokens, units, line, lookup, true).map(|(value, _)| value)
}

pub(super) fn evaluate_prefix<'tokens, 'source>(
    tokens: &'tokens [Token<'source>],
    units: Units,
    line: usize,
    lookup: impl FnMut(&'source str) -> Result<Quantity, Diagnostic>,
) -> Result<(Quantity, &'tokens [Token<'source>]), Diagnostic> {
    evaluate_expression(tokens, units, line, lookup, false)
}

fn evaluate_expression<'tokens, 'source>(
    original: &'tokens [Token<'source>],
    units: Units,
    line: usize,
    mut lookup: impl FnMut(&'source str) -> Result<Quantity, Diagnostic>,
    complete: bool,
) -> Result<(Quantity, &'tokens [Token<'source>]), Diagnostic> {
    let (instructions, remaining) = read_expression(original, line)?;
    if complete && let Some(token) = remaining.first() {
        return Err(syntax(
            line,
            format!("unexpected '{}' in expression", token.text()),
        ));
    }

    // Parse to a flat instruction list before resolving dependencies. This keeps
    // parentheses from multiplying stack depth across chained definitions.
    let mut values = SmallVec::<[Quantity; 8]>::new();
    for instruction in instructions {
        match instruction {
            Instruction::Literal(value, unit) => {
                let value = checked(value, line)?;
                let (kind, scale) = match unit {
                    Some(LiteralUnit::Degrees) => (QuantityKind::Angle, 1.0),
                    Some(LiteralUnit::Length(unit)) => (
                        QuantityKind::Length,
                        unit.millimetres() / units.millimetres(),
                    ),
                    None => (QuantityKind::Scalar, 1.0),
                };
                values.push(Quantity {
                    value: checked(value * scale, line)?,
                    kind,
                });
            }
            Instruction::Reference(name) => values.push(lookup(name)?),
            Instruction::Negate => values.last_mut().expect("unary operand").value *= -1.0,
            Instruction::Binary(operator) => {
                let rhs = values.pop().expect("right operand");
                let lhs = values.pop().expect("left operand");
                values.push(combine(lhs, rhs, operator, line)?);
            }
        }
    }
    Ok((values.pop().expect("parsed expression value"), remaining))
}

pub(crate) fn expression_tail<'t, 's>(tokens: &'t [Token<'s>]) -> Option<&'t [Token<'s>]> {
    read_expression(tokens, 0).ok().map(|(_, rest)| rest)
}

type Instructions<'source> = SmallVec<[Instruction<'source>; 8]>;

fn read_expression<'t, 's>(
    original: &'t [Token<'s>],
    line: usize,
) -> Result<(Instructions<'s>, &'t [Token<'s>]), Diagnostic> {
    let mut reader = Expression {
        remaining: original,
        line,
        instructions: SmallVec::new(),
    };
    reader.sum(0)?;
    Ok((reader.instructions, reader.remaining))
}

enum Instruction<'source> {
    Literal(f64, Option<LiteralUnit>),
    Reference(&'source str),
    Negate,
    Binary(S),
}

enum LiteralUnit {
    Degrees,
    Length(Units),
}

struct Expression<'tokens, 'source> {
    remaining: &'tokens [Token<'source>],
    line: usize,
    instructions: Instructions<'source>,
}

impl<'source> Expression<'_, 'source> {
    fn take(&mut self) -> Option<Token<'source>> {
        let (&first, remaining) = self.remaining.split_first()?;
        self.remaining = remaining;
        Some(first)
    }

    fn sum(&mut self, depth: usize) -> Result<(), Diagnostic> {
        self.product(depth, false)?;
        while let Some(&Punct(operator @ (S::Add | S::Subtract | S::Line | S::DashedLine))) =
            self.remaining.first()
        {
            // In arithmetic a connector is subtraction followed by one or
            // two unary minus signs. Read it only where arithmetic consumes it.
            self.take();
            self.product(depth, operator == S::Line)?;
            let binary = if operator == S::Add {
                S::Add
            } else {
                S::Subtract
            };
            self.instructions.push(Instruction::Binary(binary));
        }
        Ok(())
    }

    fn product(&mut self, depth: usize, negate: bool) -> Result<(), Diagnostic> {
        self.atom(depth, negate)?;
        while let Some(&Punct(operator @ (S::Multiply | S::Divide))) = self.remaining.first() {
            self.take();
            self.atom(depth, false)?;
            self.instructions.push(Instruction::Binary(operator));
        }
        Ok(())
    }

    fn atom(&mut self, depth: usize, mut negate: bool) -> Result<(), Diagnostic> {
        if depth == MAX_EXPRESSION_DEPTH {
            return Err(syntax(self.line, "expression nesting exceeds 32"));
        }
        while let Some(Punct(operator @ (S::Add | S::Subtract | S::Line | S::DashedLine))) =
            self.remaining.first()
        {
            negate ^= matches!(operator, S::Subtract | S::DashedLine);
            self.take();
        }
        match self.take() {
            Some(Punct(S::Open)) => {
                self.sum(depth + 1)?;
                if self.take() != Some(Punct(S::Close)) {
                    return Err(syntax(self.line, "expected ')' in expression"));
                }
            }
            Some(token) if identifier(token.text()) => {
                self.instructions.push(Instruction::Reference(token.text()));
            }
            Some(token) if let Ok(value) = token.text().parse::<f64>() => {
                let unit = self.literal_unit();
                self.instructions.push(Instruction::Literal(value, unit));
            }
            _ => {
                return Err(syntax(
                    self.line,
                    "expected a number or parameter in expression",
                ));
            }
        }
        if negate {
            self.instructions.push(Instruction::Negate);
        }
        Ok(())
    }

    fn literal_unit(&mut self) -> Option<LiteralUnit> {
        let suffix = self.remaining.first()?.text();
        let unit = if suffix == "deg" {
            LiteralUnit::Degrees
        } else {
            LiteralUnit::Length(Units::from_source(suffix)?)
        };
        self.take();
        Some(unit)
    }
}

fn checked(value: f64, line: usize) -> Result<f64, Diagnostic> {
    if value.abs() <= 1e9 {
        Ok(value)
    } else {
        Err(syntax(
            line,
            "expression values must be finite and within ±1e9",
        ))
    }
}

fn combine(lhs: Quantity, rhs: Quantity, operator: S, line: usize) -> Result<Quantity, Diagnostic> {
    use QuantityKind::Scalar;
    let (value, kind) = match operator {
        S::Add | S::Subtract => {
            if lhs.kind != rhs.kind {
                return Err(syntax(
                    line,
                    "addition and subtraction require matching units. Use the same unit type for both operands, such as 'mm' or 'deg'.",
                ));
            }
            let sign = if operator == S::Add { 1.0 } else { -1.0 };
            (lhs.value + sign * rhs.value, lhs.kind)
        }
        S::Multiply => {
            if lhs.kind != Scalar && rhs.kind != Scalar {
                return Err(syntax(line, "multiplication requires one unitless operand"));
            }
            let kind = if lhs.kind == Scalar {
                rhs.kind
            } else {
                lhs.kind
            };
            (lhs.value * rhs.value, kind)
        }
        S::Divide => {
            if rhs.value == 0.0 {
                return Err(syntax(line, "cannot divide by zero"));
            }
            let kind = if lhs.kind == rhs.kind {
                Scalar
            } else if rhs.kind == Scalar {
                lhs.kind
            } else {
                return Err(syntax(
                    line,
                    "division requires matching units or a unitless divisor",
                ));
            };
            (lhs.value / rhs.value, kind)
        }
        _ => unreachable!("only arithmetic produces a binary instruction"),
    };
    Ok(Quantity {
        value: checked(value, line)?,
        kind,
    })
}
