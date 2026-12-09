//! Port of the validation cases of the Python test suite (`tests/test_validate.py`).

use std::path::{Path, PathBuf};

use ais_webmcp::manifest::Manifest;
use ais_webmcp::profiles::{get_profile, list_profiles, Profile, WebpageProfile};
use ais_webmcp::schema::{builtin_profiles, load_schema};
use ais_webmcp::validate::{
    exit_code, render_json, render_text, validate_data, validate_path, ValidationResult,
    ALLOWED_ANNOTATIONS, HINTS_NOTE, HINTS_NOT_SAFE_CODE, INVISIBLE_OR_CONTROL_MESSAGE,
    LIFECYCLE_NOTE, MISSING_OUTPUT_SCHEMA_CODE, MISSING_OUTPUT_SCHEMA_MESSAGE,
    OVERSIZED_SCHEMA_FIELD_CODE, SCHEMA_DESCRIPTION_SOFT_MAX, SCHEMA_PROPERTY_NAME_MAX,
    TOOL_DESCRIPTION_SOFT_MAX,
};
use serde_json::{json, Value};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/manifests")
}

fn valid_json() -> PathBuf {
    fixtures().join("valid/webpage.json")
}

fn webpage() -> Value {
    serde_json::from_str(&std::fs::read_to_string(valid_json()).unwrap()).unwrap()
}

fn one_tool() -> Value {
    let mut data = webpage();
    let first = data["tools"][0].clone();
    data["tools"] = json!([first]);
    data
}

fn check(data: &Value) -> ValidationResult {
    validate_data(data, "<memory>", &[]).unwrap()
}

fn has_issue(result: &ValidationResult, needle: &str) -> bool {
    result.issues.iter().any(|i| i.message.contains(needle))
}

fn probe(overrides: Value) -> Value {
    let mut tool = json!({
        "id": "probe",
        "name": "Probe",
        "description": "Contract probe",
        "inputSchema": {"type": "object", "properties": {}},
        "outputSchema": {"type": "object"},
        "annotations": {"readOnlyHint": true}
    });
    for (k, v) in overrides.as_object().unwrap() {
        tool[k] = v.clone();
    }
    json!({"profile": "webpage", "version": "1", "tools": [tool]})
}

#[test]
fn schema_file_is_draft_2020_12() {
    let schema = load_schema().unwrap();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert!(jsonschema::draft202012::meta::is_valid(&schema));
    assert_eq!(ALLOWED_ANNOTATIONS.len(), 4);
    let annotations = schema["$defs"]["annotations"]["properties"]
        .as_object()
        .unwrap();
    let mut declared: Vec<&str> = annotations.keys().map(String::as_str).collect();
    declared.sort_unstable();
    let mut allowed = ALLOWED_ANNOTATIONS.to_vec();
    allowed.sort_unstable();
    assert_eq!(declared, allowed);
}

#[test]
fn builtin_profiles_match_registry() {
    assert_eq!(builtin_profiles().unwrap(), list_profiles());
    assert_eq!(get_profile("webpage").unwrap().name(), "webpage");
    assert!(get_profile("nope").is_err());
}

