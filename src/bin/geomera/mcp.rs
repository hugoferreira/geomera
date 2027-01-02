use super::document::{Format, SolvedSketch, error_json, report_json};
use clap::ValueEnum;
use serde::Deserialize;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::io::{self, BufRead, Read, Write};

const MAX_MESSAGE: usize = 512 * 1024;
const PROTOCOL: &str = "2025-11-25";

pub fn serve(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut session = Session::New;
    loop {
        let mut message = Vec::new();
        // Bound memory even if the client sends a frame without a newline.
        if input
            .by_ref()
            .take(MAX_MESSAGE as u64 + 1)
            .read_until(b'\n', &mut message)?
            == 0
        {
            return Ok(());
        }
        let response = if message.len() > MAX_MESSAGE {
            if message.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            Some(error(Value::Null, -32700, "Message exceeds 512 KiB"))
        } else {
            match serde_json::from_slice::<Value>(&message) {
                Ok(request) => session.handle(request),
                Err(_) => Some(error(Value::Null, -32700, "Parse error")),
            }
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

enum Method {
    Initialize,
    Initialized,
    Ping,
    ListTools,
    CallTool,
    Unknown,
}

impl From<&str> for Method {
    fn from(name: &str) -> Self {
        match name {
            "initialize" => Self::Initialize,
            "notifications/initialized" => Self::Initialized,
            "ping" => Self::Ping,
            "tools/list" => Self::ListTools,
            "tools/call" => Self::CallTool,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Tool {
    #[value(name = "solve_sketch")]
    SolveSketch,
    #[value(name = "export_sketch")]
    ExportSketch,
}

impl Tool {
    fn describe(self) -> Value {
        let mut properties = json!({
            "source": {
                "type": "string",
                "description": "Complete Geomera sketch source. Constant expressions can supply numeric fields, and point declarations can include a hard placement."
            }
        });
        let mut required = vec!["source"];
        let description = match self {
            Self::SolveSketch => {
                "Solve Geomera source and return degrees of freedom, diagnostics and geometry."
            }
            Self::ExportSketch => {
                properties["format"] =
                    json!({ "type": "string", "enum": Format::value_variants() });
                properties["branch"] = json!({ "type": "integer", "minimum": 0, "default": 0 });
                required.push("format");
                "Solve Geomera source and return an SVG, DXF or CAD sketch JSON artifact as text."
            }
        };
        json!({
            "name": self.to_possible_value().expect("discoverable tool").get_name(),
            "description": description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        })
    }
}

enum Session {
    New,
    Initializing,
    Ready,
}

impl Session {
    fn handle(&mut self, request: Value) -> Option<Value> {
        let id = request.get("id");
        let method = request["method"].as_str();
        if request["jsonrpc"] != "2.0"
            || method.is_none()
            || id.is_some_and(|id| !id.is_string() && !id.is_i64() && !id.is_u64())
        {
            return Some(error(Value::Null, -32600, "Invalid Request"));
        }
        let method = Method::from(method.unwrap_or_default());
        let params = &request["params"];
        match (method, id) {
            (Method::Initialized, None) if matches!(self, Self::Initializing) => {
                *self = Self::Ready;
                None
            }
            (_, None) => None,
            (Method::Ping, Some(id)) => Some(result(id, json!({}))),
            (Method::Initialize, Some(id)) if matches!(self, Self::New) => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(error(id.clone(), -32602, "Expected protocolVersion"));
                };
                if !params["capabilities"].is_object()
                    || !params["clientInfo"]["name"].is_string()
                    || !params["clientInfo"]["version"].is_string()
                {
                    return Some(error(
                        id.clone(),
                        -32602,
                        "Expected clientInfo and capabilities",
                    ));
                }
                let version = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" => version,
                    _ => PROTOCOL,
                };
                *self = Self::Initializing;
                Some(result(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": {"tools": {"listChanged": false}},
                        "serverInfo": {"name": "geomera", "version": env!("CARGO_PKG_VERSION")},
                    }),
                ))
            }
            (_, Some(id)) if !matches!(self, Self::Ready) => {
                Some(error(id.clone(), -32002, "Server is not initialized"))
            }
            (Method::ListTools, Some(id)) => Some(result(
                id,
                json!({ "tools": Tool::value_variants().iter().copied().map(Tool::describe).collect::<Vec<_>>() }),
            )),
            (Method::CallTool, Some(id)) => Some(call(id, params)),
            (_, Some(id)) => Some(error(id.clone(), -32601, "Method not found")),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SolveInput<'a> {
    #[serde(borrow)]
    source: Cow<'a, str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportInput<'a> {
    #[serde(borrow)]
    source: Cow<'a, str>,
    format: Format,
    #[serde(default)]
    branch: usize,
}

fn call(id: &Value, params: &Value) -> Value {
    let Some(tool) = params["name"]
        .as_str()
        .and_then(|name| Tool::from_str(name, false).ok())
    else {
        return error(id.clone(), -32602, "Unknown tool");
    };
    let arguments = &params["arguments"];
    let (source, export) = match tool {
        Tool::SolveSketch => match SolveInput::deserialize(arguments) {
            Ok(input) => (input.source, None),
            Err(detail) => return error(id.clone(), -32602, &detail.to_string()),
        },
        Tool::ExportSketch => match ExportInput::deserialize(arguments) {
            Ok(input) => (input.source, Some((input.format, input.branch))),
            Err(detail) => return error(id.clone(), -32602, &detail.to_string()),
        },
    };
    let solved = match SolvedSketch::from_source(&source) {
        Ok(solved) => solved,
        Err(detail) => return content(id, error_json(&detail).to_string(), true),
    };
    let report = &solved.report;
    if let Some((format, branch)) = export {
        return match solved.export(format, branch) {
            Ok(artifact) => {
                let diagnostics: Vec<_> = artifact
                    .hatch_diagnostics
                    .iter()
                    .chain(&artifact.drawing.diagnostics)
                    .collect();
                if diagnostics.is_empty() {
                    content(id, artifact.drawing.data, false)
                } else {
                    result(
                        id,
                        json!({
                            "content": [
                                {"type": "text", "text": artifact.drawing.data},
                                {"type": "text", "text": json!({"diagnostics": diagnostics}).to_string()}
                            ],
                            "isError": false
                        }),
                    )
                }
            }
            Err(_) if !report.status.is_feasible() => {
                content(id, report_json(report).to_string(), true)
            }
            Err(detail) => content(id, error_json(&detail).to_string(), true),
        };
    }
    content(
        id,
        report_json(report).to_string(),
        !report.status.is_feasible(),
    )
}

fn content(id: &Value, text: String, failed: bool) -> Value {
    result(
        id,
        json!({"content": [{"type": "text", "text": text}], "isError": failed}),
    )
}

fn result(id: &Value, data: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": data})
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}
