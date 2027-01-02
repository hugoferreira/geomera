#!/usr/bin/env python3
"""Build a static Geomera site from the repository root."""
import argparse
from difflib import SequenceMatcher
from dataclasses import dataclass
from html import escape
from html.parser import HTMLParser
import json
from pathlib import Path, PurePosixPath
import posixpath
import re
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import unquote, urlsplit

from markdown_it import MarkdownIt

from drawings import Exporter, figure_html
from pages import gallery, homepage, playground
from reference import reference_cards
from media import build_media, editor_media

ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / "site"
REPO = "https://github.com/hugoferreira/geomera"
PUBLISHED = "v0.1.0"


@dataclass(frozen=True)
class Page:
    route: str
    title: str
    description: str
    group: str
    edition: str = "development"


NAV = [
    ("Start", "start/"),
    ("Learn", "learn/"),
    ("Examples", "examples/"),
    ("Reference", "reference/"),
    ("Editor", "editor/"),
    ("Integrate", "integrations/"),
]
DOCS = {
    "docs/language.md": ("reference/", "Sketch language", "Canonical syntax, operands and rendering directives.", "Reference"),
    "docs/language-grammar.md": ("reference/grammar/", "Formal grammar", "The sketch language in EBNF.", "Reference"),
    "docs/vocabulary.md": ("reference/vocabulary/", "Vocabulary", "The terms used throughout Geomera.", "Reference"),
    "docs/language-migration.md": ("reference/migration/", "Migrate sketch syntax", "Update older measurement syntax and adopt constant expressions.", "Reference"),
    "docs/solver.md": ("internals/solver/", "Solver and topology", "Search, feasibility, diagnostics and profile detection.", "Internals"),
    "docs/roadmap.md": ("internals/roadmap/", "Roadmap", "Implemented, proposed and deferred work.", "Internals"),
    "docs/language-design/values/README.md": ("internals/language-design/", "Language design review", "The model and alternatives for constant expressions and point initializers.", "Internals"),
    "docs/language-design/values/sketches.md": ("internals/language-design/sketches/", "Complete sketch comparison", "The plate and gallery sketches used to compare language designs.", "Internals"),
    "docs/language-design/values/verification.md": ("internals/language-design/verification/", "Language verification", "Gallery equivalence, editor checks, and front-end timings.", "Internals"),
    "docs/editor-performance.md": ("internals/performance/", "Editor performance", "Workloads and measurements for the desktop editor.", "Internals"),
    "docs/adr/README.md": ("internals/decisions/", "Architecture decisions", "Design decisions from the project repository.", "Internals"),
    "docs/usage.md": ("integrations/usage/", "Usage reference", "Canonical CLI, desktop, MCP and Rust usage.", "Integrate"),
}
for adr in sorted((ROOT / "docs/adr").glob("[0-9]*.md")):
    DOCS[adr.relative_to(ROOT).as_posix()] = (
        f"internals/decisions/{adr.stem}/", adr.read_text().splitlines()[0][2:],
        "Architecture decision record.", "Internals",
    )

READING_ORDER = [
    ("Releases and downloads", "releases/"), ("First drawing", "start/"), ("Lessons", "learn/"),
    ("Troubleshooting", "learn/troubleshooting/"), ("Native editor", "editor/"),
    ("Automation guides", "integrations/"), ("How Geomera works", "internals/"),
]
GROUPS = {
    "Start": [("First drawing", "start/"), ("Releases and downloads", "releases/")],
    "Learn": [("Lessons", "learn/"), ("Troubleshooting", "learn/troubleshooting/")],
    "Reference": [("Sketch language", "reference/"), ("Formal grammar", "reference/grammar/"),
                  ("Properties", "reference/properties/"), ("Constraints", "reference/constraints/"),
                  ("Cheat sheet", "reference/cheat-sheet/"), ("Vocabulary", "reference/vocabulary/"),
                  ("Migration", "reference/migration/"),
                  ("v0.1.0 language", "releases/v0.1.0/language/")],
    "Integrate": [("Automation guides", "integrations/"), ("Usage reference", "integrations/usage/")],
    "Internals": [("How Geomera works", "internals/"), ("Solver and topology", "internals/solver/"),
                  ("Editor performance", "internals/performance/"), ("Language design", "internals/language-design/"),
                  ("Decisions", "internals/decisions/"),
                  ("Roadmap", "internals/roadmap/")],
}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def slug(title):
    return re.sub(r"\s", "-", re.sub(r"[^\w\s-]", "", title.lower()))


