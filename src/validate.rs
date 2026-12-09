//! Validate WebMCP manifests against the shared JSON Schema.
//!
//! This is a port of `ais_webmcp.validate` from the Python package. A manifest
//! is checked in two passes, like the Python validator:
//!
//! 1. *semantic checks* with stable, human readable messages (missing name,
//!    ambiguous schema keys, duplicate ids, unknown annotations, ...), and
//! 2. the embedded draft 2020-12 schema, whose errors are filtered so they do
//!    not restate a semantic message.
//!
//! Besides blocking [`ValidationIssue`]s the result carries advisory
//! [`ValidationFinding`]s that never fail a manifest (missing output schema,
//! oversized schema fields, missing `readOnlyHint`).
//!
//! The validator never executes tools and never touches a live page.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use jsonschema::error::ValidationErrorKind;
use jsonschema::paths::LocationSegment;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Map, Value};
use unicode_general_category::{get_general_category, GeneralCategory};

use crate::error::{Error, Result};
use crate::schema;

/// Recorded on every result. The validator does not execute tools.
pub const LIFECYCLE_NOTE: &str =
    "unregister is AbortController / { signal } on registerTool, not unregisterTool";
/// Stable code of the "missing hints are not safe" finding.
pub const HINTS_NOT_SAFE_CODE: &str = "hints_not_safety_assurances";
/// Severity of the "missing hints are not safe" finding.
pub const HINTS_NOT_SAFE_SEVERITY: &str = "low";
/// Message of the "missing hints are not safe" finding.
pub const HINTS_NOT_SAFE_MESSAGE: &str = "Missing WebMCP annotations (readOnlyHint, untrustedContentHint, consequentialHint, debugging) must not be treated as safe. Annotations are advisory; omission is not an assurance. A missing hint is not a safe default.";
/// Note recorded on every result (same text as [`HINTS_NOT_SAFE_MESSAGE`]).
pub const HINTS_NOTE: &str = HINTS_NOT_SAFE_MESSAGE;
/// Suffix of the message for hidden or control characters.
pub const INVISIBLE_OR_CONTROL_MESSAGE: &str = "contains an invisible or control character";
/// Soft maximum (Unicode code points) of a tool description.
pub const TOOL_DESCRIPTION_SOFT_MAX: usize = 750;
/// Soft maximum (Unicode code points) of a description inside a schema.
pub const SCHEMA_DESCRIPTION_SOFT_MAX: usize = 500;
/// Soft maximum (Unicode code points) of a schema property name.
pub const SCHEMA_PROPERTY_NAME_MAX: usize = 128;
/// Stable code of the oversized field finding.
pub const OVERSIZED_SCHEMA_FIELD_CODE: &str = "oversized_schema_field";
/// Severity of the oversized field finding.
pub const OVERSIZED_SCHEMA_FIELD_SEVERITY: &str = "low";
/// Accepted keys for the input schema of a tool (exactly one may be set).
pub const SCHEMA_KEYS: [&str; 3] = ["inputSchema", "parameters", "input_schema"];
/// Accepted keys for the output schema of a tool (at most one may be set).
pub const OUTPUT_SCHEMA_KEYS: [&str; 2] = ["outputSchema", "output_schema"];
/// Stable code of the missing output schema finding.
pub const MISSING_OUTPUT_SCHEMA_CODE: &str = "missing_output_schema";
/// Severity of the missing output schema finding.
pub const MISSING_OUTPUT_SCHEMA_SEVERITY: &str = "low";
/// Message of the missing output schema finding.
pub const MISSING_OUTPUT_SCHEMA_MESSAGE: &str = "missing outputSchema (also accepts output_schema). Optional for existing hosts; absence is a low-severity finding.";
/// Annotation keys a tool may carry (WebMCP `ToolAnnotations` names).
pub const ALLOWED_ANNOTATIONS: [&str; 4] = [
    "readOnlyHint",
    "consequentialHint",
    "untrustedContentHint",
    "debugging",
];

