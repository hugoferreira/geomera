mod mcp;

use clap::{Parser, Subcommand, ValueEnum};
use geomera::{Diagnostic, DrawingExport, Sketch, SolveReport};
use serde_json::{Value, json};
use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    version,
    about = "Solve and export text-defined geometric sketches",
    arg_required_else_help = true,
    after_help = "Examples:\n  geomera solve examples/bracket.geom --json\n  geomera export examples/bracket.geom --format svg > bracket.svg\n\nExit statuses: 0 success, 1 I/O or serialization error, 2 usage error, 3 invalid sketch, 4 no feasible geometry."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report the solve status, degrees of freedom and diagnostics
    Solve {
        /// Source file or '-' for piped stdin
        input: String,
        /// Emit versioned JSON including geometry and sampled alternatives
        #[arg(long)]
        json: bool,
    },
    /// Write solved geometry to stdout
    Export {
        /// Source file or '-' for piped stdin
        input: String,
        /// Output representation
        #[arg(long, value_enum, default_value_t = Format::Svg)]
        format: Format,
        /// Select a sampled solution branch, starting at zero
        #[arg(long, default_value_t = 0)]
        branch: usize,
    },
    /// Serve sketch tools over MCP stdio
    Mcp,
}

#[derive(Clone, Copy, ValueEnum, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum Format {
    Svg,
    Dxf,
    CadJson,
}

fn source(input: &str) -> io::Result<String> {
    const READ_LIMIT: u64 = 64 * 1024 + 1;
    let mut output = String::new();
    if input == "-" {
        if io::stdin().is_terminal() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "pipe sketch source into stdin",
            ));
        }
        io::stdin().take(READ_LIMIT).read_to_string(&mut output)?;
    } else {
        std::fs::File::open(input)?
            .take(READ_LIMIT)
            .read_to_string(&mut output)?;
    }
    Ok(output)
}

fn report_json(report: &SolveReport) -> Value {
    json!({
        "schema_version": 1,
        "ok": report.status.is_feasible(),
        "report": report,
    })
}

fn error_json(error: &Diagnostic) -> Value {
    json!({"schema_version": 1, "ok": false, "error": error})
}

fn artifact(
    sketch: &Sketch,
    report: &SolveReport,
    format: Format,
    branch: usize,
) -> Result<DrawingExport, Diagnostic> {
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
    Ok(match format {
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
    })
}

fn execute(command: Command, mut stdout: impl Write, mut stderr: impl Write) -> io::Result<u8> {
    let (input, structured) = match &command {
        Command::Solve { input, json } => (input, *json),
        Command::Export { input, .. } => (input, false),
        Command::Mcp => return mcp::serve(io::stdin().lock(), stdout).map(|()| 0),
    };
    let text = match source(input) {
        Ok(text) => text,
        Err(error) => {
            let error = Diagnostic {
                code: "input_error",
                line: None,
                message: format!("{input}: {error}"),
            };
            if structured {
                writeln!(stdout, "{}", error_json(&error))?;
            } else {
                writeln!(stderr, "{error}")?;
            }
            return Ok(1);
        }
    };
    let sketch = match geomera::parse(&text) {
        Ok(sketch) => sketch,
        Err(error) => {
            if structured {
                writeln!(stdout, "{}", error_json(&error))?;
            } else {
                writeln!(stderr, "{input}: {error}")?;
            }
            return Ok(3);
        }
    };
    let report = geomera::solve(&sketch);
    let status = if report.status.is_feasible() { 0 } else { 4 };
    match command {
        Command::Solve { json: true, .. } => writeln!(stdout, "{}", report_json(&report))?,
        Command::Solve { json: false, .. } => {
            let summary = match report.degrees_of_freedom {
                Some(degrees) => format!(
                    "{} · {} · {degrees} degrees of freedom · {} sampled branches",
                    sketch.name(),
                    report.status,
                    1 + report.alternatives.len()
                ),
                None => format!("{} · {}", sketch.name(), report.status),
            };
            if status == 0 {
                writeln!(stdout, "{summary}")?;
            } else {
                writeln!(stderr, "{summary}")?;
            }
            write_diagnostics(&mut stderr, input, &report, 0)?;
        }
        Command::Export { format, branch, .. } => {
            match artifact(&sketch, &report, format, branch) {
                Ok(output) => {
                    stdout.write_all(output.data.as_bytes())?;
                    write_diagnostics(&mut stderr, input, &report, branch)?;
                    for diagnostic in output.diagnostics {
                        writeln!(stderr, "{input}: {diagnostic}")?;
                    }
                }
                Err(error) => {
                    writeln!(stderr, "{input}: {error}")?;
                    write_diagnostics(&mut stderr, input, &report, branch)?;
                    return Ok(if error.code == "serialization_error" {
                        1
                    } else {
                        4
                    });
                }
            }
        }
        Command::Mcp => unreachable!(),
    }
    Ok(status)
}

fn write_diagnostics(
    stderr: &mut impl Write,
    input: &str,
    report: &SolveReport,
    branch: usize,
) -> io::Result<()> {
    for diagnostic in report
        .diagnostics_for_branch(branch)
        .filter(|item| item.code != "branch_selection")
    {
        writeln!(stderr, "{input}: {diagnostic}")?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute(
        Cli::parse().command,
        io::stdout().lock(),
        io::stderr().lock(),
    ) {
        Ok(status) => ExitCode::from(status),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("geomera: {error}");
            ExitCode::FAILURE
        }
    }
}
