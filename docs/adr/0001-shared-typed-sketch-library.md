# 0001 Shared typed sketch library

## Status

Accepted by implementation.

## Context

The same compact sketch source must work through Rust, the CLI, MCP, and
the desktop editor. Geometry and its presentation have different inputs and
change at different rates.

## Decision

Keep parsing, the typed IR, the solver, topology, and exports in an embeddable
Rust library. Validate syntax, resolve names, and enforce entity kinds while
parsing. Apply render options after solving. The CLI and editor are opt-in
dependency boundaries, with the CLI enabled by default for `cargo run`.

## Consequences

Entry points share validation and solve semantics. The core can build
without the native windowing stack. The language uses a single indentation-based
document with a render block. Penrose's Domain, Substance and Style programs
offer a reference for separating geometry from its presentation. KCL offers a
reference for expressing CAD intent as editable text. [Penrose overview](https://penrose.cs.cmu.edu/docs/ref)
[Zoo KCL](https://zoo.dev/docs/kcl)

## Verification

Run `cargo test --locked --no-default-features` for the embedded library and
`cargo test --locked --all-features` for the interface build matrix.
