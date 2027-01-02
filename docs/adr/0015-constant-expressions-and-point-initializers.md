# 0015 Constant expressions and point initializers

## Status

Accepted.

## Context

ADR 0014 made measurement syntax predictable across constraints,
references and annotations. Known numeric values still used different
rules at coordinates, drawing options and spline coefficients. Several
point constructions also had separate declaration and relation forms.

## Decision

Use the constant expression grammar in every field that consumes a
known number. Validate units, sign, range, and coefficient structure at
the recipient. Resolve named parameters before lowering typed geometry,
including settings that appear earlier in the sketch. In an affine
measurement target, apply the same scalar grammar to the factor and
retain a single solver measurement.

A point declaration can initialize a named point using the existing
hard placement relations, including coordinates, existing point
references and midpoint. Branching intersection and directed extension
remain named constructions. Numeric fields lower to evaluated values,
and point initializers lower to the same typed relations as their
constraint equivalents.

The source map keeps spans for standalone coordinate literals. Canvas
edits update an editable axis without replacing a parameter expression.
Presentation options read constants and preserve the solver's existing
geometry and evaluation phases.

## Consequences

The change is additive. Contextual words can be parameters even within
qualifier-bearing rows. Delimiters and expression boundaries identify
their role. Point initializers consume the usual entity and constraint
limits and retain separate entity identity. Explicit named-point
coincidence uses the existing profile vertex rule.

See the [design review](../language-design/values/README.md) for the other
candidates, distinctions that remain explicit, and the complete sketches.

## Verification

Scalar and source-map tests compare literal and calculated coordinates,
exercise contextual keywords, and validate unit and range diagnostics.
The editor tests check that a drag preserves an adjacent expression and
its source comment. See the [verification record](../language-design/values/verification.md)
for corpus and performance comparisons.
