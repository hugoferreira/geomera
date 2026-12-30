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
        "sketch broken\n    line X = P -- Q",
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
