"""Product homepage and generated example gallery."""
from html import escape
import json
import re

from drawings import EXERCISES, example_index, figure_html, important_rows, source_variant


def gallery(site, root, Page):
    index = example_index(root)
    entries = {}
    for file in sorted((root / "examples").glob("*.geom")):
        name = file.stem
        title, description, alt = index.get(name, (
            name.replace("-", " ").capitalize(), "Editable Geomera sketch with a solved drawing.",
            f"Solved Geomera drawing for {name.replace('-', ' ')}",
        ))
        level, topic, exercise, section = EXERCISES.get(name, (
            "", "Other", "Change one constraint and compare the drawing and solve status.", "sketch-structure",
        ))
        source = file.read_text()
        figure = site.native.figure(source, name)
        site.write(f"sources/{name}.geom", source)
        site.write(f"drawings/{name}.svg", figure.svg)
        entries[name] = (title, description, alt, level, topic, exercise, section, source, figure)

    for name, (title, description, alt, level, topic, exercise, section, source, figure) in entries.items():
        doc_route = f"examples/{name}/"
        views = []
        if name == "linkage-branches":
            site.write(f"drawings/{name}-alternate.svg", site.native.export(source, name, branch=1))
            views.append((name + "-alternate", "Branch 1 · joint below the base"))
            preferred = re.sub(r"(?m)^(\s*prefer Joint\.y = )18$", r"\g<1>-18", source)
            site.write(f"drawings/{name}-preferred-below.svg", site.native.figure(preferred, name).svg)
            views.append((name + "-preferred-below", "Branch 0 after choosing a lower preferred height"))
        if name == "trim-with-guides":
            with_guides = source_variant(source, "construction", True)
            site.write(f"drawings/{name}-construction.svg", site.native.figure(with_guides, name).svg)
            views.append((name + "-construction", "Construction geometry visible"))
        if name == "slotted-flange":
            bare = source_variant(source, "dimensions", False)
            site.write(f"drawings/{name}-outline.svg", site.native.figure(bare, name).svg)
            views.append((name + "-outline", "Dimension annotations hidden"))
        rows = important_rows(source)[:8]
        notes = "".join(f"<li>Line {row} <code>{escape(code)}</code><br>{escape(note)}</li>"
                        for row, code, note in rows)
        related = [key for key, entry in entries.items() if key != name and entry[4] == topic][:3]
        if not related:
            related = ["bracket", "parametric-bracket"]
        related_html = "".join(f'<li><a href="{site.href(f"examples/{key}/")}">{escape(entries[key][0])}</a></li>'
                               for key in related)
        summary = " · ".join(filter(None, (level, topic, figure.status,
                  f"{figure.freedom} degrees of freedom" if figure.freedom is not None else "",
                  f"{figure.branches} sampled branches" if figure.branches > 1 else "")))
        actions = (f'<div class="actions"><a class="button primary" href="{site.href(f"playground/?example={name}")}">Open in playground</a>'
                   f'<a class="button" href="{site.href(f"sources/{name}.geom")}" download>Download .geom</a>'
                   f'<a class="button" href="{site.href(f"drawings/{name}.svg")}" download>Download SVG</a></div>')
        extra = "".join(figure_html(site.href(f"drawings/{view}.svg"), label, label) for view, label in views)
        body = (f'<p class="meta">{escape(summary)}</p>{actions}<div class="example-pair">'
                f'{figure_html(site.href(f"drawings/{name}.svg"), alt, "Preferred branch", eager=True)}'
                f'{site.code(source, "geom", [row for row, _, _ in rows])}</div>'
                f'{f"<div class=example-views>{extra}</div>" if extra else ""}'
                '<div class="example-notes prose"><div><h2>Read the sketch</h2>'
                f'<p>{escape(description)}</p>{f"<ul>{notes}</ul>" if notes else ""}'
                f'<p><a href="{site.href(f"reference/#{section}")}">Read the language reference →</a></p></div>'
                f'<div><h2>Try a change</h2><p>{escape(exercise)}</p><h3>Related examples</h3><ul>{related_html}</ul>'
                f'<a href="{site.href("examples/")}">All examples →</a></div></div>')
        site.page(Page(doc_route, title, description, "", "development"), body, wide=True)

    def cards(names):
        return "".join(
            f'<article class="example-card" data-level="{escape(entries[name][3])}" data-topic="{escape(entries[name][4])}">'
            f'<a href="{site.href(f"examples/{name}/")}" aria-label="{escape(entries[name][0])}">'
            f'{figure_html(site.href(f"drawings/{name}.svg"), entries[name][2])}'
            f'<span class="card-title">{escape(entries[name][0])}<span aria-hidden="true">↗</span></span></a>'
            f'<p>{escape(entries[name][1])}</p>'
            f'<p class="meta">{escape(" · ".join(filter(None, entries[name][3:5])))}</p></article>'
            for name in names
        )

    levels = ["Beginner", "Intermediate", "Advanced"]
    topics = sorted({entry[4] for entry in entries.values()})
    options = lambda values: "".join(f"<option>{escape(value)}</option>" for value in values)
    filters = ('<div class="gallery-filters" hidden><label>Search examples<input type="search" id="gallery-query" placeholder="Try hatch or tangent"></label>'
               f'<label>Experience<select id="gallery-level"><option value="">All levels</option>{options(levels)}</select></label>'
               f'<label>Topic<select id="gallery-topic"><option value="">All topics</option>{options(topics)}</select></label>'
               '<p role="status" id="gallery-count"></p></div>')
    featured = ["slotted-flange", "parametric-bracket", "rounded-slot", "rational-quarter-circle",
                "linkage-branches", "stepped-section"]
    ordered = featured + sorted(entries.keys() - set(featured),
                                key=lambda key: ((levels + [""]).index(entries[key][3]), entries[key][0]))
    site.page(Page("examples/", "Example gallery", f"Explore {len(entries)} solved sketches, from a first bracket to hatched sections and optical refraction.", "", "development"),
              f'{filters}<div class="example-grid" id="gallery">{cards(ordered)}</div>', wide=True, script="gallery.js")
    return entries, cards


