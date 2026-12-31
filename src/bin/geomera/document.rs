//! Shared sketch operations and JSON projections for the CLI and MCP.
use clap::ValueEnum;
use geomera::{Diagnostic, DrawingExport, Sketch, SolveReport};
use serde_json::{Value, json};

#[derive(Clone, Copy, ValueEnum, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Format {
    Svg,
    Dxf,
    CadJson,
}

pub(super) fn report_json(report: &SolveReport) -> Value {
    json!({
        "schema_version": 1,
        "ok": report.status.is_feasible(),
        "report": report,
    })
}

pub(super) fn error_json(error: &Diagnostic) -> Value {
    json!({"schema_version": 1, "ok": false, "error": error})
}

pub(super) struct SolvedSketch {
    pub sketch: Sketch,
    pub report: SolveReport,
}

pub(super) struct Artifact<'a> {
    pub drawing: DrawingExport,
    pub hatch_diagnostics: &'a [Diagnostic],
}

impl SolvedSketch {
    pub fn from_source(source: &str) -> Result<Self, Diagnostic> {
        let sketch = geomera::parse(source)?;
        let report = geomera::solve(&sketch);
        Ok(Self { sketch, report })
    }

    pub fn export(&self, format: Format, branch: usize) -> Result<Artifact<'_>, Diagnostic> {
        let Self { sketch, report } = self;
        let geometry = report.branch_geometry(branch).ok_or_else(|| Diagnostic {
            code: if report.status.is_feasible() {
                "branch_unavailable"
            } else {
                "no_feasible_geometry"
            },
            line: None,
            message: if report.status.is_feasible() {
                format!(
                    "branch {branch} is unavailable, choose 0 through {}",
                    report.alternatives.len()
                )
            } else {
                format!("sketch is {}", report.status)
            },
        })?;
        let drawing = match format {
            Format::Svg => geomera::render_svg_with_diagnostics(geometry),
            Format::Dxf => geomera::render_dxf_with_diagnostics(geometry),
            Format::CadJson => DrawingExport {
                data: format!(
                    "{}\n",
                    serde_json::to_string_pretty(&json!({
                        "schema_version": 1,
                        "branch": branch,
                        "sketch": sketch,
                        "geometry": geometry,
                    }))
                    .map_err(|error| Diagnostic {
                        code: "serialization_error",
                        line: None,
                        message: error.to_string(),
                    })?
                ),
                diagnostics: Vec::new(),
            },
        };
        Ok(Artifact {
            drawing,
            hatch_diagnostics: &geometry.hatch_diagnostics,
        })
    }
}