#[test]
fn valid_fixture_matches_profile_manifest_and_stays_default_off() {
    let payload = WebpageProfile.build_manifest("1").to_value(false).unwrap();
    let on_disk = webpage();
    assert_eq!(payload, on_disk);
    let yaml: Value = serde_yaml_ng::from_str(
        &std::fs::read_to_string(fixtures().join("valid/webpage.yaml")).unwrap(),
    )
    .unwrap();
    assert_eq!(yaml, on_disk);
    let subscribe = on_disk["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "subscribe_newsletter")
        .unwrap();
    assert_eq!(subscribe["consequential"], true);
    assert_eq!(subscribe["enabled"], false);
    assert_eq!(subscribe["annotations"]["consequentialHint"], true);
}

#[test]
fn validate_accepts_json_and_yaml_fixtures() {
    for name in ["valid/webpage.json", "valid/webpage.yaml"] {
        let result = validate_path(&fixtures().join(name), &[]).unwrap();
        assert!(result.ok, "{:?}", result.issues);
        assert!(!result.fatal);
        assert_eq!(result.notes, [LIFECYCLE_NOTE, HINTS_NOTE]);
    }
}

#[test]
fn invalid_fixtures() {
    let expected = [
        ("duplicate-id.json", "duplicate tool id"),
        (
            "consequential-without-enable.json",
            "without explicit enable",
        ),
        ("missing-input-schema.json", "missing inputSchema"),
        (
            "unknown-annotation.json",
            "unknown annotation key 'notARealHint'",
        ),
        ("ambiguous-schema-keys.json", "ambiguous schema keys"),
        ("unknown-profile.json", "unknown profile"),
        ("input-schema-not-object.json", "must be a JSON object"),
        ("missing-name.json", "missing name"),
        ("missing-description.json", "missing description"),
        (
            "output-schema-not-object.json",
            "outputSchema must be a JSON object",
        ),
        (
            "invalid-output-schema.json",
            "invalid Draft 2020-12 output schema",
        ),
        (
            "ambiguous-output-schema-keys.json",
            "ambiguous output schema keys",
        ),
    ];
    let on_disk = std::fs::read_dir(fixtures().join("invalid"))
        .unwrap()
        .count();
    assert_eq!(on_disk, expected.len());
    for (name, needle) in expected {
        let result = validate_path(&fixtures().join("invalid").join(name), &[]).unwrap();
        assert!(!result.ok, "{name}");
        assert!(!result.fatal, "{name}");
        assert!(has_issue(&result, needle), "{name}: {:?}", result.issues);
        assert!(result.notes.iter().any(|n| n == LIFECYCLE_NOTE));
        assert_eq!(exit_code(&[result]), 1);
    }
}

#[test]
fn schema_key_aliases_and_explicit_opt_in() {
    let base = webpage();
    let mut tool = base["tools"][0].clone();
    tool.as_object_mut().unwrap().remove("inputSchema");
    tool["parameters"] = json!({"type": "object", "properties": {}});
    let mut with_params = base.clone();
    with_params["tools"] = json!([tool.clone()]);
    assert!(check(&with_params).ok);

    tool.as_object_mut().unwrap().remove("parameters");
    tool["input_schema"] = json!({"type": "object"});
    with_params["tools"] = json!([tool]);
    assert!(check(&with_params).ok);

    let mut opted = base.clone();
    let tools = opted["tools"].as_array_mut().unwrap();
    let subscribe = tools
        .iter_mut()
        .find(|t| t["id"] == "subscribe_newsletter")
        .unwrap();
    subscribe["enabled"] = json!(true);
    assert!(check(&opted).ok);

    let mut both = base;
    both["tools"][0]["parameters"] = json!({"type": "object"});
    let ambiguous = check(&both);
    assert!(!ambiguous.ok);
    assert!(has_issue(&ambiguous, "ambiguous schema keys"));
}

#[test]
fn stable_id_required_for_human_name() {
    let data = webpage();
    let mut tool = data["tools"][0].clone();
    tool.as_object_mut().unwrap().remove("id");
    let mut doc = data.clone();
    doc["tools"] = json!([tool.clone()]);
    let result = check(&doc);
    assert!(!result.ok);
    assert!(has_issue(&result, "stable id"));

    tool["name"] = json!("list_sections");
    doc["tools"] = json!([tool]);
    assert!(check(&doc).ok);
}

#[test]
fn allow_profile_extends_schema_enum() {
    let mut data = webpage();
    data["profile"] = json!("docs");
    assert!(!check(&data).ok);
    assert!(validate_data(&data, "<memory>", &["docs"]).unwrap().ok);
    assert!(validate_data(&data, "<memory>", &["  "]).is_err());
    let dir = tempdir("allow-profile");
    let target = dir.join("docs.json");
    std::fs::write(&target, data.to_string()).unwrap();
    assert!(validate_path(&target, &["docs"]).unwrap().ok);
}

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ais-webmcp-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn unreadable_manifest_is_fatal() {
    let dir = tempdir("fatal");
    let missing = validate_path(&dir.join("missing.json"), &[]).unwrap();
    assert!(!missing.ok && missing.fatal);
    assert_eq!(exit_code(&[missing]), 2);

    let text = dir.join("notes.txt");
    std::fs::write(&text, "{}").unwrap();
    let suffix = validate_path(&text, &[]).unwrap();
    assert!(suffix.fatal);
    assert!(suffix.issues[0].message.contains("unsupported"));

    let empty = dir.join("empty.yaml");
    std::fs::write(&empty, "  \n").unwrap();
    assert!(validate_path(&empty, &[]).unwrap().fatal);

    let broken = dir.join("broken.json");
    std::fs::write(&broken, "{").unwrap();
    let result = validate_path(&broken, &[]).unwrap();
    assert!(result.fatal);
    assert!(result.issues[0].message.starts_with("invalid JSON"));

    let not_utf8 = dir.join("latin1.json");
    std::fs::write(&not_utf8, [0x7b, 0xff, 0x7d]).unwrap();
    assert_eq!(
        validate_path(&not_utf8, &[]).unwrap().issues[0].message,
        "manifest must be UTF-8"
    );

    let unquoted = dir.join("version.yaml");
    std::fs::write(&unquoted, "profile: webpage\nversion: 1\ntools: []\n").unwrap();
    let parsed = validate_path(&unquoted, &[]).unwrap();
    assert!(!parsed.ok);
    assert!(has_issue(&parsed, "non-empty string"));
}

#[test]
fn debugging_annotation_is_allowed_when_explicit() {
    let payload = webpage();
    for tool in payload["tools"].as_array().unwrap() {
        assert!(tool["annotations"].get("debugging").is_none());
    }
    let path = fixtures().join("valid/debugging-opt-in.json");
    let result = validate_path(&path, &[]).unwrap();
    assert!(result.ok, "{:?}", result.issues);
    let manifest = Manifest::load(&path, &[]).unwrap();
    assert_eq!(
        manifest.tools[0].annotations.as_ref().unwrap().debugging,
        Some(true)
    );
}

#[test]
fn tool_spec_never_emits_debugging_without_opt_in() {
    use ais_webmcp::manifest::ToolSpec;
    let mut spec = ToolSpec::new("inspect_dom_snapshot", "Inspect", "Dev only");
    spec.read_only = true;
    spec.debugging = true;
    assert_eq!(spec.to_tool(false).annotations.unwrap().debugging, None);
    assert_eq!(
        spec.to_tool(true).annotations.unwrap().debugging,
        Some(true)
    );
}

#[test]
fn consequential_tool_spec_is_written_disabled() {
    use ais_webmcp::manifest::ToolSpec;
    let mut spec = ToolSpec::new("subscribe_newsletter", "Subscribe", "Subscribe");
    spec.consequential = true;
    spec.read_only = true;
    spec.untrusted_content = true;
    spec.group = Some("  consequential ".to_owned());
    let tool = spec.to_tool(false);
    assert_eq!(tool.enabled, Some(false));
    assert_eq!(tool.group.as_deref(), Some("consequential"));
    let ann = tool.annotations.unwrap();
    assert_eq!(ann.read_only_hint, Some(false));
    assert_eq!(ann.consequential_hint, Some(true));
    assert_eq!(ann.untrusted_content_hint, Some(true));
}

#[test]
fn output_schema_present_missing_and_invalid() {
    let mut present = one_tool();
    present["tools"][0]["outputSchema"] = json!({
        "type": "object",
        "properties": {"sections": {"type": "array", "items": {"type": "string"}}}
    });
    let result = check(&present);
    assert!(result.ok, "{:?}", result.issues);
    assert!(result.findings.is_empty());

    let mut alias = one_tool();
    alias["tools"][0]["output_schema"] = json!({"type": "string"});
    assert!(check(&alias).findings.is_empty());

    let mut empty = one_tool();
    empty["tools"][0]["outputSchema"] = json!({});
    let empty_result = check(&empty);
    assert!(empty_result.ok && empty_result.findings.is_empty());

    let missing = check(&one_tool());
    assert!(missing.ok);
    assert_eq!(missing.findings.len(), 1);
    let finding = &missing.findings[0];
    assert_eq!(finding.path, "tools[0]");
    assert_eq!(finding.code, MISSING_OUTPUT_SCHEMA_CODE);
    assert_eq!(finding.severity, "low");
    assert_eq!(finding.message, MISSING_OUTPUT_SCHEMA_MESSAGE);
    assert_eq!(
        missing.to_value()["findings"],
        json!([{
            "path": "tools[0]",
            "code": MISSING_OUTPUT_SCHEMA_CODE,
            "severity": "low",
            "message": MISSING_OUTPUT_SCHEMA_MESSAGE
        }])
    );

    let webpage_result = validate_path(&valid_json(), &[]).unwrap();
    assert!(webpage_result.ok);
    assert_eq!(
        webpage_result.findings.len(),
        webpage()["tools"].as_array().unwrap().len()
    );
    assert!(webpage_result
        .findings
        .iter()
        .all(|f| f.code == MISSING_OUTPUT_SCHEMA_CODE));

    let mut both = one_tool();
    both["tools"][0]["outputSchema"] = json!({"type": "object"});
    both["tools"][0]["output_schema"] = json!({"type": "string"});
    let ambiguous = check(&both);
    assert!(!ambiguous.ok);
    assert!(has_issue(&ambiguous, "ambiguous output schema keys"));
    assert!(ambiguous.findings.is_empty());

    let mut mixed = webpage();
    let first = mixed["tools"][0].clone();
    let mut second = mixed["tools"][1].clone();
    second["outputSchema"] = json!({"type": "object", "properties": {}});
    mixed["tools"] = json!([first, second]);
    let mixed_result = check(&mixed);
    assert!(mixed_result.ok);
    let paths: Vec<&str> = mixed_result
        .findings
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["tools[0]"]);

    let mut bare = one_tool();
    bare["tools"][0]
        .as_object_mut()
        .unwrap()
        .remove("inputSchema");
    let bare_result = check(&bare);
    assert!(!bare_result.ok);
    assert!(has_issue(&bare_result, "missing inputSchema"));
    assert_eq!(bare_result.findings.len(), 1);
}

