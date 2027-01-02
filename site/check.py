#!/usr/bin/env python3
"""Verify the documented CLI, MCP, Rust and full-sketch reference examples."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from xml.etree import ElementTree

from build import PUBLISHED, ROOT, SITE, git
from drawings import Exporter, command


def expect(condition, message):
    if not condition:
        raise ValueError(message)


def verify_cli(cli, release):
    bracket = (ROOT / "examples/bracket.geom").read_text()
    report = Exporter(cli).report(bracket, "CLI guide bracket")["report"]
    expect(report["status"] == "solved" and report["geometry"]["profiles"], "CLI bracket topology")
    expect("solved" in command(cli, "solve", "examples/bracket.geom").stdout, "CLI human output")
    expect("Solve" in command(cli, "--help").stdout, "CLI installation help")
    for fmt in ("svg", "dxf", "cad-json"):
        result = Exporter(cli).export(bracket, "CLI guide bracket", format=fmt)
        if fmt == "dxf":
            expect("ENTITIES" in result and result.strip().endswith("EOF"), "DXF drawing")
        if fmt == "cad-json":
            exported = json.loads(result)
            expect(exported["schema_version"] == 1 and exported["geometry"]["profiles"], "CAD sketch JSON")
    linkage = (ROOT / "examples/linkage-branches.geom").read_text()
    Exporter(cli).export(linkage, "alternate branch", branch=1)
    expect(command(cli, "export", "-", "--branch", "99", source=linkage).returncode == 4, "branch exit status")
    expect(command(cli, "solve", "-", source="invalid").returncode == 3, "invalid source exit status")
    expect(command(cli, "solve", "no-such-site-test.geom").returncode == 1, "I/O exit status")
    expect(command(cli, "export", "-", "--format", "wrong", source=linkage).returncode == 2, "usage exit status")
    lesson = (SITE / "sketches/start/first-bracket.geom").read_text()
    published = Exporter(release)
    published.export(lesson, "published quickstart bracket")
    changed = published.figure(lesson.replace("width = 60 mm", "width = 72 mm"), "published width exercise")
    expect(all(value in changed.description for value in ("72 mm", "36 mm", "Ø12 mm")), "release parameter changes")
    published.export(git("show", f"{PUBLISHED}:examples/bracket.geom"), "bundled published bracket")


def verify_mcp(cli):
    good = (ROOT / "examples/parametric-plate.geom").read_text()

    def request(number, method, params=None):
        value = {"jsonrpc": "2.0", "method": method}
        if number is not None:
            value["id"] = number
        if params:
            value["params"] = params
        return json.dumps(value)

    messages = [
        request(1, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                  "clientInfo": {"name": "geomera-site-check", "version": "1"}}),
        request(None, "notifications/initialized"),
        request(2, "tools/list"),
        request(3, "tools/call", {"name": "solve_sketch", "arguments": {"source": good}}),
        request(4, "tools/call", {"name": "solve_sketch", "arguments": {"source": "broken"}}),
        request(5, "tools/call", {"name": "export_sketch", "arguments": {"source": good, "format": "svg"}}),
    ]
    completed = command(cli, "mcp", source="\n".join(messages) + "\n")
    expect(completed.returncode == 0, "MCP process")
    results = {message["id"]: message["result"] for line in completed.stdout.splitlines()
               if (message := json.loads(line))}
    expect({tool["name"] for tool in results[2]["tools"]} == {"solve_sketch", "export_sketch"}, "MCP discovery")
    expect(json.loads(results[3]["content"][0]["text"])["report"]["status"] == "solved", "MCP solve")
    expect(results[4]["isError"], "MCP invalid sketch")
    ElementTree.fromstring(results[5]["content"][0]["text"])


def verify_rust():
    usage = (ROOT / "docs/usage.md").read_text()
    snippet = re.search(r"```rust\n(.*?)\n```", usage, re.S)[1]
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    env = os.environ.copy()
    env.setdefault("CARGO_TARGET_DIR", str(target))
    with TemporaryDirectory(prefix="geomera-rust-guide-", dir=target) as directory:
        path = Path(directory)
        (path / "src").mkdir()
        (path / "src/main.rs").write_text(snippet)
        (path / "Cargo.toml").write_text(
            '[package]\nname = "geomera-website-integration-check"\nversion = "0.1.0"\nedition = "2024"\n'
            f'[dependencies]\ngeomera = {{ path = {json.dumps(str(ROOT))}, default-features = false }}\n'
        )
        subprocess.run(["cargo", "run", "--offline", "--quiet"], cwd=path, env=env, check=True, timeout=180)
        ElementTree.parse(path / "bracket.svg")


def verify_fences(cli, release):
    def sketches(text):
        return [source for source in re.findall(r"```geomera\n(.*?)\n```", text, re.S)
                if source.startswith("sketch ")]

    dev = "\n".join(path.read_text() for path in (
        ROOT / "docs/language.md",
        SITE / "content/cheat-sheet.md",
        ROOT / "docs/language-design/values/sketches.md",
    ))
    for exporter, text in (
        (Exporter(cli), dev),
        (Exporter(release), git("show", f"{PUBLISHED}:docs/language.md")),
    ):
        for source in sketches(text):
            exporter.figure(source + "\n", source.splitlines()[0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--release-cli", required=True, type=Path)
    args = parser.parse_args()
    cli, release = args.cli.resolve(), args.release_cli.resolve()
    verify_cli(cli, release)
    verify_mcp(cli)
    verify_rust()
    verify_fences(cli, release)
    print("Verified CLI, MCP, Rust example, and full sketches from both language guides")


if __name__ == "__main__":
    main()
