#!/usr/bin/env python3
"""Compare the baseline gallery with the current source and executable."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
from subprocess import check_output, run


ROOT = Path(__file__).resolve().parents[2]
BASELINE = "f38e238"


def execute(executable, source, *arguments):
    result = run([executable, *arguments], input=source, capture_output=True, cwd=ROOT)
    if result.returncode:
        raise ValueError(f"{executable.name} returned {result.returncode}: {result.stderr.decode().strip()}")
    return result.stdout, result.stderr


def compare(old, new, path):
    original = check_output(["git", "show", f"{BASELINE}:{path}"], cwd=ROOT)
    current = (ROOT / path).read_bytes()
    old_report = execute(old, original, "solve", "-", "--json")
    new_report = execute(new, current, "solve", "-", "--json")
    if old_report != new_report:
        raise ValueError(f"{path}: solve report changed")
    branches = 1 + len(json.loads(old_report[0])["report"]["alternatives"])
    for branch in range(branches):
        for kind in ("svg", "dxf", "cad-json"):
            args = ("export", "-", "--format", kind, "--branch", str(branch))
            if execute(old, original, *args) != execute(new, current, *args):
                raise ValueError(f"{path}: branch {branch} changed in {kind}")
    return branches, original != current


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline_cli", type=Path)
    parser.add_argument("current_cli", type=Path)
    args = parser.parse_args()
    old = args.baseline_cli.resolve(strict=True)
    new = args.current_cli.resolve(strict=True)
    paths = check_output(["git", "ls-tree", "-r", "--name-only", BASELINE, "examples"], cwd=ROOT)
    examples = sorted(path for path in paths.decode().splitlines() if path.endswith(".geom"))
    with ThreadPoolExecutor(max_workers=4) as pool:
        results = list(pool.map(lambda path: compare(old, new, path), examples))
    print(f"{len(examples)} sketches, {sum(b for b, _ in results)} sampled branches, "
          f"{sum(changed for _, changed in results)} source rewrites. All outputs byte-identical.")


if __name__ == "__main__":
    main()