#[test]
fn structurally_invalid_output_schema_is_an_error() {
    for value in [
        json!(null),
        json!(true),
        json!(false),
        json!("text"),
        json!(1),
        json!(["a"]),
    ] {
        let mut data = one_tool();
        data["tools"][0]["outputSchema"] = value.clone();
        let result = check(&data);
        assert!(!result.ok, "{value}");
        assert!(result.findings.is_empty(), "{value}");
        assert!(
            result
                .issues
                .iter()
                .any(|i| i.path == "tools[0].outputSchema"
                    && i.message.contains("must be a JSON object")),
            "{value}"
        );
    }
    for broken in [
        json!({"type": "not-a-json-type"}),
        json!({"type": "object", "required": "x"}),
    ] {
        let mut data = one_tool();
        data["tools"][0]["outputSchema"] = broken;
        let result = check(&data);
        assert!(!result.ok);
        assert!(result.findings.is_empty());
        assert!(result
            .issues
            .iter()
            .any(|i| i.path == "tools[0].outputSchema"
                && i.message.contains("invalid Draft 2020-12 output schema")));
    }
}

#[test]
fn invisible_or_control_characters_fail_names_and_descriptions() {
    let hidden = [
        (
            "description zero-width",
            json!({"description": "Hello\u{200b}world"}),
        ),
        (
            "description bidi",
            json!({"description": "Hello\u{202e}world"}),
        ),
        (
            "description tag",
            json!({"description": "Hello\u{e0001}world"}),
        ),
        (
            "description missed ignorable",
            json!({"description": "Hello\u{2065}world"}),
        ),
        (
            "description unassigned format",
            json!({"description": "Hello\u{fff0}world"}),
        ),
        (
            "description arabic number sign",
            json!({"description": "Hello\u{0600}world"}),
        ),
        (
            "description end of ayah",
            json!({"description": "Hello\u{06dd}world"}),
        ),
        ("name zero-width", json!({"name": "Probe\u{200b}"})),
        ("id control", json!({"id": "pro\u{0007}be"})),
        ("title bidi", json!({"title": "Probe\u{202e}"})),
        (
            "description mongolian fvs four",
            json!({"description": "Hello\u{180f}world"}),
        ),
        ("name mongolian fvs one", json!({"name": "Probe\u{180b}"})),
        // Reserved Default_Ignorable code points in the Tags block (U+E0000..U+E0FFF).
        (
            "description reserved e0000",
            json!({"description": "Hello\u{e0000}world"}),
        ),
        (
            "description reserved e0002",
            json!({"description": "Hello\u{e0002}world"}),
        ),
        (
            "description reserved e001f",
            json!({"description": "Hello\u{e001f}world"}),
        ),
        (
            "description reserved e0080",
            json!({"description": "Hello\u{e0080}world"}),
        ),
        (
            "description reserved e00ff",
            json!({"description": "Hello\u{e00ff}world"}),
        ),
        (
            "description reserved e01f0",
            json!({"description": "Hello\u{e01f0}world"}),
        ),
        (
            "description reserved e0fff",
            json!({"description": "Hello\u{e0fff}world"}),
        ),
    ];
    for (label, overrides) in hidden {
        let result = check(&probe(overrides));
        assert!(!result.ok, "{label}");
        assert!(has_issue(&result, INVISIBLE_OR_CONTROL_MESSAGE), "{label}");
        assert_eq!(exit_code(&[result]), 1);
    }
    for text in [
        "Liste des caf\u{e9}s et des \u{5de5}\u{5177}.",
        "cafe\u{0301}",
        // U+1810 MONGOLIAN DIGIT ZERO follows the Mongolian free variation
        // selectors (U+180B..U+180F) but is a visible digit, not ignorable.
        "Seite \u{1810}",
        // Unassigned, but just outside the Tags block and not Default_Ignorable.
        "Hello\u{dffff}world",
        "Hello\u{e1000}world",
    ] {
        let result = check(&probe(json!({"description": text})));
        assert!(result.ok, "{:?}", result.issues);
    }
}

