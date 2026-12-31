#![cfg(feature = "cli")]

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], input: &str) -> Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_geomera"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    process.wait_with_output().unwrap()
}

#[test]
fn cli_projects_success_and_failure_at_the_process_boundary() {
    let help = run(&["--help"], "");
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("mcp"));
    assert!(help.stderr.is_empty());

    let result = run(&["solve", "-", "--json"], geomera::BRACKET);
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    let result: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result["schema_version"], 1);
    assert_eq!(result["report"]["status"], "solved");

    let failure = run(
        &["solve", "-", "--json"],
        "sketch broken\n    line Edge = P -- Q",
    );
    assert_eq!(failure.status.code(), Some(3));
    assert!(failure.stderr.is_empty());
    let result: Value = serde_json::from_slice(&failure.stdout).unwrap();
    assert_eq!(result["error"]["line"], 2);

    let conflict = geomera::BRACKET.replace("length BC = 40", "length AB = 40");
    let failure = run(&["export", "-", "--format", "svg"], &conflict);
    assert_eq!(failure.status.code(), Some(4));
    assert!(failure.stdout.is_empty());
    assert!(
        String::from_utf8(failure.stderr)
            .unwrap()
            .contains("conflicts with line")
    );

    let result = run(
        &["export", "-", "--format", "cad-json", "--branch", "2"],
        geomera::BRACKET,
    );
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    let result: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result["branch"], 2);
    assert_eq!(result["geometry"]["profiles"][0]["holes"][0]["circle"], 0);
    assert_eq!(result["sketch"]["constraints"][0]["kind"], "fix");
}

#[test]
fn cad_json_carries_a_declared_grid_and_omits_it_when_absent() {
    let args = ["export", "-", "--format", "cad-json"];
    let default = run(&args, geomera::BRACKET);
    assert!(default.status.success());
    let default: Value = serde_json::from_slice(&default.stdout).unwrap();
    assert!(default["sketch"].get("grid").is_none());
    assert!(default["geometry"].get("grid").is_none());

    let source = geomera::BRACKET.replace("units mm", "units mm\n    grid 2.5 hexagonal");
    let output = run(&args, &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let grid = json!({ "shape": "hexagonal", "spacing": 2.5 });
    assert_eq!(artifact["sketch"]["grid"], grid);
    assert_eq!(artifact["geometry"]["grid"], grid);
    assert_eq!(
        artifact["geometry"]["profiles"],
        default["geometry"]["profiles"]
    );
}

#[test]
fn cad_json_exports_planar_relations_and_profile_vertex_aliases() {
    let source = include_str!("../examples/rigid-bracket.geom")
        .replace("point A, B, C, D", "point A, B, C, D, E")
        .replace("line DA = D -- A", "line DA = D -- E")
        .replace("        A = origin", "        E = A\n        A = origin");
    let output = run(&["export", "-", "--format", "cad-json"], &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(artifact["schema_version"], 1);
    assert_eq!(artifact["sketch"]["constraints"][0]["kind"], "planar");
    assert_eq!(
        artifact["sketch"]["constraints"][0]["operands"]["kind"],
        "rigid"
    );
    assert_eq!(artifact["geometry"]["lines"][3]["end"], 4);
    assert_eq!(
        artifact["geometry"]["point_vertices"],
        json!([0, 1, 2, 3, 0])
    );
    assert_eq!(artifact["geometry"]["profiles"][0]["holes"][0]["circle"], 0);
}

#[test]
fn rounded_slot_exports_native_arcs_and_a_closed_cad_path() {
    let source = include_str!("../examples/rounded-slot.geom")
        .replace("dimensions on", "dimension length Top above");
    let cad = run(&["export", "-", "--format", "cad-json"], &source);
    assert!(
        cad.status.success(),
        "{}",
        String::from_utf8_lossy(&cad.stderr)
    );
    let cad: Value = serde_json::from_slice(&cad.stdout).unwrap();
    let geometry = &cad["geometry"];
    let arcs = geometry["arcs"].as_array().unwrap();
    assert_eq!(arcs.len(), 2);
    for (arc, direction) in arcs.iter().zip([-1.0, 1.0]) {
        assert!((arc["radius"].as_f64().unwrap() - 5.0).abs() < 1e-6);
        assert!((arc["sweep"].as_f64().unwrap() - direction * std::f64::consts::PI).abs() < 1e-6);
    }
    assert_eq!(
        geometry["profiles"],
        json!([{
            "boundary": {"kind": "path", "edges": [
                {"kind": "line", "line": 0, "reversed": false},
                {"kind": "arc", "arc": 0, "reversed": false},
                {"kind": "line", "line": 1, "reversed": false},
                {"kind": "arc", "arc": 1, "reversed": true}
            ]},
            "holes": []
        }])
    );
    assert!(
        cad["sketch"]["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|constraint| {
                constraint["kind"] == "planar"
                    && constraint["operands"]["kind"] == "tangent"
                    && constraint["operands"]["operands"]["contact"]
                        == json!({"kind": "point", "index": 1})
            })
    );

    let svg = run(&["export", "-", "--format", "svg"], &source);
    assert!(svg.status.success());
    let svg = String::from_utf8(svg.stdout).unwrap();
    for (name, clockwise) in [("Right", "1"), ("Left", "0")] {
        let prefix = format!("<path id=\"{name}\" d=\"");
        let (_, path) = svg.split_once(&prefix).unwrap();
        let coordinates: Vec<_> = path.split_once('"').unwrap().0.split_whitespace().collect();
        assert_eq!(coordinates[3], "A");
        assert_eq!(coordinates[8], clockwise);
    }
    let dxf = run(&["export", "-", "--format", "dxf"], &source);
    assert!(dxf.status.success());
    let dxf = String::from_utf8(dxf.stdout).unwrap();
    assert_eq!(dxf.matches("\n0\nARC\n").count(), 2);
    assert_eq!(dxf.matches("\n100\nAcDbArc\n50\n").count(), 2);
    assert!(dxf.contains("\n0\nLINE\n100\nAcDbEntity\n8\nDIMENSIONS\n"));

    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "export_sketch", "arguments": {"source": source, "format": "cad-json"}
    }});
    let initialize = json!({"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "0.1"}
    }});
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let mcp = run(
        &["mcp"],
        &format!("{initialize}\n{initialized}\n{request}\n"),
    );
    assert!(mcp.status.success());
    let stdout = String::from_utf8(mcp.stdout).unwrap();
    let mcp: Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
    assert_eq!(mcp["result"]["isError"], false);
    let artifact: Value =
        serde_json::from_str(mcp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(artifact, cad);
    assert_eq!(
        artifact["geometry"]["dimension_annotations"][0]["driver"]["literal"],
        30.0
    );
}

