releases/
Start

Releases and downloads
Choose documentation and sketches for the Geomera version you are running.

## Published release · v0.1.0

[Download Geomera for macOS (Apple silicon)](https://github.com/hugoferreira/geomera/releases/download/v0.1.0/Geomera-0.1.0-macOS-arm64.zip).
The ZIP contains Geomera.app, the command-line executable, example sketches,
and the Apache-2.0 licence. See the [release and checksums](https://github.com/hugoferreira/geomera/releases/tag/v0.1.0)
and the [five-minute first drawing](/start/). Open the
[v0.1.0 language guide](/releases/v0.1.0/language/) or the
[v0.1.0 usage reference](/releases/v0.1.0/usage/) while working with this binary.

## Development documentation

The [development language guide](/reference/), [gallery](/examples/) and
[editor guide](/editor/) follow the source revision shown on each page. The
local v0.2.0 tag represents an intermediate version. The development branch
contains further language changes. The published download remains v0.1.0.

### Upgrading sketches from 0.1

Version 0.1 uses `x_axis` and `y_axis`. The v0.2.0 tag adopts `X` and `Y`.
Development source also writes measurements as properties and calls.
For example, `length Edge = 20` becomes `Edge.length = 20`, and
`angle Edge = 0` becomes `angle(X, Edge) = 0`. Coordinate properties
still use lowercase `.x` and `.y`.
[Measurement migration](/reference/migration/)

### Rust library and automation

Pin an integration to the source revision whose language and API it expects.
See the [v0.2.0 source notes](https://github.com/hugoferreira/geomera/blob/main/docs/releases/v0.2.0.md#rust-library-and-automation)
for typed completion changes and the [integration guides](/integrations/) for
current CLI, Rust, and MCP usage.