/// Default_Ignorable code points whose general category is not Cc, Cf or Cs.
const DEFAULT_IGNORABLE_EXTRA: [(u32, u32); 10] = [
    (0x034F, 0x034F),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x2065, 0x2065),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFFA0, 0xFFA0),
    (0xFFF0, 0xFFF8),
    (0xE0100, 0xE01EF),
];

// Subschema keywords only. const, default, enum and examples are instance data.
const SCHEMA_KEYWORDS: [&str; 9] = [
    "additionalProperties",
    "contains",
    "contentSchema",
    "else",
    "if",
    "not",
    "propertyNames",
    "then",
    "unevaluatedItems",
];
const SCHEMA_KEYWORDS_TAIL: [&str; 1] = ["unevaluatedProperties"];
const SCHEMA_ARRAY_KEYWORDS: [&str; 4] = ["allOf", "anyOf", "oneOf", "prefixItems"];
const SCHEMA_MAP_KEYWORDS: [&str; 6] = [
    "$defs",
    "definitions",
    "dependencies",
    "dependentSchemas",
    "patternProperties",
    "properties",
];
const SCHEMA_OR_ARRAY_KEYWORDS: [&str; 2] = ["additionalItems", "items"];

/// Keys whose "required" schema error restates a semantic message.
const SEMANTIC_REQUIRED: [&str; 9] = [
    "name",
    "description",
    "enabled",
    "inputSchema",
    "parameters",
    "input_schema",
    "profile",
    "version",
    "tools",
];

/// One schema or semantic failure. Any issue makes a manifest invalid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    /// Location in the manifest, for example `tools[0].annotations.x`.
    pub path: String,
    /// Human readable message.
    pub message: String,
}

/// Non-blocking observation. Does not fail `ok` or the process exit code.
///
/// `code` is the stable identifier for callers: `missing_output_schema`,
/// `oversized_schema_field` or `hints_not_safety_assurances`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationFinding {
    /// Location in the manifest.
    pub path: String,
    /// Stable machine readable code.
    pub code: String,
    /// Severity, currently always `low`.
    pub severity: String,
    /// Human readable message.
    pub message: String,
}

/// Outcome for a single manifest document or file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationResult {
    /// False only for schema or semantic errors (and for fatal failures).
    pub ok: bool,
    /// File path or `<memory>`.
    pub source: String,
    /// Blocking issues.
    pub issues: Vec<ValidationIssue>,
    /// Notes recorded on every result.
    pub notes: Vec<String>,
    /// True when the file could not be read or parsed (exit code 2).
    pub fatal: bool,
    /// Advisory findings.
    pub findings: Vec<ValidationFinding>,
}

impl ValidationResult {
    fn default_notes() -> Vec<String> {
        vec![LIFECYCLE_NOTE.to_owned(), HINTS_NOTE.to_owned()]
    }

    /// JSON-friendly report; the shape matches `ais-webmcp validate --format json`.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "ok": self.ok,
            "path": self.source,
            "fatal": self.fatal,
            "issues": self.issues,
            "findings": self.findings,
            "notes": self.notes,
        })
    }
}

/// Output format of the reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Human readable text (default).
    #[default]
    Text,
    /// One JSON document (or an array of them).
    Json,
}

fn issue(path: impl Into<String>, message: impl Into<String>) -> ValidationIssue {
    ValidationIssue {
        path: path.into(),
        message: message.into(),
    }
}

fn low_finding(path: &str, code: &str, message: String) -> ValidationFinding {
    ValidationFinding {
        path: path.to_owned(),
        code: code.to_owned(),
        severity: "low".to_owned(),
        message,
    }
}

fn missing_output_schema(path: &str) -> ValidationFinding {
    low_finding(
        path,
        MISSING_OUTPUT_SCHEMA_CODE,
        MISSING_OUTPUT_SCHEMA_MESSAGE.to_owned(),
    )
}

fn oversized(path: String, label: &str, length: usize, limit: usize) -> ValidationFinding {
    low_finding(
        &path,
        OVERSIZED_SCHEMA_FIELD_CODE,
        format!("{label} is {length} code points; soft maximum is {limit}"),
    )
}

