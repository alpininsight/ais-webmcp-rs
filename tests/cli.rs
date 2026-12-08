//! End-to-end tests of the `ais-webmcp` binary (port of the CLI cases of the Python suite).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ais_webmcp::validate::{HINTS_NOTE, LIFECYCLE_NOTE};
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(name)
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ais-webmcp"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn exits_match_fixtures() {
    let json = fixture("valid/webpage.json");
    let yaml = fixture("valid/webpage.yaml");
    let ok = run(&["validate", path_str(&json), path_str(&yaml)]);
    assert_eq!(ok.status.code(), Some(0));
    let text = stdout(&ok);
    assert!(text.contains("ok:"));
    assert!(text.contains(LIFECYCLE_NOTE));
    assert!(text.contains("must not be treated as safe"));

    let dup = fixture("invalid/duplicate-id.json");
    let bad = run(&["validate", path_str(&dup)]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(stdout(&bad).contains("duplicate tool id"));

    let missing = run(&["validate", "no-such-manifest.json"]);
    assert_eq!(missing.status.code(), Some(2));

    let as_json = run(&["validate", "--format", "json", path_str(&json)]);
    assert_eq!(as_json.status.code(), Some(0));
    let payload: Value = serde_json::from_str(&stdout(&as_json)).unwrap();
    assert_eq!(payload["ok"], true);
    assert!(payload["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n == LIFECYCLE_NOTE));
    assert!(payload["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n == HINTS_NOTE));
}

#[test]
fn allow_profile_and_usage_errors() {
    let unknown = fixture("invalid/unknown-profile.json");
    assert_eq!(
        run(&["validate", path_str(&unknown)]).status.code(),
        Some(1)
    );
    let allowed = run(&[
        "validate",
        "--allow-profile",
        "not-a-profile",
        path_str(&unknown),
    ]);
    assert_eq!(allowed.status.code(), Some(0), "{}", stdout(&allowed));
    assert_eq!(
        run(&["validate", "--allow-profile", " ", path_str(&unknown)])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(run(&["validate"]).status.code(), Some(2));
    assert_eq!(run(&["frobnicate"]).status.code(), Some(2));
}

#[test]
fn missing_output_schema_stays_exit_zero() {
    let json = fixture("valid/webpage.json");
    let text = run(&["validate", path_str(&json)]);
    assert_eq!(text.status.code(), Some(0));
    let out = stdout(&text);
    assert!(out.starts_with("ok:"));
    assert!(out.contains("finding: tools[0]: [low] missing_output_schema:"));
    let invalid = fixture("invalid/invalid-output-schema.json");
    let bad = run(&["validate", path_str(&invalid)]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(stdout(&bad).contains("invalid Draft 2020-12 output schema"));
}

#[test]
fn list_prints_tools_and_refuses_invalid_manifests() {
    let debug = fixture("valid/debugging-opt-in.json");
    let listed = run(&["list", path_str(&debug)]);
    assert_eq!(listed.status.code(), Some(0));
    let text = stdout(&listed);
    assert!(text.contains("profile=webpage  version=1  tools=1"));
    assert!(text.contains("enabled: (omitted)"));
    assert!(text.contains("annotations: readOnlyHint=true, debugging=true"));

    let as_json = run(&["list", "--format", "json", path_str(&debug)]);
    let payload: Value = serde_json::from_str(&stdout(&as_json)).unwrap();
    assert_eq!(payload["tools"][0]["id"], "inspect_dom_snapshot");
    assert!(payload["tools"][0]["enabled"].is_null());
    assert_eq!(payload["tools"][0]["annotations"]["debugging"], true);

    let dup = fixture("invalid/duplicate-id.json");
    let mixed = run(&["list", path_str(&debug), path_str(&dup)]);
    assert_eq!(mixed.status.code(), Some(1));
    let out = stdout(&mixed);
    assert!(out.contains("ok:") && out.contains("invalid:"));
    assert!(!out.contains("inspect_dom_snapshot\n"));
    assert_eq!(run(&["list", "nope.json"]).status.code(), Some(2));
}