def homepage(site, Page, entries, cards):
    source = entries["parametric-bracket"][7]
    variants = []
    views = []
    for width in range(50, 81, 5):
        number = f"{width / 10:g}"
        sketch = source.replace("param width = 6 cm", f"param width = {number} cm")
        figure = site.native.figure(sketch, f"homepage width {width}")
        view = re.search(r'viewBox="([^"]+)"', figure.svg)
        x, y, w, h = map(float, view[1].split())
        views.append((x, y, x + w, y + h, figure.svg))
        dimensions = [piece.removeprefix("Driving dimension · ") for piece in figure.description.split(". ")]
        if len(dimensions) != 3:
            raise ValueError("the homepage bracket must have three driving dimensions")
        variants.append({"width": number, "drawing": site.href(f"demo/bracket-{width}.svg"), "dimensions": dimensions})
    left = min(view[0] for view in views)
    top = min(view[1] for view in views)
    right = max(view[2] for view in views)
    bottom = max(view[3] for view in views)
    camera = " ".join(f"{value:.5f}" for value in (left, top, right - left, bottom - top))
    for variant, view in zip(variants, views):
        svg = re.sub(r'viewBox="[^"]+"', f'viewBox="{camera}"', view[-1], count=1)
        # Recolor the dimensions for the plate. Geometry and label placement stay as exported.
        svg = svg.replace("#355d70", "#8c4817")
        svg = re.sub(r'stroke-width="([0-9.]+)"',
                     lambda match: f'stroke-width="{float(match[1]) * 1.4:.5f}"', svg)
        site.write(variant["drawing"].removeprefix(site.base), svg)
    site.write("demo/bracket.json", json.dumps(variants))
    initial = variants[2]
    # The excerpt preserves source order. The full sketch is linked directly below it.
    excerpt = [*source.splitlines()[:5], "    # Point and path declarations", "    constrain",
               "        AB.length = width", "        BC.length = depth", "        Hole.diameter = bore",
               "    render", "        dimension AB.length below", "        dimension BC.length right",
               "        dimension Hole.diameter"]
    snippet = site.highlight("\n".join(excerpt), [5]).replace(
        'width = <span class="tok-number">6</span>', 'width = <span class="tok-number" id="demo-source-width">6</span>')
    dim = initial["dimensions"]
    body = f'''
<section class="hero" aria-labelledby="home-title">
  <div class="hero-intro">
    <div><p class="eyebrow">Mermaid for geometry</p><h1 id="home-title">Geometry<br>you can write.</h1></div>
    <div><p class="hero-lede">Describe a 2D sketch in plain text. Set lengths, angles, and relationships. Geomera solves the constraints and draws the result.</p>
    <div class="actions"><a class="button primary" href="{site.href("start/")}">Draw your first sketch <span aria-hidden="true">→</span></a>
    <a class="button" href="{site.href("releases/")}">Download</a></div></div>
  </div>
  <div class="workbench">
    <div class="workbench-source">
      <div class="workbench-bar"><span>parametric-bracket.geom</span><a href="{site.href("examples/parametric-bracket/")}">Full sketch ↗</a></div>
      <pre tabindex="0"><code>{snippet}</code></pre>
    </div>
    <div class="workbench-drawing">
      <div class="workbench-bar"><span>Solved drawing</span><a href="{site.href("playground/?example=parametric-bracket")}">Live playground ↗</a></div>
      <div class="workbench-plate"><img id="demo-drawing" src="{initial["drawing"]}" alt="Bracket with a 60 mm width, 30 mm depth, and 10 mm bore" width="600" height="300"></div>
      <div class="workbench-controls">
        <noscript><style>.range {{ display: none }}</style></noscript>
        <div class="range"><label for="demo-width">Width <output id="demo-value" for="demo-width">6 cm</output></label>
        <input id="demo-width" type="range" min="50" max="80" step="5" value="60" aria-valuetext="6 centimeters" disabled></div>
        <div class="demo-dimensions" aria-live="polite"><span>Width <strong>{dim[0]}</strong></span><span>Depth <strong>{dim[1]}</strong></span><span>Bore <strong>{dim[2]}</strong></span></div>
      </div>
    </div>
  </div>
  <p class="bench-caption"><span>Development syntax · Precomputed with Geomera</span>
    <span>Depth follows half the width. The bore follows one sixth.</span></p>
</section>
<section class="home-section" aria-labelledby="drawings-title">
  <div class="section-head"><div><h2 id="drawings-title">From sketch to drawing</h2><p>Open any drawing to see the constraints, download the source, or try a change.</p></div><a href="{site.href("examples/")}">Browse all {len(entries)} examples →</a></div>
  <div class="example-grid home-grid">{cards(["slotted-flange", "rounded-slot", "linkage-branches", "rational-quarter-circle", "stepped-section", "refraction"])}</div>
</section>
<section class="home-section routes" aria-label="Ways to work with Geomera">
  <div><h2>On the canvas</h2><p>Drag a point or edit a driving dimension in the native editor. The source and drawing follow the edit.</p><a href="{site.href("editor/")}">Explore the editor →</a></div>
  <div><h2>In a workflow</h2><p>Export SVG for a document, DXF for drafting, or CAD sketch JSON for an adapter. Use the CLI, Rust library, or local MCP server.</p><a href="{site.href("integrations/")}">See the integrations →</a></div>
  <div><h2>On your machine</h2><p>The published v0.1.0 download includes the editor and CLI for macOS on Apple silicon. The repository includes source build instructions.</p><a href="{site.href("releases/")}">Find your version →</a></div>
</section>'''
    site.page(Page("", "Mermaid for geometry", "Describe a 2D sketch in text. Geomera solves its geometric constraints and draws the result.", "", ""),
              body, wide=True, home=True, script="home.js")


