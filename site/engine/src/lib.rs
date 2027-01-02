//! Browser adapter. Each worker owns a WebAssembly instance and its buffers.

#[cfg(target_arch = "wasm32")]
mod wasm {
    use geomera::{Diagnostic, Geometry, SourceHighlight};
    use serde::Serialize;
    use std::{collections::HashMap, sync::Mutex};

    const SOURCE_LIMIT: usize = 64 * 1024;
    const RESPONSE_LIMIT: usize = 2 * 1024 * 1024;

    struct Buffers {
        input: [u8; SOURCE_LIMIT],
        output: Vec<u8>,
    }

    static BUFFERS: Mutex<Buffers> = Mutex::new(Buffers {
        input: [0; SOURCE_LIMIT],
        output: Vec::new(),
    });

    // The host writes at most SOURCE_LIMIT bytes here between calls. It reads
    // the output immediately after solve_source and before the next solve.
    #[unsafe(no_mangle)]
    extern "C" fn source_pointer() -> *mut u8 {
        BUFFERS
            .lock()
            .expect("browser worker lock")
            .input
            .as_mut_ptr()
    }

    #[unsafe(no_mangle)]
    extern "C" fn output_pointer() -> *const u8 {
        BUFFERS.lock().expect("browser worker lock").output.as_ptr()
    }

    #[unsafe(no_mangle)]
    extern "C" fn solve_source(length: usize, branch: usize) -> usize {
        let mut buffers = BUFFERS.lock().expect("browser worker lock");
        let output = buffers
            .input
            .get(..length)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(|source| solve(source, branch))
            .unwrap_or_default();
        buffers.output = if output.is_empty() || output.len() > RESPONSE_LIMIT {
            br#"{"status":"limit","diagnostics":[{"message":"The source or result exceeds the browser size limit."}]}"#.to_vec()
        } else {
            output
        };
        buffers.output.len()
    }

    #[derive(Serialize)]
    struct ResultInfo<'source> {
        status: String,
        degrees: Option<usize>,
        branches: usize,
        diagnostics: Vec<Diagnostic>,
        svg: Option<String>,
        highlights: Vec<Vec<(&'static str, &'source str)>>,
    }

    fn solve(source: &str, branch: usize) -> Vec<u8> {
        let mut info = ResultInfo {
            status: String::new(),
            degrees: None,
            branches: 0,
            diagnostics: Vec::new(),
            svg: None,
            highlights: highlights(source),
        };
        match geomera::parse(source) {
            Ok(sketch) => {
                let report = geomera::solve(&sketch);
                info.status = report.status.to_string();
                info.degrees = report.degrees_of_freedom;
                info.branches = usize::from(report.geometry.is_some()) + report.alternatives.len();
                let selected = if branch < info.branches { branch } else { 0 };
                info.diagnostics = report.diagnostics_for_branch(selected).cloned().collect();
                if let Some(geometry) = report.branch_geometry(selected) {
                    render(geometry, &mut info);
                }
            }
            Err(error) => {
                info.status = "invalid".to_owned();
                info.diagnostics.push(error);
            }
        }
        serde_json::to_vec(&info).expect("serializable browser result")
    }

    fn render(geometry: &Geometry, info: &mut ResultInfo<'_>) {
        let drawing = geomera::render_svg_with_diagnostics(geometry);
        info.svg = Some(drawing.data);
        info.diagnostics.extend(drawing.diagnostics);
    }

    fn highlights(source: &str) -> Vec<Vec<(&'static str, &str)>> {
        let entities: HashMap<_, _> = source
            .lines()
            .flat_map(geomera::source_entity_names)
            .collect();
        source
            .split('\n')
            .map(|line| {
                let mut marks: Vec<_> =
                    geomera::source_highlights_with_entity_kinds(line, |name| {
                        entities.get(name).copied()
                    })
                    .collect();
                marks.sort_by_key(|mark| mark.bytes().start);
                let mut parts = Vec::new();
                let mut start = 0;
                for mark in marks {
                    let bytes = mark.bytes();
                    if bytes.start < start {
                        continue;
                    }
                    parts.push(("", &line[start..bytes.start]));
                    parts.push((class(&mark), &line[bytes.clone()]));
                    start = bytes.end;
                }
                parts.push(("", &line[start..]));
                parts
            })
            .collect()
    }

    fn class(highlight: &SourceHighlight) -> &'static str {
        match highlight {
            SourceHighlight::Keyword(_) | SourceHighlight::DeclarationKeyword(..) => "keyword",
            SourceHighlight::Number(_) => "number",
            SourceHighlight::Comment(_) => "comment",
            SourceHighlight::Property(..)
            | SourceHighlight::XCoordinate(_)
            | SourceHighlight::YCoordinate(_)
            | SourceHighlight::Center(_) => "property",
            SourceHighlight::XAxis(_) | SourceHighlight::YAxis(_) | SourceHighlight::Origin(_) => {
                "builtin"
            }
            _ => "",
        }
    }
}
