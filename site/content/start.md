start/
Start
v0.3.0
Your first drawing
Create a dimensioned bracket with a centered bore in about five minutes.

## Choose where to work

[Download Geomera for Apple silicon](https://github.com/hugoferreira/geomera/releases/download/v0.3.0/Geomera-0.3.0-macOS-arm64.zip).
Extract the ZIP and open **Geomera.app**. It starts with a built-in bracket.
Select its source in the left pane and replace it with a complete step below.
The same ZIP includes
`geomera` for the terminal. The source-built CLI is available on machines with
a supported Rust toolchain. [Build from source](#build-the-published-version)

To work entirely in your browser, open the
[development edition of the bracket](/playground/?example=parametric-bracket).
The sections below use [v0.3.0 syntax](/releases/v0.3.0/language/). The
playground follows the [development language guide](/reference/).

## 1. Declare two points

`point A, B` gives the points names. Their four coordinates are free.
Geomera chooses a sample placement so you can see them.

{{sketch start/points}}

## 2. Join them with a line

Draw the segment `AB` between the two point names. Connecting them adds
geometry. Both endpoints still have two coordinates free locally.

{{sketch start/line}}

## 3. Anchor the first point

`A = origin` fixes A at `(0, 0)`. B can still move in two directions.

{{sketch start/anchor}}

## 4. Set direction and length

`angle(X, AB) = 0` makes AB point along the positive horizontal axis. A
horizontal relation alone would also allow the opposite heading.
`AB.length = 60` fixes the position of B. The segment now has zero
estimated local degrees of freedom.

{{sketch start/length}}

## 5. Close a profile

Join four paths using shared endpoint names. Turn from AB to BC by
`-90` degrees to put BC above the base, and give BC a depth of 30 mm.
The two parallel constraints close the rectangle with opposite sides
parallel. Geomera can now find a profile.

{{sketch start/profile}}

## 6. Add a centered bore

Put the center halfway along the diagonal from A to C. A circle inside
the rectangular boundary contributes a hole to the profile.

{{sketch start/hole}}

## 7. Make width drive the part

Declare three named parameters. `depth = width/2` and `bore = width/6`
follow the width. Try `width = 72 mm`. The depth becomes 36 mm, the
diameter becomes 12 mm, and the bore stays centered.

{{sketch start/parameters}}

## 8. Dimension and export

Place a width annotation below the part and a depth annotation to its
right. The circle’s diameter uses an automatic leader.
Download [the complete first bracket](/sources/start/first-bracket.geom)
or paste the source below into a file called `first-bracket.geom`.

{{sketch start/first-bracket}}

Run from the folder containing the bundled CLI and your sketch.

```sh
./geomera solve first-bracket.geom
./geomera export first-bracket.geom --format svg > first-bracket.svg
```

Open the SVG in your browser or embed it in a document.
[Browse reusable sketches](/examples/) · [Learn how constraints work](/learn/)

## Build the published version

Install Rust 1.95 or later and run these commands.

```sh
git clone --branch v0.3.0 https://github.com/hugoferreira/geomera.git
cd geomera
cargo build --locked --bin geomera
./target/debug/geomera solve examples/bracket.geom
```

To build the editor, use `cargo run --locked --features editor --bin geomera-editor`.
For a library-only consumer use a [local dependency with default features disabled](/integrations/#rust).
