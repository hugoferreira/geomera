integrations/
Integrate
development
Automate drawings
Use Geomera from shell scripts, Rust applications, and MCP clients.

## Build the interfaces

Use Rust 1.95 or later. Clone the repository and run the commands below
from the repository root. Check out the project revision you want to use.
The CLI and MCP server share one executable.

```sh
cargo build --locked --bin geomera
./target/debug/geomera --help
```

[Published CLI and source builds](/releases/) ·
[Canonical usage and data contracts](/integrations/usage/)

## CLI

Use the maintained bracket to inspect a solve. Pipe source through stdin
with `-`, and use `--json` to read versioned status and geometry.

```sh
geomera solve examples/bracket.geom
cat examples/bracket.geom | geomera solve - --json
```

The remaining commands assume `geomera` is on PATH. Use
`./target/debug/geomera` from the repository root for a local build.

```sh
geomera export examples/bracket.geom --format svg > bracket.svg
geomera export examples/bracket.geom --format dxf > bracket.dxf
geomera export examples/bracket.geom --format cad-json > bracket.json
geomera export examples/linkage-branches.geom --branch 1 > linkage-below.svg
```

SVG and DXF contain the selected drawing. CAD sketch JSON carries the
typed IR, solved geometry and profile topology. Use an adapter to import
it into another CAD application. A solve JSON object includes
`schema_version`, `ok`, and either `report` or `error`. Read
`report.status`, `report.degrees_of_freedom`, `diagnostics`, `geometry`,
and `alternatives`. A feasible underdetermined sketch exits successfully.

| Status | Meaning |
| --- | --- |
| 0 | Feasible result. |
| 1 | I/O or serialization failure. |
| 2 | Invalid command or arguments. |
| 3 | Source failed validation. |
| 4 | No feasible geometry or the requested export branch is unavailable. |

Output artifacts and structured reports go to stdout. Human diagnostics go
to stderr. Inspect the exit status before publishing a generated drawing.

## Rust

Add the local dependency to the consuming project. This configuration
omits the optional CLI and desktop dependencies.

```toml
geomera = { path = "../geomera", default-features = false }
```

{{rust-example}}

Look at `report.status` and `report.diagnostics` before using results
in a caller. The geometry collections contain named points and paths,
and `profiles` records outer boundaries and holes. Use
`report.branch_geometry(index)` to select an alternative when available.
[Library API source](https://github.com/hugoferreira/geomera/blob/main/src/lib.rs) ·
[Build the API reference locally](#api-documentation)

## MCP

Point your client’s stdio configuration at your local Geomera executable.
Replace the example absolute path with the one on your machine.

{{mcp-config}}

| Tool | Inputs | Result |
| --- | --- | --- |
| `solve_sketch` | `source` | Solve JSON with status, diagnostics, and geometry. |
| `export_sketch` | `source`, `format`, optional `branch` | SVG, DXF, or CAD sketch JSON as text. |

Keep sketch source in the project. Ask the agent to read the dimensions
and clearances you care about, send source to `solve_sketch`, and inspect
the solve status, degrees of freedom, and diagnostic lines. If the result
is unresolved, adjust one constraint or branch condition and solve again.
Once the geometry meets the drawing requirements, export the chosen
branch. The tools accept source strings and return results to the client,
which decides where to save artifacts.
[Protocol and response details](/integrations/usage/#mcp-server)

## Maintain a drawing alongside Markdown

Keep a file such as `bracket.geom` next to the documentation it supports.
Generate a sibling SVG from it, then use a relative image link with a
description that makes sense without the drawing.

```sh
geomera export examples/bracket.geom --format svg > bracket.svg
```

```markdown
![Rectangular bracket with a centered circular bore](bracket.svg)
```

Pin the Geomera version in CI. Regenerate the SVG when sketch source
changes, and check the diff along with the source. When replacing an
existing artifact in a script, export to a temporary file and move it
into place after success so a failed solve preserves the previous image.

## API documentation

Run `cargo doc --locked --no-default-features --open` from the repository
to browse Rust types and functions. Use the [library and solver overview](/internals/)
to follow their data flow.