def text_content(tokens):
    return "".join(token.content for token in tokens if token.type in {"text", "code_inline", "softbreak"})


class Site:
    def __init__(self, path, base, native, release, wasm):
        self.path = path
        self.base = base
        self.native = Exporter(native)
        self.release = Exporter(release)
        self.wasm = wasm
        self.revision = git("rev-parse", "--short", "HEAD")
        self.markdown = MarkdownIt("commonmark", {"html": False}).enable("table")
        self.markdown.renderer.rules["fence"] = self.fence
        self.search = []

    def href(self, route=""):
        return self.base + route

    def write(self, route, contents):
        path = self.path / route
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(contents, bytes):
            path.write_bytes(contents)
        else:
            path.write_text(contents, encoding="utf-8")

    def copy(self, source, route):
        self.write(route, source.read_bytes())

    def code(self, source, language="", marked=()):
        code = escape(source.rstrip("\n"))
        if language in {"geom", "geomera"}:
            code = self.highlight(source.rstrip("\n"), marked)
        name = "Geomera" if language in {"geom", "geomera"} else (language or "Text")
        return (f'<div class="codebox"><div class="codebar"><span>{escape(name)}</span>'
                '<button type="button" class="copy" hidden>Copy</button></div>'
                f'<pre tabindex="0"><code>{code}</code></pre></div>')

    def highlight(self, source, marked=()):
        keywords = r"sketch|units|grid|param|reference|point|line|circle|arc|ellipse|parabola|hyperbola|spline|construction|constrain|render|dimension|dimensions|hatch|prefer|disabled|horizontal|vertical|parallel|perpendicular|tangent|symmetric|on|snap|around|from|to|about|through|at|centerline|centermark|fixed|rigid|smooth|continue|along|refract|length|radius|diameter|clockwise|anticlockwise"
        pattern = re.compile(rf"(?P<comment>\#.*)|(?P<number>(?<!\w)(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)|(?P<property>\.[a-z][a-z0-9]*)|(?P<keyword>\b(?:{keywords})\b)|(?P<builtin>\b(?:origin|X|Y|x_axis|y_axis|mm|cm|deg)\b)")
        result = []
        for number, line in enumerate(source.split("\n"), 1):
            start = 0
            pieces = []
            for match in pattern.finditer(line):
                pieces.append(escape(line[start:match.start()]))
                pieces.append(f'<span class="tok-{match.lastgroup}">{escape(match[0])}</span>')
                start = match.end()
            pieces.append(escape(line[start:]))
            rendered = "".join(pieces)
            result.append(f'<span class="changed">{rendered}</span>' if number in marked else rendered)
        return "\n".join(result)

    def fence(self, tokens, index, _options, _env):
        token = tokens[index]
        return self.code(token.content, token.info.split(" ")[0])

    def resolve(self, href, source, edition):
        parts = urlsplit(href)
        if parts.scheme or href.startswith(("#", "//")):
            return href
        if href.startswith("/"):
            return self.href(href.lstrip("/"))
        target = posixpath.normpath(posixpath.join(posixpath.dirname(source), unquote(parts.path)))
        fragment = f"#{parts.fragment}" if parts.fragment else ""
        if edition == "development":
            if target in DOCS:
                return self.href(DOCS[target][0]) + fragment
            if target in {"examples", "examples/README.md"}:
                return self.href("examples/") + fragment
            if target.startswith("examples/") and target.endswith(".geom"):
                return self.href(f"examples/{PurePosixPath(target).stem}/") + fragment
            if target.startswith("examples/previews/"):
                return self.href("drawings/" + PurePosixPath(target).name) + fragment
            if target == "docs/releases/v0.2.0.md":
                return self.href("releases/") + fragment
        else:
            if target == "docs/language.md":
                return self.href(f"releases/{edition}/language/") + fragment
            if target == "docs/usage.md":
                return self.href(f"releases/{edition}/usage/") + fragment
        ref = "main" if edition == "development" else edition
        return f"{REPO}/blob/{ref}/{target}{fragment}"

    def article(self, page, source, markdown):
        tokens = self.markdown.parse(markdown)
        toc = []
        seen = {}
        for index, token in enumerate(tokens):
            if token.type == "heading_open":
                title = text_content(tokens[index + 1].children)
                ident = slug(title)
                count = seen.get(ident, 0)
                seen[ident] = count + 1
                token.attrSet("id", f"{ident}-{count}" if count else ident)
                if token.tag in {"h2", "h3"}:
                    toc.append((token.tag, token.attrGet("id"), title))
            for child in token.children or ():
                attr = {"link_open": "href", "image": "src"}.get(child.type)
                if attr:
                    url = self.resolve(child.attrGet(attr), source, page.edition)
                    child.attrSet(attr, url)
                    if attr == "href" and url.startswith(self.href("sources/")) and url.endswith(".geom"):
                        child.attrSet("download", "")
        if tokens and tokens[0].tag == "h1":
            tokens = tokens[3:]
        rendered = self.markdown.renderer.render(tokens, self.markdown.options, {})
        return self.page(page, self.enrich(page, rendered), toc=toc)

    def enrich(self, page, html):
        previous = []

        def sketch(match):
            nonlocal previous
            name = match[1]
            source = (SITE / "sketches" / f"{name}.geom").read_text()
            exporter = self.native if page.edition == "development" else self.release
            figure = exporter.figure(source, name)
            drawing = f"drawings/{name}.svg"
            self.write(drawing, figure.svg)
            self.write(f"sources/{name}.geom", source)
            lines = source.splitlines()
            marks = [line + 1 for change, _, _, start, end in SequenceMatcher(None, previous, lines).get_opcodes()
                     if change in {"insert", "replace"} for line in range(start, end)] if previous and page.route == "start/" else []
            previous = lines
            degrees = figure.freedom
            label = f"{figure.status.capitalize()} · {degrees} local {'degree' if degrees == 1 else 'degrees'} of freedom"
            alt = f"Solved drawing for {name.split('/')[-1].replace('-', ' ')}. {figure.description}"
            return (f'<div class="lesson-pair">{self.code(source, "geom", marks)}'
                    + figure_html(self.href(drawing), alt, label) + "</div>")

        def compare(match):
            drawings = []
            for name in match.groups():
                source = (SITE / "sketches" / f"{name}.geom").read_text()
                fig = self.native.figure(source, name)
                self.write(f"drawings/{name}.svg", fig.svg)
                self.write(f"sources/{name}.geom", source)
                label = name.split("/")[-1].replace("-", " ").capitalize()
                drawings.append(figure_html(self.href(f"drawings/{name}.svg"), label + ". " + fig.description, label)
                                + self.code(source, "geom"))
            return '<div class="comparison">' + "".join(f"<div>{drawing}</div>" for drawing in drawings) + "</div>"

        def failure(match):
            name, expected = match.groups()
            source = (SITE / "sketches" / f"{name}.geom").read_text()
            report = self.native.report(source, name)["report"]
            if report["status"] != expected:
                raise ValueError(f"{name}: expected {expected}, got {report['status']}")
            diagnostics = [f"Line {item['line']}: {item['message']}" for item in report["diagnostics"]]
            return self.code(source, "geom") + '<p class="diagnostic"><strong>' + escape(expected) + "</strong> " + escape(" · ".join(diagnostics)) + "</p>"

        def views(match):
            return '<div class="comparison">' + "".join(
                figure_html(self.href(f"drawings/{name}.svg"), label, label)
                for name, label in zip(match.groups(), ("Preferred upper branch", "Preferred lower branch"))
            ) + "</div>"

        for tag, parts, render in (("sketch", 1, sketch), ("compare", 2, compare), ("failure", 2, failure), ("views", 2, views)):
            pattern = r"<p>\{\{" + tag + " ([a-z0-9/-]+)" + (" ([a-z0-9/-]+)" if parts == 2 else "") + r"\}\}</p>"
            html = re.sub(pattern, render, html)
        if page.route == "editor/":
            html = editor_media(self, html)
        if page.route == "integrations/":
            usage = (ROOT / "docs/usage.md").read_text()
            for tag, kind in (("rust-example", "rust"), ("mcp-config", "json")):
                snippet = re.search(rf"```{kind}\n(.*?)\n```", usage, re.S)[1]
                html = html.replace(f"<p>{{{{{tag}}}}}</p>", self.code(snippet, kind))
        if page.route == "internals/":
            steps = ("Sketch source", "Parsing and validation", "Typed IR", "Constraint graph",
                     "Numerical solving", "Geometry and topology", "Drawing and export")
            diagram = '<ol class="pipeline" aria-label="Processing stages">' + "".join(
                f"<li>{step}</li>" for step in steps) + "</ol>"
            html = html.replace("<p>{{pipeline}}</p>", diagram)
        return html

    def version(self, page):
        if not page.edition:
            return ""
        if page.edition == "development":
            return ('<div class="edition"><strong>Development</strong>'
                    f' <code>{escape(self.revision)}</code><a href="{self.href("releases/")}">Versions and downloads →</a></div>')
        return (f'<div class="edition"><strong>Release {escape(page.edition)}</strong>'
                f'<a href="{self.href("releases/")}">Versions and downloads →</a></div>')

    def reading_links(self, route):
        ordered = [path for _, path in READING_ORDER]
        if route not in ordered:
            return ""
        index = ordered.index(route)
        links = []
        for offset, label in ((-1, "Previous"), (1, "Next")):
            if 0 <= index + offset < len(ordered):
                title, path = READING_ORDER[index + offset]
                links.append(f'<a href="{self.href(path)}"><span>{label}</span>{escape(title)}</a>')
        return '<nav class="reading-links" aria-label="Continue reading">' + "".join(links) + "</nav>"

    def page(self, page, body, *, toc=(), wide=False, home=False, script=""):
        def nav_link(label, route):
            current = ' aria-current="page"' if page.route == route else ""
            return f'<a href="{self.href(route)}"{current}>{escape(label)}</a>'

        navigation = "".join(nav_link(*item) for item in NAV)
        side_links = GROUPS.get(page.group, [])
        sidebar = (f'<nav class="docnav" aria-label="{escape(page.group)} pages">'
                   + "".join(nav_link(*item) for item in side_links) + "</nav>") if side_links else ""
        contents = "".join(f'<li class="{tag}"><a href="#{ident}">{escape(label)}</a></li>'
                           for tag, ident, label in toc)
        outline = ('<nav class="outline" aria-label="On this page"><details open>'
                   '<summary>On this page</summary><ul>' + contents + "</ul></details></nav>") if contents else ""
        heading = "" if home else (f'{self.version(page)}<h1>{escape(page.title)}</h1>'
                                   f'<p class="lede">{escape(page.description)}</p>')
        if not wide:
            layout = "doc-layout cheat-sheet" if page.route == "reference/cheat-sheet/" else "doc-layout"
            body = (f'<div class="{layout}">' + sidebar + outline
                    + f'<article class="prose">{heading}{body}{self.reading_links(page.route)}</article></div>')
        elif not home:
            body = f'<div class="page-heading">{heading}</div>{body}'
        current_url = f"https://hugoferreira.github.io{self.href(page.route)}"
        title = "Geomera · Mermaid for geometry" if home else f"{page.title} · Geomera"
        html = f"""<!doctype html>
<html lang="en" data-base="{self.base}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="description" content="{escape(page.description)}">
<meta name="color-scheme" content="light dark">
<title>{escape(title)}</title>
<link rel="canonical" href="{current_url}">
<link rel="icon" href="{self.href('assets/geomera.png')}">
<script src="{self.href('assets/theme.js')}"></script>
<link rel="stylesheet" href="{self.href('assets/site.css')}">
<script type="module" src="{self.href('assets/site.js')}"></script>
{f'<script type="module" src="{self.href("assets/" + script)}"></script>' if script else ''}
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="site-header"><div class="header-inner">
<a class="brand" href="{self.href()}"><img alt="" src="{self.href('assets/geomera.png')}" width="34" height="34">Geomera</a>
<nav class="global-nav" aria-label="Main">{navigation}</nav>
<div class="header-tools"><a href="{self.href('search/')}" class="search-trigger" data-search>Search <kbd aria-hidden="true">/</kbd></a>
<button class="theme" type="button" hidden aria-label="Switch color theme">◐</button></div>
</div></header>
<main id="main" class="site-width{' wide' if wide else ''}">{body}</main>
<footer class="site-footer"><div class="site-width footer-inner">
<div><a class="brand" href="{self.href()}">Geomera</a><p>Text-defined geometry for drawings, documents, and code.</p></div>
<nav aria-label="Project"><a href="{self.href('internals/')}">Internals</a>
<a href="{self.href('releases/')}">Releases</a><a href="{REPO}">GitHub ↗</a>
<a href="{REPO}/issues">Issues ↗</a><a href="{REPO}/blob/main/LICENSE">Apache-2.0 ↗</a></nav>
</div></footer>
<dialog id="search-dialog" aria-labelledby="dialog-title">
<form method="dialog" class="dialog-head"><h2 id="dialog-title">Search Geomera</h2><button aria-label="Close search">Close</button></form>
<div data-search-ui></div></dialog>
</body></html>"""
        output = "404.html" if page.route == "404.html" else page.route + "index.html"
        self.write(output, html)
        if page.route not in {"404.html", "search/"}:
            parser = SearchText(page)
            parser.feed(html)
            self.search.extend(parser.entries())
        return html

    def build(self):
        for file in sorted((SITE / "static").iterdir()):
            if file.is_file():
                self.copy(file, "assets/" + file.name)
        self.copy(self.wasm, "assets/geomera_web.wasm")
        build_media(self, ROOT)
        for source, spec in DOCS.items():
            self.article(Page(*spec), source, (ROOT / source).read_text())
        for route, name in (("language", "Sketch language"), ("usage", "Using Geomera")):
            source = f"docs/{route}.md"
            self.article(Page(f"releases/{PUBLISHED}/{route}/", name, "Documentation for the published release.", "Start", PUBLISHED),
                         source, git("show", f"{PUBLISHED}:{source}"))
        for file in sorted((SITE / "content").glob("*.md")):
            route, group, edition, title, description, markdown = file.read_text().split("\n", 5)
            self.article(Page(route, title, description, group, edition), file.relative_to(ROOT).as_posix(), markdown)
        self.special_pages()
        self.page(Page("search/", "Search", "Find a construct, tutorial, example or diagnostic.", "", ""),
                  '<div data-search-ui></div><noscript><p>Search uses JavaScript. Browse the <a href="'
                  + self.href("reference/") + '">language reference</a> or the '
                  f'<a href="{self.href("examples/")}">example gallery</a>.</p></noscript>', wide=True)
        self.page(Page("404.html", "Page not found", "The address may have changed.", "", ""),
                  f'<p><a href="{self.href()}">Go to the homepage</a> · '
                  f'<a href="{self.href("search/")}">Search Geomera</a></p>', wide=True)
        self.write("assets/search.json", json.dumps(self.search, ensure_ascii=False, separators=(",", ":")))
        self.write(".nojekyll", "")

    def special_pages(self):
        entries, cards = gallery(self, ROOT, Page)
        homepage(self, Page, entries, cards)
        reference_cards(self, ROOT, Page, entries)
        playground(self, Page, entries)


