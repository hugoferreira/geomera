# CLI and MCP

This directory adapts the sketch library to the CLI and MCP stdio.

- Keep artifact and JSON stdout free of logs and human diagnostics.
- Preserve the [exit statuses and wire fields](../../../docs/usage.md).
- Keep MCP tools read-only and source-string based.
- Run `cargo test --test interfaces` to check the process contracts.