#[test]
fn edge_only_controls_fail_raw_descriptions() {
    for description in ["hello\n", "\thello", "hello\u{feff}", "\u{feff}hello"] {
        let result = check(&probe(json!({"description": description})));
        assert!(!result.ok, "{description:?}");
        assert!(result
            .issues
            .iter()
            .any(|i| i.path == "tools[0].description"
                && i.message == format!("description {INVISIBLE_OR_CONTROL_MESSAGE}")));
    }
}

#[test]
fn instance_valued_schema_keywords_are_not_schema_fields() {
    let long_desc = "d".repeat(SCHEMA_DESCRIPTION_SOFT_MAX + 1);
    let long_key = "k".repeat(SCHEMA_PROPERTY_NAME_MAX + 1);
    let instance = || {
        json!({
            "description": long_desc,
            "properties": {long_key.clone(): {"type": "string", "description": long_desc}}
        })
    };
    let data = probe(json!({"inputSchema": {
        "type": "object",
        "const": instance(),
        "default": instance(),
        "enum": [instance()],
        "examples": [instance()],
        "contains": {"description": long_desc},
        "allOf": [{"description": long_desc}],
        "properties": {"real": {"type": "string", "examples": [instance()], "default": instance()}}
    }}));
    let result = check(&data);
    assert!(result.ok, "{:?}", result.issues);
    let mut paths: Vec<&str> = result
        .findings
        .iter()
        .filter(|f| f.code == OVERSIZED_SCHEMA_FIELD_CODE)
        .map(|f| f.path.as_str())
        .collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "tools[0].inputSchema.allOf[0].description",
            "tools[0].inputSchema.contains.description"
        ]
    );
}