class SearchText(HTMLParser):
    def __init__(self, page):
        super().__init__(convert_charrefs=True)
        self.page = page
        self.in_main = False
        self.sidebar = False
        self.heading = False
        self.sections = [["", [], []]]

    def handle_starttag(self, tag, attrs):
        if tag == "main":
            self.in_main = True
        if tag == "nav":
            self.sidebar = True
        if self.in_main and tag in {"h2", "h3", "h4"} and (ident := dict(attrs).get("id")):
            self.sections.append([ident, [], []])
            self.heading = True

    def handle_endtag(self, tag):
        if tag == "main":
            self.in_main = False
        if tag == "nav":
            self.sidebar = False
        if tag in {"h2", "h3", "h4"}:
            self.heading = False

    def handle_data(self, data):
        if self.in_main and not self.sidebar and data.strip():
            self.sections[-1][1 if self.heading else 2].append(data)

    def entries(self):
        for fragment, label, content in self.sections:
            body = " ".join(" ".join(content).split())
            url = self.page.route + (f"#{fragment}" if fragment else "")
            name = " ".join("".join(label).split())
            edition = self.page.edition
            if edition == "development":
                edition = "Development"
            yield [url, self.page.title, name, edition, body]


class LocalLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = set()
        self.links = []
        self.duplicates = []

    def handle_starttag(self, _tag, attrs):
        for key, value in attrs:
            if key == "id":
                if value in self.ids:
                    self.duplicates.append(value)
                self.ids.add(value)
            if value and key in {"href", "src", "poster"}:
                self.links.append(value)


