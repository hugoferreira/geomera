"""Generate site figures using the native Geomera command-line interface."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree


@dataclass(frozen=True)
class Figure:
    svg: str
    description: str
    status: str
    freedom: int | None
    branches: int


def command(cli, *args, source=None):
    return subprocess.run([cli, *args], input=source, text=True, capture_output=True, timeout=30)


class Exporter:
    def __init__(self, cli):
        self.cli = cli

    def report(self, source, name):
        run = command(self.cli, "solve", "-", "--json", source=source)
        if run.returncode not in {0, 3, 4}:
            raise ValueError(f"{name}: solve exited {run.returncode}: {run.stderr}")
        return json.loads(run.stdout)

    def export(self, source, name, branch=0, format="svg"):
        run = command(self.cli, "export", "-", "--branch", str(branch), "--format", format, source=source)
        if run.returncode:
            raise ValueError(f"{name}: export exited {run.returncode}: {run.stderr}")
        if format == "svg":
            ElementTree.fromstring(run.stdout)
        return run.stdout

    def figure(self, source, name, branch=0):
        result = self.report(source, name)
        report = result.get("report", {})
        if not report.get("geometry"):
            raise ValueError(f"{name}: expected feasible geometry, got {result.get('error', report)}")
        svg = self.export(source, name, branch)
        root = ElementTree.fromstring(svg)
        desc = root.find("{http://www.w3.org/2000/svg}desc")
        return Figure(svg, desc.text if desc is not None else "", report["status"],
                      report["degrees_of_freedom"], 1 + len(report["alternatives"]))


def source_variant(source, setting, enabled):
    value = "on" if enabled else "off"
    pattern = rf"(?m)^(\s*{setting}) (on|off)$"
    if re.search(pattern, source):
        return re.sub(pattern, rf"\g<1> {value}", source)
    if re.search(r"(?m)^    render\s*$", source):
        return re.sub(r"(?m)^    render[ \t]*$", f"    render\n        {setting} {value}", source, count=1)
    return source.rstrip() + f"\n    render\n        {setting} {value}\n"


def example_index(root):
    pattern = re.compile(r'^\| \[([^\]]+)\]\(([^/]+\.geom)\) \| (.*?) \| <img .*?alt="([^"]+)"', re.M)
    return {Path(path).stem: (label, description, alt)
            for label, path, description, alt in pattern.findall((root / "examples/README.md").read_text())}


# Tags and exercises supplement the descriptions in examples/README.md.
EXERCISES = {
    "arc-sweep": ("Intermediate", "Curves", "Compare the sweep label with the shortest angle label. Try reversing the endpoints and choosing a compatible signed sweep.", "dimensions-and-angles"),
    "bracket": ("Beginner", "Profiles", "Change the bore diameter. Then increase the width and notice how the midpoint keeps the bore centered.", "placement-and-connectivity"),
    "clearance-bounds": ("Intermediate", "Constraints", "Increase the minimum gap and observe which feasible positions remain available.", "bounds"),
    "contact-angle": ("Advanced", "Curves", "Narrow the contact angle range and compare the resulting signed turn.", "contact-and-clearance"),
    "cubic-transition": ("Advanced", "Curves", "Switch from derivative to tangent continuity to free the derivative magnitude at the join.", "splines"),
    "cutting-plane": ("Intermediate", "Drafting", "Change the section label or reverse the view arrows and compare the source view.", "drafting-strokes"),
    "dimension-targets": ("Intermediate", "Drafting", "Change a preferred target and compare the displayed target with the feasible value.", "rendering"),
    "drafting-marks": ("Intermediate", "Drafting", "Change the center mark size or shorten the crossed centerlines.", "drafting-strokes"),
    "drag-point": ("Beginner", "Constraints", "Open the sketch in the desktop editor and drag B. Inspect the preference added to the source.", "soft-constraints"),
    "elliptic-trim": ("Advanced", "Curves", "Change a semiaxis and watch the trimmed path retain contact with the straight edges.", "ellipses"),
    "extend-arc-to-path": ("Advanced", "Curves", "Move the cutting segment and check which isolated crossing is first in the arc’s direction.", "lines-and-arcs-from-guides"),
    "extend-arc-to-point": ("Advanced", "Curves", "Choose another stop on the supporting circle and compare the length of the continuation.", "lines-and-arcs-from-guides"),
    "extend-to-path": ("Intermediate", "Constraints", "Move the circle toward the guide and observe how the selected forward hit changes.", "placement-and-connectivity"),
    "extend-to-point": ("Intermediate", "Constraints", "Move the stop point along the guide’s direction. Try moving it off the supporting line and inspect the diagnostic.", "placement-and-connectivity"),
    "fixed-dimensions": ("Intermediate", "Drafting", "Change both chain-dimension offsets together to move their shared baseline.", "rendering"),
    "hyperbolic-section": ("Advanced", "Curves", "Change a semiaxis to compare the curvature of the same selected branch.", "parabolas-and-hyperbolas"),
    "linkage-branches": ("Intermediate", "Constraints", "Change the preferred joint height from 18 to -18. Both branches remain feasible and their order changes.", "soft-constraints"),
    "oblique-bore": ("Advanced", "Curves", "Adjust the minor semiaxis and inspect how hatching clips at the oval and at the bore.", "ellipses"),
    "ordered-arc": ("Advanced", "Curves", "Move one waypoint along the circle. Compare a position within the sweep with one beyond its endpoints.", "entities"),
    "parabolic-reflector": ("Advanced", "Curves", "Increase the focal distance and compare the resulting reflector section.", "parabolas-and-hyperbolas"),
    "parametric-bracket": ("Beginner", "Profiles", "Edit width while leaving the dependent depth and bore expressions in place.", "named-parameters"),
    "projected-dimensions": ("Intermediate", "Drafting", "Compare a projected width along X with an aligned dimension along the bevel.", "rendering"),
    "rational-quarter-circle": ("Advanced", "Curves", "Adjust the middle weight and compare how the curve and the hatched region change.", "splines"),
    "reference-measurements": ("Intermediate", "Drafting", "Increase the bore and inspect the change in net profile area and perimeter in the solve report.", "named-reference-measurements"),
    "refraction": ("Advanced", "Applications", "Change the index ratio to 1 and compare the transmitted direction with the incoming ray.", "refraction"),
    "rigid-bracket": ("Intermediate", "Constraints", "Change the rigid group’s placement while keeping the reference pose intact.", "fixed-entities-and-rigid-groups"),
    "rounded-slot": ("Intermediate", "Profiles", "Change both straight lengths together through their equality and inspect the tangent ends.", "contact-and-clearance"),
    "section-hatching": ("Intermediate", "Drafting", "Change hatch angle and spacing. Follow the strokes across the recess and around the hole.", "section-hatching"),
    "slotted-flange": ("Advanced", "Profiles", "Change one mount diameter and inspect the matching diameter, bounded slot, and hatched cut material.", "section-hatching"),
    "stepped-section": ("Advanced", "Drafting", "Compare the aligned and projected diameter spans and move one annotation to the other side.", "rendering"),
    "triangular-grid": ("Intermediate", "Constraints", "Change the grid spacing and check whether the triangle still admits feasible vertex sites.", "grid"),
    "trim-with-guides": ("Advanced", "Curves", "Compare the drawing with construction guides visible. Move a cutter and see how the intersection moves.", "lines-and-arcs-from-guides"),
}


def important_rows(source):
    explanations = {
        "hatch": "Clip hatch strokes to the selected profile, leaving its holes clear.",
        "dimension": "Draw a measurement from the selected branch with the stated placement.",
        "dimensions": "Set drawing visibility for the sketch’s dimension annotations.",
        "refract": "Join the directed rays using the index ratio at their interface.",
        "prefer": "Rank feasible configurations by how closely they satisfy this target.",
        "rigid": "Preserve the reference pose’s internal shape while allowing group placement.",
        "tangent": "Require contact with a common tangent and select any stated branch or contact point.",
        "smooth": "Join the splines with the specified continuity at their shared endpoint.",
        "snap": "Restrict the listed point references to sites of the declared grid.",
        "centerline": "Draw a long–short line between the selected point references.",
        "centermark": "Draw a cross at the path’s center.",
        "cutline": "Locate and label the cutting plane and orient its view arrows.",
        "reference": "Name a read-only measurement from the selected branch.",
        "param": "Evaluate this named parameter before solving so dependent dimensions follow it.",
        "along": "Keep the new path between the endpoints of its bounded guide.",
        "continue": "Start the tail at the end of the guide and follow its direction.",
        "parallel": "Constrain the two line directions to be parallel.",
        "perpendicular": "Constrain the two line directions to meet at a right angle.",
        "symmetric": "Relate the marked operands through reflection or central symmetry.",
    }
    important = []
    for number, line in enumerate(source.splitlines(), 1):
        row = line.strip()
        keyword = row.partition(" ")[0]
        explanation = explanations.get(keyword)
        if " = extended(" in row:
            explanation = "Locate the first eligible hit beyond the guide’s end."
        elif " = intersection(" in row:
            explanation = "Place this point where both referenced paths meet."
        elif " from " in row and keyword in {"line", "arc", "ellipse", "parabola", "hyperbola", "spline"}:
            explanation = "Give the finite path its start and end points."
        elif re.match(r"[\w.]+\.(length|diameter|radius|sweep|major|minor) (=|>=|<=)", row):
            explanation = "Drive or bound this path measurement with the expression on the right."
        elif ".center = midpoint(" in row:
            explanation = "Keep the center halfway between the two point references."
        if explanation:
            important.append((number, row, explanation))
    return important


def figure_html(url, alt, label="", *, eager=False):
    loading = "" if eager else ' loading="lazy" decoding="async"'
    caption = f"<figcaption>{escape(label)}</figcaption>" if label else ""
    return f'<figure class="figure"><div class="drawing"><img src="{url}" alt="{escape(alt)}"{loading}></div>{caption}</figure>'