#[test]
fn whitespace_only_description_is_rejected() {
    for description in ["", "   ", "\n\t", "\u{a0}"] {
        let result = check(&probe(json!({"description": description})));
        assert!(!result.ok);
        assert!(has_issue(
            &result,
            "missing description (empty or whitespace-only)"
        ));
        assert_eq!(exit_code(&[result]), 1);
    }
}

#[test]
fn oversized_schema_fields_are_low_findings() {
    let at_limit = probe(json!({
        "description": "d".repeat(TOOL_DESCRIPTION_SOFT_MAX),
        "inputSchema": {
            "type": "object",
            "description": "s".repeat(SCHEMA_DESCRIPTION_SOFT_MAX),
            "properties": {
                "p".repeat(SCHEMA_PROPERTY_NAME_MAX): {
                    "type": "string",
                    "description": "n".repeat(SCHEMA_DESCRIPTION_SOFT_MAX)
                }
            }
        }
    }));
    let limited = check(&at_limit);
    assert!(limited.ok, "{:?}", limited.issues);
    assert!(limited.findings.is_empty());

    let long_name = "q".repeat(SCHEMA_PROPERTY_NAME_MAX + 1);
    let oversized = probe(json!({
        "description": "d".repeat(TOOL_DESCRIPTION_SOFT_MAX + 1),
        "inputSchema": {"type": "object", "properties": {"outer": {"type": "object", "properties": {
            long_name.clone(): {"type": "string", "description": "n".repeat(SCHEMA_DESCRIPTION_SOFT_MAX + 1)}
        }}}},
        "outputSchema": {"type": "object", "description": "o".repeat(SCHEMA_DESCRIPTION_SOFT_MAX + 1)}
    }));
    let result = check(&oversized);
    assert!(result.ok, "{:?}", result.issues);
    assert_eq!(exit_code(std::slice::from_ref(&result)), 0);
    let mut paths: Vec<String> = result.findings.iter().map(|f| f.path.clone()).collect();
    paths.sort();
    let mut expected = vec![
        "tools[0].description".to_owned(),
        format!("tools[0].inputSchema.properties.outer.properties.{long_name}"),
        format!("tools[0].inputSchema.properties.outer.properties.{long_name}.description"),
        "tools[0].outputSchema.description".to_owned(),
    ];
    expected.sort();
    assert_eq!(paths, expected);
    assert!(result
        .findings
        .iter()
        .all(|f| f.code == OVERSIZED_SCHEMA_FIELD_CODE && f.severity == "low"));
    let by = |p: &str| result.findings.iter().find(|f| f.path == p).unwrap();
    assert!(by("tools[0].description").message.contains("750"));
    assert!(by("tools[0].outputSchema.description")
        .message
        .contains("500"));
    let text = render_text(&[result]);
    assert!(text.starts_with("ok:"));
    assert!(text.contains(&format!("[low] {OVERSIZED_SCHEMA_FIELD_CODE}:")));
}

