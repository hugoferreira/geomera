//! Parse, solve, inspect and render a Geomera sketch.
mod arc_geometry;
mod curve_geometry;
mod dimensions;
mod drafting;
mod export;
mod grid;
mod parser;
mod planar;
mod presentation;
mod references;

use planar::Planar;
mod solver;
mod source_map;
mod syntax;
#[cfg(test)]
mod test_support;
mod topology;

use serde::Serialize;
use std::fmt;

pub use curve_geometry::{CurveShape, SolvedCurve};
pub use dimensions::{
    DimensionAnnotation, DimensionArc, DimensionDrawing, DimensionDriver, DimensionId,
    DimensionLayout, DimensionViewport, dimension_drawings, preview_dimension_drawings,
    preview_dimension_layout,
};
pub use drafting::{
    CuttingPlaneDrawing, DraftingAnnotation, cutting_plane_drawings, drafting_segments,
};
pub use export::{
    DrawingExport, dimensions, render_dxf, render_dxf_with_diagnostics, render_svg,
    render_svg_with_diagnostics,
};
pub use grid::{Grid, GridShape, GridSite};
pub use parser::{
    CompletionIndex, CompletionQuery, ConstraintOperandCompletion, ConstraintOperandSite,
    DeclarationCompletion, DeclarationOperandSite, OperandSuggestionKind, PointCompletion,
    PointCompletionContext, PointSuggestionKind, SourceCompletion, complete_point_constraint,
    parse, parse_with_source_map,
};
pub use presentation::{
    isolated_point_mask, point_marker_mask, view_bounds, visible_isolated_point,
};
pub use references::{ReferenceMeasurement, ReferenceUnit};
pub use solver::{PreviewSolver, solve};
pub use source_map::{
    ConstraintInsertion, ConstraintKind, ConstraintSource, DimensionSource, DimensionTarget,
    PointPositionSource, PointPositionTarget, SourceEntity, SourceMap, SourceSpan,
};
pub use syntax::{
    Property as SourceProperty, SourceDeclarationKind, SourceEntityKind, SourceHighlight,
    SourceKeywordHelp, source_entity_names, source_highlights, source_highlights_with_entities,
    source_highlights_with_entity_kinds, source_highlights_with_points, source_keyword_help,
    source_keywords, source_path_names, source_point_names, source_properties,
};
use topology::hatching::HatchAnnotation;
pub use topology::hatching::{HatchRegion, hatch_strokes};

pub const BRACKET: &str = include_str!("../examples/bracket.geom");

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

