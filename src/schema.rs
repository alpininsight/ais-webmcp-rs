//! The embedded WebMCP manifest JSON Schema (draft 2020-12).
//!
//! The schema file is the single source of truth shared with the Python
//! package `ais-webmcp`; it is embedded at compile time.

use std::sync::OnceLock;

use serde_json::Value;

use crate::error::{Error, Result};

/// Raw text of `webmcp-manifest.schema.json`.
pub const SCHEMA_JSON: &str = include_str!("../schema/webmcp-manifest.schema.json");

static SCHEMA: OnceLock<std::result::Result<Value, String>> = OnceLock::new();

fn cached() -> Result<&'static Value> {
    let loaded = SCHEMA.get_or_init(|| {
        let value: Value = serde_json::from_str(SCHEMA_JSON).map_err(|e| e.to_string())?;
        if !value.is_object() {
            return Err("WebMCP manifest schema must be a JSON object".to_owned());
        }
        jsonschema::draft202012::meta::validate(&value)
            .map_err(|e| format!("not a valid Draft 2020-12 schema: {e}"))?;
        Ok(value)
    });
    loaded.as_ref().map_err(|e| Error::Schema(e.clone()))
}

/// Return a copy of the manifest JSON Schema.
///
/// # Errors
///
/// Returns [`Error::Schema`] if the embedded schema is not a valid
/// draft 2020-12 schema (a build defect, covered by the test suite).
pub fn load_schema() -> Result<Value> {
    cached().cloned()
}

/// Profile names published in the schema `profile` enum.
///
/// # Errors
///
/// Returns [`Error::Schema`] if the enum is missing or malformed.
pub fn builtin_profiles() -> Result<Vec<String>> {
    let schema = cached()?;
    let list = schema
        .pointer("/properties/profile/enum")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| Error::Schema("profile.enum must list non-empty strings".to_owned()))?;
    list.iter()
        .map(|v| {
            v.as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| Error::Schema("profile.enum must list non-empty strings".to_owned()))
        })
        .collect()
}

/// Regex source for a stable tool id (`tool.id` pattern in the schema).
pub(crate) fn tool_id_pattern() -> Result<String> {
    cached()?
        .pointer("/$defs/tool/properties/id/pattern")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Error::Schema("tool id pattern is missing".to_owned()))
}
