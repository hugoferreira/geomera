# 0014 Measurement properties and calls

## Status

Proposed.

## Context

The sketch language grew several forms for reading a measurement. A
radius used a property, a length used a prefix, and distances changed
meaning with operand type or a trailing qualifier. Dimension annotations
needed to repeat the parser's operand boundaries before reading placement.

## Decision

Use `Path.length` for line and arc length. Use parenthesized,
comma-separated calls for paired and qualified measurements and for
profile measurements. A directed angle always names both directions.
A contact angle supplies the contact point as its third argument.
Keep properties and calls spelled the same in any context that supports
the measurement. The typed sketch, evaluation phases and exported
formats retain their existing meaning.

The parser accepts canonical spellings and diagnoses retired forms.
Statement names remain contextual. Delimiters identify a call and its
operands independently of declarations. Completion and highlighting
use the shared call syntax.

## Consequences

The closing parenthesis identifies the end of a measurement before a
target, expression offset, or annotation placement. Calls require
commas and parentheses. Line and arc construction, guided declarations,
and qualifier-bearing predicates keep their existing geometric cues.
The [design comparison](../language-design/alternatives.md) gives the
alternatives and complete sketches.

## Verification

Check measured relations and targets, named references, graphical
dimensions, source spans, and completion. Compare solved branches and
SVG, DXF and CAD sketch JSON exports across the example migration.
