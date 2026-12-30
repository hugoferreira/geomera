# Geomera

Geomera is a Rust library and set of interfaces for constraint-based 2D sketches.

- Use the terms in [the vocabulary](docs/vocabulary.md) in code, documentation,
  and user-facing text. Define new domain terms there in the same change.
- Follow the [sketch language design principles](docs/language.md#design-principles)
  when changing source syntax.
- Read [library instructions](src/AGENTS.md) for parsing, solving, topology,
  and exports.
- Read [CLI and MCP instructions](src/bin/geomera/AGENTS.md) for commands and
  protocol changes.
- Read [editor instructions](src/bin/geomera-editor/AGENTS.md) for the native UI.
- On macOS, apply the APFS worktree skill at
  `~/.agents/skills/apfs-dev/SKILL.md` for Git worktree operations.
- Commit each verified milestone before starting the next milestone.
- Run `cargo fmt --all -- --check`, `cargo test --locked`, and
  `cargo clippy --locked --all-targets --all-features -- -D warnings`.
  Use `cargo test --locked --no-default-features` for the library-only build.