/// Python `str.strip()` treats these (and all Unicode whitespace) as space.
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn is_blank(text: &str) -> bool {
    text.chars().all(is_py_space)
}

/// Python `repr()` of a str, as used in the Python validator messages.
fn py_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// True for controls, format characters, surrogates and default-ignorable
/// code points.
#[must_use]
pub fn contains_invisible_or_control(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            get_general_category(c),
            GeneralCategory::Control | GeneralCategory::Format | GeneralCategory::Surrogate
        ) || DEFAULT_IGNORABLE_EXTRA
            .iter()
            .any(|&(start, end)| (start..=end).contains(&(c as u32)))
    })
}

fn flag_invisible(
    issues: &mut Vec<ValidationIssue>,
    path: String,
    label: &str,
    value: Option<&Value>,
) {
    if let Some(Value::String(text)) = value {
        if contains_invisible_or_control(text) {
            issues.push(issue(
                path,
                format!("{label} {INVISIBLE_OR_CONTROL_MESSAGE}"),
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// Soft maxima inside input and output schemas

fn schema_field_findings(schema: &Value, prefix: &str) -> Vec<ValidationFinding> {
    let Some(map) = schema.as_object() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if let Some(Value::String(description)) = map.get("description") {
        let len = description.chars().count();
        if len > SCHEMA_DESCRIPTION_SOFT_MAX {
            found.push(oversized(
                format!("{prefix}.description"),
                "schema description",
                len,
                SCHEMA_DESCRIPTION_SOFT_MAX,
            ));
        }
    }
    if let Some(Value::Object(properties)) = map.get("properties") {
        for key in properties.keys() {
            let len = key.chars().count();
            if len > SCHEMA_PROPERTY_NAME_MAX {
                found.push(oversized(
                    format!("{prefix}.properties.{key}"),
                    "parameter name",
                    len,
                    SCHEMA_PROPERTY_NAME_MAX,
                ));
            }
        }
    }
    for key in SCHEMA_KEYWORDS.iter().chain(SCHEMA_KEYWORDS_TAIL.iter()) {
        if let Some(child) = map.get(*key) {
            found.extend(schema_field_findings(child, &format!("{prefix}.{key}")));
        }
    }
    for key in SCHEMA_ARRAY_KEYWORDS {
        if let Some(Value::Array(items)) = map.get(key) {
            found.extend(array_findings(items, &format!("{prefix}.{key}")));
        }
    }
    for key in SCHEMA_MAP_KEYWORDS {
        if let Some(Value::Object(children)) = map.get(key) {
            for (name, child) in children {
                found.extend(schema_field_findings(
                    child,
                    &format!("{prefix}.{key}.{name}"),
                ));
            }
        }
    }
    for key in SCHEMA_OR_ARRAY_KEYWORDS {
        match map.get(key) {
            Some(Value::Array(items)) => {
                found.extend(array_findings(items, &format!("{prefix}.{key}")))
            }
            Some(child) => found.extend(schema_field_findings(child, &format!("{prefix}.{key}"))),
            None => {}
        }
    }
    found
}

fn array_findings(items: &[Value], prefix: &str) -> Vec<ValidationFinding> {
    items
        .iter()
        .enumerate()
        .flat_map(|(i, item)| schema_field_findings(item, &format!("{prefix}[{i}]")))
        .collect()
}

fn meta_check(schema: &Map<String, Value>) -> std::result::Result<(), String> {
    jsonschema::draft202012::meta::validate(&Value::Object(schema.clone()))
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Semantic checks

fn output_schema_checks(
    tool: &Map<String, Value>,
    prefix: &str,
) -> (Vec<ValidationIssue>, Vec<ValidationFinding>) {
    let present: Vec<&str> = OUTPUT_SCHEMA_KEYS
        .iter()
        .copied()
        .filter(|k| tool.contains_key(*k))
        .collect();
    match present.as_slice() {
        [] => (Vec::new(), vec![missing_output_schema(prefix)]),
        [key] => {
            let Some(map) = tool[*key].as_object() else {
                return (
                    vec![issue(format!("{prefix}.{key}"), format!("{key} must be a JSON object"))],
                    Vec::new(),
                );
            };
            let sizes = schema_field_findings(&tool[*key], &format!("{prefix}.{key}"));
            match meta_check(map) {
                Ok(()) => (Vec::new(), sizes),
                Err(message) => (
                    vec![issue(
                        format!("{prefix}.{key}"),
                        format!("invalid Draft 2020-12 output schema: {message}"),
                    )],
                    sizes,
                ),
            }
        }
        many => (
            vec![issue(
                prefix,
                format!(
                    "ambiguous output schema keys ({}); keep only one of outputSchema, output_schema",
                    many.join(", ")
                ),
            )],
            Vec::new(),
        ),
    }
}

fn tool_token(tool: &Map<String, Value>, index: usize) -> String {
    for key in ["id", "name"] {
        if let Some(Value::String(s)) = tool.get(key) {
            if !s.is_empty() {
                return s.clone();
            }
        }
    }
    format!("#{index}")
}

fn semantic_issues(
    data: &Value,
    allowed_profiles: &[String],
) -> Result<(Vec<ValidationIssue>, Vec<ValidationFinding>)> {
    let mut issues = Vec::new();
    let mut findings = Vec::new();
    let Some(root) = data.as_object() else {
        return Ok((vec![issue("$", "manifest must be a JSON object")], findings));
    };

    match root.get("profile") {
        Some(Value::String(profile)) if !is_blank(profile) => {
            if !allowed_profiles.iter().any(|p| p == profile) {
                let known = if allowed_profiles.is_empty() {
                    "(none)".to_owned()
                } else {
                    allowed_profiles.join(", ")
                };
                issues.push(issue(
                    "profile",
                    format!("unknown profile {} (known: {known})", py_repr(profile)),
                ));
            }
        }
        _ => issues.push(issue("profile", "missing profile")),
    }

    match root.get("version") {
        Some(Value::String(version)) if !is_blank(version) => {}
        _ => issues.push(issue(
            "version",
            "version must be a non-empty string (quote it in YAML)",
        )),
    }

    let Some(Value::Array(tools)) = root.get("tools") else {
        issues.push(issue("tools", "tools must be an array"));
        return Ok((issues, findings));
    };

    let name_re = Regex::new(&schema::tool_id_pattern()?)
        .map_err(|e| Error::Schema(format!("tool id pattern: {e}")))?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (index, tool_value) in tools.iter().enumerate() {
        let prefix = format!("tools[{index}]");
        let Some(tool) = tool_value.as_object() else {
            issues.push(issue(prefix, "tool must be an object"));
            continue;
        };

        let name = tool.get("name");
        if !matches!(name, Some(Value::String(s)) if !is_blank(s)) {
            issues.push(issue(format!("{prefix}.name"), "missing name"));
        }
        flag_invisible(&mut issues, format!("{prefix}.name"), "name", name);
        flag_invisible(&mut issues, format!("{prefix}.id"), "id", tool.get("id"));
        flag_invisible(
            &mut issues,
            format!("{prefix}.title"),
            "title",
            tool.get("title"),
        );

        let description = tool.get("description");
        match description {
            Some(Value::String(text)) if !is_blank(text) => {
                let len = text.chars().count();
                if len > TOOL_DESCRIPTION_SOFT_MAX {
                    findings.push(oversized(
                        format!("{prefix}.description"),
                        "tool description",
                        len,
                        TOOL_DESCRIPTION_SOFT_MAX,
                    ));
                }
            }
            _ => issues.push(issue(
                format!("{prefix}.description"),
                "missing description (empty or whitespace-only)",
            )),
        }
        flag_invisible(
            &mut issues,
            format!("{prefix}.description"),
            "description",
            description,
        );

        let present: Vec<&str> = SCHEMA_KEYS
            .iter()
            .copied()
            .filter(|k| tool.contains_key(*k))
            .collect();
        match present.as_slice() {
            [] => issues.push(issue(
                prefix.as_str(),
                "missing inputSchema (also accepts parameters or input_schema, not more than one)",
            )),
            [key] => match tool[*key].as_object() {
                None => issues.push(issue(
                    format!("{prefix}.{key}"),
                    format!("{key} must be a JSON object"),
                )),
                Some(map) => {
                    if let Err(message) = meta_check(map) {
                        issues.push(issue(
                            format!("{prefix}.{key}"),
                            format!("invalid Draft 2020-12 input schema: {message}"),
                        ));
                    }
                    findings.extend(schema_field_findings(&tool[*key], &format!("{prefix}.{key}")));
                }
            },
            many => issues.push(issue(
                prefix.as_str(),
                format!(
                    "ambiguous schema keys ({}); keep only one of inputSchema, parameters, input_schema",
                    many.join(", ")
                ),
            )),
        }

        let (output_issues, output_findings) = output_schema_checks(tool, &prefix);
        issues.extend(output_issues);
        findings.extend(output_findings);

        if let Some(ident) = tool.get("id") {
            let valid = matches!(ident, Value::String(s) if name_re.is_match(s));
            if !valid {
                issues.push(issue(
                    format!("{prefix}.id"),
                    "tool id must match /^[A-Za-z0-9_.-]{1,128}$/",
                ));
            }
        } else if let Some(Value::String(n)) = name {
            if !name_re.is_match(n) {
                issues.push(issue(
                    prefix.as_str(),
                    "stable id is required when name is not a tool token (set id)",
                ));
            }
        }

        let token = tool_token(tool, index);
        if let Some(first) = seen.get(&token) {
            let path = if matches!(tool.get("id"), Some(Value::String(_))) {
                format!("{prefix}.id")
            } else {
                prefix.clone()
            };
            issues.push(issue(
                path,
                format!(
                    "duplicate tool id {} (also tools[{first}])",
                    py_repr(&token)
                ),
            ));
        } else {
            seen.insert(token.clone(), index);
        }

        let annotations = tool.get("annotations");
        let annotation_map = annotations.and_then(Value::as_object);
        if tool.contains_key("annotations") && annotation_map.is_none() {
            issues.push(issue(
                format!("{prefix}.annotations"),
                "annotations must be an object",
            ));
        } else if let Some(map) = annotation_map {
            let mut unknown: Vec<&String> = map
                .keys()
                .filter(|k| !ALLOWED_ANNOTATIONS.contains(&k.as_str()))
                .collect();
            unknown.sort();
            for key in unknown {
                issues.push(issue(
                    format!("{prefix}.annotations.{key}"),
                    format!("unknown annotation key {}", py_repr(key)),
                ));
            }
        }
        let read_only = annotation_map.and_then(|m| m.get("readOnlyHint"));
        if !matches!(read_only, Some(Value::Bool(_))) {
            findings.push(low_finding(
                &prefix,
                HINTS_NOT_SAFE_CODE,
                HINTS_NOT_SAFE_MESSAGE.to_owned(),
            ));
        }

        if let Some(map) = annotation_map {
            let declared = tool.get("consequential").and_then(Value::as_bool);
            let hinted = map.get("consequentialHint").and_then(Value::as_bool);
            if let (Some(d), Some(h)) = (declared, hinted) {
                if d != h {
                    issues.push(issue(
                        format!("{prefix}.annotations.consequentialHint"),
                        "contradicts consequential",
                    ));
                }
            }
            if (declared == Some(true) || hinted == Some(true))
                && map.get("readOnlyHint") == Some(&Value::Bool(true))
            {
                issues.push(issue(
                    format!("{prefix}.annotations.readOnlyHint"),
                    "consequential tool cannot be read-only",
                ));
            }
        }
        let consequential = tool.get("consequential") == Some(&Value::Bool(true))
            || annotation_map
                .is_some_and(|m| m.get("consequentialHint") == Some(&Value::Bool(true)));
        if consequential && !tool.contains_key("enabled") {
            issues.push(issue(
                prefix.as_str(),
                format!(
                    "consequential tool {} without explicit enable",
                    py_repr(&token)
                ),
            ));
        }
    }
    Ok((issues, findings))
}

// ---------------------------------------------------------------------------
// Schema pass

fn format_path<'a>(
    segments: impl IntoIterator<Item = LocationSegment<'a>>,
) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut parts = Vec::new();
    for segment in segments {
        match segment {
            LocationSegment::Index(i) => {
                let _ = write!(out, "[{i}]");
                parts.push(i.to_string());
            }
            LocationSegment::Property(name) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&name);
                parts.push(name.into_owned());
            }
        }
    }
    if out.is_empty() {
        out.push('$');
    }
    (out, parts)
}

fn schema_for(allowed_profiles: &[String]) -> Result<Value> {
    let mut schema = schema::load_schema()?;
    if let Some(slot) = schema.pointer_mut("/properties/profile/enum") {
        *slot = Value::Array(
            allowed_profiles
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        );
    }
    Ok(schema)
}

fn schema_issues(
    data: &Value,
    schema: &Value,
    semantic_paths: &[String],
) -> Result<Vec<ValidationIssue>> {
    if !data.is_object() {
        return Ok(Vec::new());
    }
    let validator = jsonschema::draft202012::options()
        .build(schema)
        .map_err(|e| Error::Schema(e.to_string()))?;
    let mut issues = Vec::new();
    for error in validator.iter_errors(data) {
        let kind = error.kind();
        if matches!(
            kind,
            ValidationErrorKind::OneOfNotValid { .. }
                | ValidationErrorKind::OneOfMultipleValid { .. }
        ) {
            continue;
        }
        let (formatted, parts) = format_path(error.instance_path());
        let last = parts.last().map(String::as_str);
        match kind {
            ValidationErrorKind::Type { .. } => {
                if semantic_paths.contains(&formatted) || parts == ["version"] || parts == ["tools"]
                {
                    continue;
                }
            }
            ValidationErrorKind::Required { property } => {
                if property
                    .as_str()
                    .is_some_and(|p| SEMANTIC_REQUIRED.contains(&p))
                {
                    continue;
                }
            }
            ValidationErrorKind::AdditionalProperties { .. }
                if parts.iter().any(|p| p == "annotations") =>
            {
                continue;
            }
            ValidationErrorKind::Enum { .. } if parts == ["profile"] => continue,
            ValidationErrorKind::MinLength { .. }
                if matches!(last, Some("name" | "description" | "profile" | "version")) =>
            {
                continue;
            }
            _ => {}
        }
        issues.push(issue(formatted, error.to_string()));
    }
    Ok(issues)
}

fn allowed_profiles(extra: &[&str]) -> Result<Vec<String>> {
    let mut names = schema::builtin_profiles()?;
    for name in extra {
        if is_blank(name) {
            return Err(Error::EmptyProfileName);
        }
        if !names.iter().any(|n| n == name) {
            names.push((*name).to_owned());
        }
    }
    Ok(names)
}

fn dedupe(issues: Vec<ValidationIssue>) -> Vec<ValidationIssue> {
    let mut unique: Vec<ValidationIssue> = Vec::new();
    for item in issues {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique
}

/// Validate a parsed manifest. Does not read the filesystem.
///
/// `extra_profiles` are accepted in addition to the built-in profiles.
///
/// # Errors
///
/// Returns [`Error::EmptyProfileName`] for a blank extra profile name. A
/// manifest with problems is *not* an error: see [`ValidationResult::ok`].
pub fn validate_data(
    data: &Value,
    source: &str,
    extra_profiles: &[&str],
) -> Result<ValidationResult> {
    let allowed = allowed_profiles(extra_profiles)?;
    let (semantic, findings) = semantic_issues(data, &allowed)?;
    let semantic_paths: Vec<String> = semantic.iter().map(|i| i.path.clone()).collect();
    let from_schema = schema_issues(data, &schema_for(&allowed)?, &semantic_paths)?;
    let mut all = semantic;
    all.extend(from_schema);
    let issues = dedupe(all);
    Ok(ValidationResult {
        ok: issues.is_empty(),
        source: source.to_owned(),
        issues,
        notes: ValidationResult::default_notes(),
        fatal: false,
        findings,
    })
}

fn fatal(source: &str, message: impl Into<String>) -> ValidationResult {
    ValidationResult {
        ok: false,
        source: source.to_owned(),
        issues: vec![issue("$", message)],
        notes: ValidationResult::default_notes(),
        fatal: true,
        findings: Vec::new(),
    }
}

fn io_message(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

/// Read a JSON or YAML manifest without validating it.
///
/// The format follows the file suffix (`.json`, `.yaml`, `.yml`).
///
/// # Errors
///
/// Returns a *fatal* [`ValidationResult`] (exit code 2) when the file has an
/// unsupported suffix, cannot be read, is not UTF-8, is empty or does not
/// parse.
pub fn load_manifest(path: &Path) -> std::result::Result<Value, Box<ValidationResult>> {
    let display = path.display().to_string();
    let suffix = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let is_yaml = matches!(suffix.as_str(), ".yaml" | ".yml");
    if !is_yaml && suffix != ".json" {
        return Err(Box::new(fatal(
            &display,
            "unsupported manifest type; use .json, .yaml, or .yml",
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| {
        Box::new(fatal(
            &display,
            format!("cannot read manifest: {}", io_message(&e)),
        ))
    })?;
    let text = String::from_utf8(bytes)
        .map_err(|_| Box::new(fatal(&display, "manifest must be UTF-8")))?;
    if is_blank(&text) {
        return Err(Box::new(fatal(&display, "manifest file is empty")));
    }
    let value: Value = if is_yaml {
        serde_yaml_ng::from_str(&text)
            .map_err(|e| Box::new(fatal(&display, format!("invalid YAML: {e}"))))?
    } else {
        serde_json::from_str(&text)
            .map_err(|e| Box::new(fatal(&display, format!("invalid JSON: {e}"))))?
    };
    if value.is_null() {
        return Err(Box::new(fatal(&display, "manifest file is empty")));
    }
    Ok(value)
}

/// Load `path` as JSON or YAML and validate it.
///
/// # Errors
///
/// Returns [`Error::EmptyProfileName`] for a blank extra profile name. I/O
/// and parse failures are reported as a fatal [`ValidationResult`], not as an
/// error.
pub fn validate_path(path: &Path, extra_profiles: &[&str]) -> Result<ValidationResult> {
    match load_manifest(path) {
        Err(result) => Ok(*result),
        Ok(data) => validate_data(&data, &path.display().to_string(), extra_profiles),
    }
}

/// Exit code for a batch: 0 when all are valid, 2 on an I/O or parse failure,
/// otherwise 1.
#[must_use]
pub fn exit_code(results: &[ValidationResult]) -> i32 {
    if results.iter().any(|r| r.fatal) {
        2
    } else if results.iter().any(|r| !r.ok) {
        1
    } else {
        0
    }
}

/// Human readable report. One block per file, notes included.
#[must_use]
pub fn render_text(results: &[ValidationResult]) -> String {
    let blocks: Vec<String> = results
        .iter()
        .map(|result| {
            let header = if result.fatal {
                format!("error: {}", result.source)
            } else if result.ok {
                format!("ok: {}", result.source)
            } else {
                format!("invalid: {}", result.source)
            };
            let mut lines = vec![header];
            for item in &result.issues {
                lines.push(format!("- {}: {}", item.path, item.message));
            }
            for finding in &result.findings {
                lines.push(format!(
                    "finding: {}: [{}] {}: {}",
                    finding.path, finding.severity, finding.code, finding.message
                ));
            }
            for note in &result.notes {
                lines.push(format!("note: {note}"));
            }
            lines.join("\n")
        })
        .collect();
    blocks.join("\n\n") + "\n"
}

/// Machine readable report: one JSON document, or an array for several.
#[must_use]
pub fn render_json(results: &[ValidationResult]) -> String {
    let payload = if let [only] = results {
        only.to_value()
    } else {
        Value::Array(results.iter().map(ValidationResult::to_value).collect())
    };
    let mut text = serde_json::to_string_pretty(&payload).unwrap_or_default();
    text.push('\n');
    text
}

/// Render results in the given [`Format`].
#[must_use]
pub fn render(results: &[ValidationResult], format: Format) -> String {
    match format {
        Format::Text => render_text(results),
        Format::Json => render_json(results),
    }
}