#[test]
fn selective_dimension_rows_export_typed_metadata_and_replace_bulk_labels() {
    let source = include_str!("../examples/rounded-slot.geom")
        .replace("dimensions on", "dimension length Top above");
    let output = run(&["export", "-", "--format", "cad-json"], &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let annotations = json!([{
        "source_line": 21,
        "measure": {"kind": "length", "operands": 0},
        "side": "above",
        "driver": {"constraint_line": 12, "literal": 30.0, "soft": false}
    }]);
    assert_eq!(artifact["sketch"]["dimension_annotations"], annotations);
    assert_eq!(artifact["geometry"]["dimension_annotations"], annotations);

    let svg = run(&["export", "-", "--format", "svg"], &source);
    assert!(svg.status.success());
    let svg = String::from_utf8(svg.stdout).unwrap();
    assert_eq!(svg.matches("<text ").count(), 1);
    assert!(svg.contains(">30 mm</text>"));
}

#[test]
fn angular_rows_export_typed_measurements() {
    let source = include_str!("../examples/rounded-slot.geom").replace(
        "dimensions on",
        "dimension angle X Top\n        dimension Right.sweep",
    );
    let output = run(&["export", "-", "--format", "cad-json"], &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let annotations = json!([
        {
            "source_line": 21,
            "measure": {"kind": "angle", "operands": {
                "from": {"kind": "x_axis"},
                "to": {"kind": "line", "index": 0}
            }},
            "side": "auto",
            "driver": {"constraint_line": 11, "literal": 0.0, "soft": false}
        },
        {
            "source_line": 22,
            "measure": {"kind": "sweep", "operands": 0},
            "side": "auto",
            "driver": {"constraint_line": 17, "literal": 180.0, "soft": false}
        }
    ]);
    assert_eq!(artifact["sketch"]["dimension_annotations"], annotations);
    assert_eq!(artifact["geometry"]["dimension_annotations"], annotations);
}

#[test]
fn cad_export_keeps_unique_dimension_links_and_omits_ambiguous_links() {
    let source = geomera::BRACKET.replace(
        "    render\n        dimensions on",
        "        length CD = length AB\n        H.diameter = 10\n        prefer angle AB = -30\n    render\n        dimension length CD below\n        dimension H.diameter\n        dimension angle AB",
    );
    let args = ["export", "-", "--format", "cad-json"];
    let output = run(&args, &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let rows = artifact["geometry"]["dimension_annotations"]
        .as_array()
        .unwrap();
    assert_eq!(artifact["sketch"]["dimension_annotations"], json!(rows));
    let [expression, ambiguous, preference] = rows.as_slice() else {
        panic!("expected three annotation rows");
    };
    assert_eq!(
        expression["driver"],
        json!({"constraint_line": 19, "soft": false})
    );
    assert!(ambiguous.get("driver").is_none());
    assert_eq!(
        preference["driver"],
        json!({"constraint_line": 21, "literal": -30.0, "soft": true})
    );
    let constraint = artifact["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["line"] == expression["driver"]["constraint_line"])
        .unwrap();
    assert_eq!(constraint["operands"]["operands"][0]["kind"], "length");
    assert_eq!(constraint["operands"]["operands"][0]["operands"], 2);
}

#[test]
fn fixed_dimension_placement_is_exported_and_invalid_sides_report_the_render_row() {
    let source = include_str!("../examples/fixed-dimensions.geom").replace(
        "dimension length Right right 8",
        "dimension length Right above 8",
    );
    let output = run(&["export", "-", "--format", "svg"], &source);
    assert!(output.status.success());
    let svg = String::from_utf8(output.stdout).unwrap();
    assert!(svg.contains(">60 mm</text>"));
    assert!(!svg.contains(">22 mm</text>"));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("line 19: the placement side is parallel to the measured span")
    );

    let output = run(&["export", "-", "--format", "cad-json"], &source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let row = &artifact["geometry"]["dimension_annotations"][2];
    assert_eq!(row["side"], "below");
    assert_eq!(row["offset"], 14.0);
    assert_eq!(*row, artifact["sketch"]["dimension_annotations"][2]);
}

#[test]
fn drafting_strokes_have_separate_export_layers_and_keep_typed_operands() {
    let source = include_str!("../examples/drafting-marks.geom");
    let svg = run(&["export", "-", "--format", "svg"], source);
    assert!(svg.status.success());
    let svg = String::from_utf8(svg.stdout).unwrap();
    assert!(svg.contains("<g class=\"drafting\""));
    assert!(!svg.contains("id=\"L\""));

    let dxf = run(&["export", "-", "--format", "dxf"], source);
    assert!(dxf.status.success());
    let dxf = String::from_utf8(dxf.stdout).unwrap();
    assert!(
        dxf.matches("\n0\nLINE\n100\nAcDbEntity\n8\nDRAFTING\n")
            .count()
            > 4
    );

    let output = run(&["export", "-", "--format", "cad-json"], source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let rows = &artifact["geometry"]["drafting_annotations"];
    assert_eq!(*rows, artifact["sketch"]["drafting_annotations"]);
    assert_eq!(
        rows[0],
        json!({"source_line": 14, "kind": "centerline", "operands": [
            {"kind": "point", "index": 0}, {"kind": "point", "index": 1}
        ]})
    );
    assert_eq!(
        rows[2],
        json!({"source_line": 16, "kind": "circle_center", "operands": 2})
    );
    assert_eq!(
        artifact["geometry"]["profiles"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn cad_export_preserves_section_diameter_intent() {
    let source = include_str!("../examples/stepped-section.geom");
    let output = run(&["export", "-", "--format", "cad-json"], source);
    assert!(output.status.success());
    let artifact: Value = serde_json::from_slice(&output.stdout).unwrap();
    let rows = &artifact["geometry"]["dimension_annotations"];
    assert_eq!(*rows, artifact["sketch"]["dimension_annotations"]);
    assert_eq!(rows[0]["measure"]["kind"], "projection");
    assert_eq!(rows[1]["measure"]["kind"], "distance");
    assert_eq!(rows[0]["format"], "diameter_span");
    assert_eq!(rows[1]["format"], "diameter_span");
    assert!(rows[2].get("format").is_none());
}

#[test]
fn hatch_diagnostics_follow_the_requested_branch_in_cli_and_mcp() {
    let source = "sketch parts
    point P
    circle Rim, Hole
    constrain
        P.y = 0
        distance origin P = 10
        Rim = (10, 0) radius 4
        Hole.center = P
        Hole.radius = 2
    render
        hatch Hole
";
    let solve = run(&["solve", "--json", "-"], source);
    assert!(solve.status.success());
    let json: Value = serde_json::from_slice(&solve.stdout).unwrap();
    let report = &json["report"];
    let alternatives = report["alternatives"].as_array().unwrap();
    let invalid_branch = std::iter::once(&report["geometry"])
        .chain(alternatives)
        .position(|geometry| geometry["hatch_diagnostics"].is_array())
        .expect("find the branch where Hole is inside Rim");
    let branch = invalid_branch.to_string();
    let svg = run(
        &["export", "-", "--format", "svg", "--branch", &branch],
        source,
    );
    assert!(svg.status.success());
    assert!(
        !String::from_utf8(svg.stdout.clone())
            .unwrap()
            .contains("class=\"hatching\"")
    );
    assert!(
        String::from_utf8(svg.stderr)
            .unwrap()
            .contains("hatch selector is on a hole")
    );

    let valid_branch = if invalid_branch == 0 { "1" } else { "0" };
    let valid = run(
        &["export", "-", "--format", "svg", "--branch", valid_branch],
        source,
    );
    assert!(valid.status.success());
    assert!(
        String::from_utf8(valid.stdout)
            .unwrap()
            .contains("class=\"hatching\"")
    );
    assert!(
        !String::from_utf8(valid.stderr)
            .unwrap()
            .contains("hatch selector")
    );
    let cad = run(
        &[
            "export",
            "-",
            "--format",
            "cad-json",
            "--branch",
            valid_branch,
        ],
        source,
    );
    let cad: Value = serde_json::from_slice(&cad.stdout).unwrap();
    assert_eq!(
        cad["sketch"]["hatch_annotations"][0]["boundary"],
        json!({"kind": "circle", "index": 1})
    );
    assert_eq!(cad["geometry"]["hatch_regions"][0]["spacing"], 2.0);

    let request = json!({"jsonrpc": "2.0", "id": "hatch", "method": "tools/call", "params": {
        "name": "export_sketch",
        "arguments": {"source": source, "format": "svg", "branch": invalid_branch}
    }});
    let initialize = json!({"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "0.1"}
    }});
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let input = format!("{initialize}\n{initialized}\n{request}\n");
    let mcp = run(&["mcp"], &input);
    let stdout = String::from_utf8(mcp.stdout).unwrap();
    let message: Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
    assert_eq!(message["result"]["isError"], false);
    let content = message["result"]["content"].as_array().unwrap();
    assert_eq!(content[0]["text"].as_str().unwrap().as_bytes(), svg.stdout);
    let extra: Value = serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(extra["diagnostics"][0]["code"], "hatch_region");
}

#[test]
fn mcp_initializes_lists_tools_and_calls_them_over_stdio() {
    let input = [
        json!({"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "0.1"}
        }}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "solve_sketch", "arguments": {"source": geomera::BRACKET}
        }}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "export_sketch", "arguments": {"source": geomera::BRACKET, "format": "svg"}
        }}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
            "name": "solve_sketch", "arguments": {"source": "garbage"}
        }}),
    ].map(|message| format!("{message}\n")).concat();
    let output = run(&["mcp"], &input);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 5);
    assert_eq!(responses[0]["id"], "init");
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    let tools = &responses[1]["result"]["tools"];
    assert_eq!(tools[0]["name"], "solve_sketch");
    assert_eq!(tools[1]["name"], "export_sketch");
    assert_eq!(
        tools[1]["inputSchema"]["properties"]["format"]["enum"],
        json!(["svg", "dxf", "cad-json"])
    );
    let solve: Value = serde_json::from_str(
        responses[2]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(solve["report"]["degrees_of_freedom"], 0);
    assert_eq!(responses[3]["result"]["isError"], false);
    assert!(
        responses[3]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("<svg ")
    );
    assert_eq!(responses[4]["result"]["isError"], true);
}