def playground(site, Page, entries):
    options = "".join(f'<option value="{name}">{escape(entry[0])}</option>' for name, entry in entries.items())
    body = f'''
<noscript><style>.playground {{ display: none }}</style><p>The local solver runs in a browser worker. Enable JavaScript to edit a sketch, or browse the
<a href="{site.href("examples/")}">pre-rendered examples</a>.</p></noscript>
<section class="playground" aria-label="Sketch workspace">
  <div class="play-controls">
    <label>Example <select id="play-example">{options}</select></label>
    <label>Solution <select id="play-branch" disabled><option value="0">0 · Preferred</option></select></label>
    <button type="button" class="button primary" id="run-sketch" disabled>Solve</button>
    <button type="button" id="reset-sketch" disabled>Reset</button>
  </div>
  <div class="play-workspace">
    <div><label class="workbench-bar" for="source">Sketch source <span>Ctrl/⌘ + Enter to solve</span></label>
    <div class="play-source"><pre id="source-colors" aria-hidden="true"></pre>
    <textarea id="source" disabled spellcheck="false" autocapitalize="off" autocomplete="off" wrap="off"></textarea></div></div>
    <div class="play-preview"><div class="workbench-bar">Solved drawing</div>
    <div class="drawing"><img id="play-drawing" alt="Solved drawing of the current sketch" hidden>
    <p id="no-drawing">Choose a sketch to solve it on this device.</p></div></div>
  </div>
  <div class="play-result-bar">
    <p id="play-status" class="play-status" role="status">Starting the solver…</p>
    <label hidden>Bracket width (cm) <input id="play-width" type="number" min="0.001" step="0.5" value="6"></label>
  </div>
  <ul id="play-diagnostics" aria-label="Solve diagnostics" hidden></ul>
  <div class="actions">
    <button type="button" id="copy-sketch" data-label="Copy source">Copy source</button>
    <button type="button" id="share-sketch" data-label="Copy share link">Copy share link</button>
    <button type="button" id="download-source">Download .geom</button>
    <button type="button" id="download-drawing" disabled>Download SVG</button>
  </div>
  <p class="meta">Sketches solve on this device. A share link contains the source in its fragment. The worker limits
  source to 64 KiB and each solve to four seconds.</p>
</section>
<p class="play-links"><a href="{site.href("reference/")}">Language reference →</a> ·
<a href="{site.href("examples/")}">Gallery →</a> ·
<a href="{site.href("releases/")}">Published release →</a></p>'''
    site.page(Page("playground/", "Playground", "Edit a development sketch and render it with Geomera’s Rust solver, running locally in your browser.", "", "development"),
              body, wide=True, script="playground.js")