impl Position {
    fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    fn plus(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    fn scaled(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }

    fn unit(self) -> Self {
        let length = self.norm();
        if length == 0.0 {
            self
        } else {
            Self::new(self.x / length, self.y / length)
        }
    }

    fn minus(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    fn midpoint(self, other: Self) -> Self {
        Self::new((self.x + other.x) / 2.0, (self.y + other.y) / 2.0)
    }

    fn norm(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    fn rotated(self, radians: f64) -> Self {
        let (sin, cos) = radians.sin_cos();
        Self::new(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }

    fn angle_to(self, other: Self) -> f64 {
        self.cross(other).atan2(self.dot(other))
    }

    fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Mm,
    Cm,
    M,
    In,
}

impl Units {
    /// Units accepted in a sketch declaration.
    pub const ALL: [Self; 4] = [Self::Mm, Self::Cm, Self::M, Self::In];

    fn spelling(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
        }
    }

    fn from_source(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.spelling() == text)
    }

    const fn millimetres(self) -> f64 {
        match self {
            Self::Mm => 1.0,
            Self::Cm => 10.0,
            Self::M => 1000.0,
            Self::In => 25.4,
        }
    }
}

impl fmt::Display for Units {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.spelling())
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct RenderOptions {
    pub dimensions: bool,
    pub construction: bool,
}

/// Validated sketch IR. Endpoint and constraint references are resolved during parsing.
#[derive(Debug, Clone, Serialize)]
pub struct Sketch {
    name: String,
    units: Units,
    #[serde(skip_serializing_if = "Option::is_none")]
    grid: Option<Grid>,
    points: Vec<Declaration>,
    lines: Vec<Line>,
    circles: Vec<Declaration>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    arcs: Vec<Arc>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    curves: Vec<curve_geometry::Curve>,
    #[serde(skip)]
    curve_sweeps: usize,
    constraints: Vec<Constraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    references: Vec<references::ReferenceDefinition>,
    render: RenderOptions,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dimension_annotations: Vec<DimensionAnnotation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    drafting_annotations: Vec<DraftingAnnotation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hatch_annotations: Vec<HatchAnnotation>,
}

impl Sketch {
    fn circle_offset(&self, circle: usize) -> usize {
        2 * self.points.len() + 3 * circle
    }

    fn arc_offset(&self, arc: usize) -> usize {
        self.circle_offset(self.circles.len()) + arc
    }

    fn curve_sweep_offset(&self, slot: usize) -> usize {
        self.arc_offset(self.arcs.len()) + slot
    }

    fn parameter_count(&self) -> usize {
        self.curve_sweep_offset(self.curve_sweeps)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn units(&self) -> Units {
        self.units
    }

    /// The grid declared in sketch source, when present.
    pub fn grid(&self) -> Option<Grid> {
        self.grid
    }

    fn active_constraints(&self) -> impl Iterator<Item = &Constraint> {
        self.constraints
            .iter()
            .filter(|constraint| !constraint.disabled)
    }

    fn has_grid_constraints(&self) -> bool {
        self.active_constraints()
            .any(|constraint| matches!(constraint.relation, Relation::Snap(_)))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Declaration {
    name: String,
    construction: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Line {
    declaration: Declaration,
    start: usize,
    end: usize,
    #[serde(skip_serializing_if = "LineStyle::is_default")]
    style: LineStyle,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Arc {
    #[serde(skip_serializing)]
    source_line: usize,
    declaration: Declaration,
    start: usize,
    end: usize,
    center: usize,
    #[serde(skip_serializing_if = "LineStyle::is_default")]
    style: LineStyle,
}

/// Stroke styling for a line or arc, independent of its construction status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    #[default]
    Default,
    Dashed,
}

impl LineStyle {
    fn is_default(&self) -> bool {
        *self == Self::Default
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Constraint {
    line: usize,
    soft: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    disabled: bool,
    #[serde(flatten)]
    relation: Relation,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
enum Relation {
    Fix(usize, Position),
    Horizontal(usize),
    Vertical(usize),
    Parallel(usize, usize),
    Perpendicular(usize, usize),
    Length(usize, f64),
    Midpoint(usize, usize, usize),
    Center(usize, usize),
    Diameter(usize, f64),
    MinLength(usize, f64),
    Snap(Vec<planar::PointRef>),
    Planar(Planar),
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "line {line}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SolveStatus {
    Solved,
    Underdetermined,
    Inconsistent,
    Unresolved,
}

impl SolveStatus {
    pub fn is_feasible(self) -> bool {
        matches!(self, Self::Solved | Self::Underdetermined)
    }
}

impl fmt::Display for SolveStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Solved => "solved",
            Self::Underdetermined => "underdetermined",
            Self::Inconsistent => "inconsistent",
            Self::Unresolved => "unresolved",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SolvedPoint {
    pub name: String,
    pub position: Position,
    pub construction: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SolvedLine {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub construction: bool,
    #[serde(skip_serializing_if = "LineStyle::is_default")]
    pub style: LineStyle,
}

#[derive(Debug, Clone, Serialize)]
pub struct SolvedCircle {
    pub name: String,
    pub center: Position,
    pub radius: f64,
    pub construction: bool,
}

/// A circular arc over three named points, with sweep in radians in the y-up plane.
#[derive(Debug, Clone, Serialize)]
pub struct SolvedArc {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub center: usize,
    pub radius: f64,
    pub sweep: f64,
    pub construction: bool,
    #[serde(skip_serializing_if = "LineStyle::is_default")]
    pub style: LineStyle,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Boundary {
    Lines {
        points: Vec<usize>,
        lines: Vec<usize>,
    },
    Circle {
        circle: usize,
    },
    Curve {
        curve: usize,
    },
    Path {
        edges: Vec<PathEdge>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PathEdge {
    Line { line: usize, reversed: bool },
    Arc { arc: usize, reversed: bool },
    Curve { curve: usize, reversed: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub boundary: Boundary,
    pub holes: Vec<Boundary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Geometry {
    pub name: String,
    pub units: Units,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    pub points: Vec<SolvedPoint>,
    pub lines: Vec<SolvedLine>,
    pub circles: Vec<SolvedCircle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<SolvedArc>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<SolvedCurve>,
    pub profiles: Vec<Profile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reference_measurements: Vec<ReferenceMeasurement>,
    /// Maps point indices to profile vertices. An empty map means identity.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_vertices: Vec<usize>,
    pub render: RenderOptions,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dimension_annotations: Vec<DimensionAnnotation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drafting_annotations: Vec<DraftingAnnotation>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hatch_regions: Vec<HatchRegion>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hatch_diagnostics: Vec<Diagnostic>,
}

impl Geometry {
    fn profile_vertex(&self, point: usize) -> usize {
        self.point_vertices.get(point).copied().unwrap_or(point)
    }
}

/// A feasible candidate selected by the solver, with other sampled branches when available.
#[derive(Debug, Clone, Serialize)]
pub struct SolveReport {
    pub status: SolveStatus,
    pub degrees_of_freedom: Option<usize>,
    pub max_residual: Option<f64>,
    pub diagnostics: Vec<Diagnostic>,
    pub geometry: Option<Geometry>,
    pub alternatives: Vec<Geometry>,
}

impl SolveReport {
    /// Look up the selected geometry at branch zero or a numbered alternative.
    pub fn branch_geometry(&self, branch: usize) -> Option<&Geometry> {
        match branch {
            0 => self.geometry.as_ref(),
            n => self.alternatives.get(n - 1),
        }
    }

    /// Solve diagnostics with hatch diagnostics from the requested branch.
    pub fn diagnostics_for_branch(&self, branch: usize) -> impl Iterator<Item = &Diagnostic> {
        let alternative = if branch == 0 {
            None
        } else {
            self.branch_geometry(branch)
        };
        self.diagnostics
            .iter()
            .filter(move |diagnostic| {
                alternative.is_none() || !topology::hatching::is_hatch_diagnostic(diagnostic)
            })
            .chain(
                alternative
                    .into_iter()
                    .flat_map(|geometry| &geometry.hatch_diagnostics),
            )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    pub min: Position,
    pub max: Position,
}

fn diagnostic(code: &'static str, line: Option<usize>, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        code,
        line,
        message: message.into(),
    }
}