def validate(path, base):
    pages = {}
    for file in sorted(path.rglob("*.html")):
        parser = LocalLinks()
        parser.feed(file.read_text())
        pages[file] = parser
    errors = []
    for file, page in pages.items():
        errors.extend(f"{file.relative_to(path)}: duplicate ID {ident}" for ident in page.duplicates)
        for link in page.links:
            parts = urlsplit(link)
            if parts.scheme or parts.netloc:
                continue
            if parts.path and not parts.path.startswith(base):
                errors.append(f"{file.relative_to(path)}: link outside {base}: {link}")
                continue
            target = path / unquote(parts.path[len(base):]) if parts.path else file
            if target.is_dir():
                target /= "index.html"
            if not target.is_file() or (parts.fragment and target in pages and unquote(parts.fragment) not in pages[target].ids):
                errors.append(f"{file.relative_to(path)}: broken link {link}")
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked local links and anchors on {len(pages)} pages")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target/pages/geomera")
    parser.add_argument("--base", default="/geomera/")
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug/geomera")
    parser.add_argument("--release-cli", required=True, type=Path)
    parser.add_argument("--wasm", type=Path, default=ROOT / "target/wasm32-unknown-unknown/release/geomera_web.wasm")
    args = parser.parse_args()
    args.out = args.out.resolve()
    if not re.fullmatch(r"/(?:[A-Za-z0-9_-]+/)*", args.base):
        parser.error("--base must start and end with /")
    marker = ".geomera-site"
    if args.out.exists() and not (args.out / marker).is_file():
        parser.error("--out must be a new directory or a previous Geomera site build")
    release = args.release_cli.resolve()
    version = subprocess.check_output([release, "--version"], text=True).strip()
    if version != f"geomera {PUBLISHED.removeprefix('v')}":
        parser.error(f"--release-cli must be Geomera {PUBLISHED}: received {version}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".geomera-site-", dir=args.out.parent) as temp:
        stage = Path(temp) / "build"
        previous = Path(temp) / "previous"
        site = Site(stage, args.base, args.cli.resolve(), release, args.wasm)
        site.build()
        validate(stage, args.base)
        site.write(marker, "")
        if args.out.exists():
            args.out.rename(previous)
        try:
            stage.rename(args.out)
        except OSError:
            if previous.exists():
                previous.rename(args.out)
            raise


if __name__ == "__main__":
    main()