#[test]
fn missing_hints_are_not_treated_as_safe() {
    let mut omitted = probe(json!({}));
    omitted["tools"][0]
        .as_object_mut()
        .unwrap()
        .remove("annotations");
    let result = check(&omitted);
    assert!(result.ok);
    assert_eq!(result.findings.len(), 1);
    let finding = &result.findings[0];
    assert_eq!(finding.path, "tools[0]");
    assert_eq!(finding.code, HINTS_NOT_SAFE_CODE);
    for hint in [
        "readOnlyHint",
        "untrustedContentHint",
        "consequentialHint",
        "debugging",
    ] {
        assert!(finding.message.contains(hint));
    }
    assert!(!finding.message.contains("destructiveHint"));
    assert!(finding.message.contains("must not be treated as safe"));
    assert!(result.notes.iter().any(|n| n == HINTS_NOTE));
    assert!(render_text(&[result]).contains(&format!("[low] {HINTS_NOT_SAFE_CODE}:")));

    let explicit = check(&probe(json!({})));
    assert!(explicit.ok && explicit.findings.is_empty());
}

#[test]
fn annotation_contradictions_are_errors() {
    let contradict = check(&probe(json!({
        "consequential": true,
        "enabled": false,
        "annotations": {"readOnlyHint": false, "consequentialHint": false}
    })));
    assert!(has_issue(&contradict, "contradicts consequential"));
    let read_only = check(&probe(json!({
        "consequential": true,
        "enabled": false,
        "annotations": {"readOnlyHint": true}
    })));
    assert!(has_issue(
        &read_only,
        "consequential tool cannot be read-only"
    ));
}

#[test]
fn schema_errors_keep_their_paths() {
    let result = check(&json!({"profile": "webpage", "version": "1", "tools": [], "extra": 1}));
    assert!(!result.ok);
    assert_eq!(result.issues[0].path, "$");
    let result = check(&json!([1]));
    assert_eq!(result.issues[0].message, "manifest must be a JSON object");
    let result = check(&probe(json!({"enabled": "x"})));
    assert!(result.issues.iter().any(|i| i.path == "tools[0].enabled"));
}

#[test]
fn json_report_shape_matches_python() {
    let result = validate_path(&valid_json(), &[]).unwrap();
    let report: Value = serde_json::from_str(&render_json(&[result])).unwrap();
    assert_eq!(report["ok"], true);
    assert_eq!(report["fatal"], false);
    assert!(report["path"].as_str().unwrap().ends_with("webpage.json"));
    let notes = report["notes"].as_array().unwrap();
    assert_eq!(notes[0], LIFECYCLE_NOTE);
    assert_eq!(notes[1], HINTS_NOTE);
}

#[test]
fn typed_manifest_round_trips() {
    let manifest = Manifest::load(&valid_json(), &[]).unwrap();
    assert_eq!(manifest.profile, "webpage");
    assert_eq!(manifest.tools.len(), 9);
    let subscribe = manifest
        .tools
        .iter()
        .find(|t| t.token() == "subscribe_newsletter")
        .unwrap();
    assert!(subscribe.is_consequential());
    assert_eq!(subscribe.enabled, Some(false));
    assert!(subscribe.input_schema().is_some());
    assert!(subscribe.output_schema().is_none());
    assert_eq!(serde_json::to_value(&manifest).unwrap(), webpage());
    let invalid = Manifest::load(&fixtures().join("invalid/duplicate-id.json"), &[]);
    assert!(matches!(invalid, Err(ais_webmcp::Error::Invalid(_))));
}
