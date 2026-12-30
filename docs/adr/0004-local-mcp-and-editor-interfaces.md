# 0004 Local MCP and editor interfaces

## Status

Accepted by implementation.

## Context

Agents need a machine-callable interface and authors need a responsive preview
while editing source.

## Decision

Expose local MCP tools over stdio in the CLI binary. Pass source as strings
and return diagnostic or artifact content in the response. The egui editor
submits source revisions to a background solver and publishes results for the
current revision.

## Consequences

MCP clients launch one local executable and retain control of file access.
The editor can keep accepting source input during a solve. Geometry changes
enter through the sketch language, and the canvas supports viewing and export.

## Verification

The [MCP process test](../../tests/interfaces.rs) exercises initialization,
tool discovery, solve, export, and invalid source. Build the desktop interface
with `cargo build --locked --features editor --bin geomera-editor`.
