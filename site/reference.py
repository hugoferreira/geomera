"""Publish syntax cards from the native editor's help definitions."""
from html import escape
import json
import re

STRING = r'"(?:[^"\\]|\\.)*"'
PROPERTY = re.compile(rf'Property::new\(\s*SourceProperty::(\w+),\s*({STRING}),\s*({STRING}),\s*({STRING}),\s*\w+,\s*\)')
CONSTRAINT = re.compile(rf'Kind::(\w+) => \(\s*({STRING}),\s*({STRING}),\s*({STRING}),\s*\)')

PROPERTY_EXAMPLES = {
    "start": "trim-with-guides", "end": "extend-to-point", "center": "bracket",
    "radius": "rounded-slot", "diameter": "parametric-bracket", "length": "bracket",
    "sweep": "arc-sweep", "major": "oblique-bore", "minor": "oblique-bore",
    "focus1": "oblique-bore", "focus2": "hyperbolic-section", "focus": "parabolic-reflector",
    "vertex": "parabolic-reflector", "focal": "parabolic-reflector", "transverse": "hyperbolic-section",
    "conjugate": "hyperbolic-section", "support": "trim-with-guides", "x": "linkage-branches", "y": "linkage-branches",
}

CONSTRAINT_EXAMPLES = {
    "Fixed": "parametric-plate", "Rigid": "rigid-bracket", "Coincident": "slotted-flange",
    "Midpoint": "parametric-bracket", "Incidence": "trim-with-guides", "Along": "trim-with-guides",
    "ArcFrom": "extend-arc-to-point", "ArcOrder": "ordered-arc", "Continue": "extend-arc-to-path",
    "Extended": "extend-to-path", "Horizontal": "drag-point", "Vertical": "drafting-marks",
    "Coordinate": "linkage-branches", "Parallel": "parametric-bracket", "Perpendicular": "bracket",
    "Collinear": "extend-to-point", "Symmetric": "triangular-grid", "Length": "bracket",
    "Distance": "projected-dimensions", "Radius": "rounded-slot", "Diameter": "parametric-bracket",
    "Angle": "contact-angle", "Sweep": "arc-sweep", "Snap": "triangular-grid",
    "Gap": "clearance-bounds", "Tangent": "rounded-slot", "Continuity": "cubic-transition",
    "Refraction": "refraction",
}


def source_cards(root, file, pattern, expected, key):
    help_source = (root / f"src/bin/geomera-editor/help/{file}.rs").read_text()
    items = [(kind, *(json.loads(item) for item in strings)) for kind, *strings in pattern.findall(help_source)]
    if {key(item) for item in items} != set(expected) or len(items) != len(expected):
        raise ValueError(f"{file} help metadata changed. Update the published construct mapping.")
    return items


def reference_cards(site, root, Page, entries):
    properties = source_cards(root, "property", PROPERTY, PROPERTY_EXAMPLES, lambda row: row[1].removeprefix("."))
    constraints = source_cards(root, "constraint", CONSTRAINT, CONSTRAINT_EXAMPLES, lambda row: row[0])
    syntax_source = (root / "src/syntax.rs").read_text()
    definition = re.search(r"spellings!\(pub Property \{(.*?)\}; ALL\);", syntax_source, re.S)
    kinds = set(re.findall(r"^\s*(\w+)\s*=>", definition[1], re.M)) if definition else set()
    if kinds != {row[0] for row in properties}:
        raise ValueError("published property list differs from Rust property definitions")

    def page(kind, title, rows):
        toc = []
        sections = []
        for label, description, syntax, example, alt in rows:
            ident = re.sub(r"[^a-z0-9]+", "-", label.lower()).strip("-")
            toc.append(("h2", ident, label))
            related = entries[example][0]
            full = site.href(f"examples/{example}/")
            image = site.href(f"drawings/{example}.svg") if not alt else site.href(f"drawings/learn/{alt}.svg")
            image_alt = entries[example][2] if not alt else f"Solved illustration for {label}"
            sections.append(
                f'<section><h2 id="{ident}"><code>{escape(label)}</code></h2><p>{escape(description)}</p>'
                f'<div class="syntax-pair">{site.code(syntax, "geom")}<figure class="figure"><div class="drawing">'
                f'<img src="{image}" alt="{escape(image_alt)}" loading="lazy"></div>'
                f'<figcaption><a href="{full}">{escape(related)} →</a></figcaption></figure></div></section>'
            )
        site.page(Page(f"reference/{kind}/", title, "Canonical forms and solved drawings for the development language.", "Reference"),
                  "".join(sections), toc=toc)

    page("properties", "Properties", (
        (label, description, syntax, PROPERTY_EXAMPLES[label[1:]], "supporting" if label == ".support" else "")
        for _, label, description, syntax in properties
    ))
    labels = {"ArcFrom": "arc from", "ArcOrder": "before", "Coincident": "coincidence", "Continuity": "smooth",
              "Incidence": "on", "Refraction": "refract", "Symmetric": "symmetric", "Tangent": "tangent"}
    illustrations = {"Perpendicular": "right-angle", "Symmetric": "mirror", "Tangent": "tangent-external", "Incidence": "bounded"}
    page("constraints", "Constraints", (
        (labels.get(kind, kind.lower()), description, syntax + "\n# Example\n" + snippet, CONSTRAINT_EXAMPLES[kind],
         illustrations.get(kind, ""))
        for kind, description, syntax, snippet in constraints
    ))
