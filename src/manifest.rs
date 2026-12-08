//! Typed model of a WebMCP manifest.
//!
//! Two views are provided:
//!
//! * [`ToolSpec`] / [`WebmcpManifest`] are what a host *authors* (port of the
//!   Python dataclasses of the same names). They serialize to a manifest that
//!   satisfies the shared schema.
//! * [`Manifest`] / [`Tool`] / [`Annotations`] are the serde view of a
//!   manifest *document*, used to load a validated file.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::validate::{self, ValidationResult};

/// WebMCP `ToolAnnotations` carried by a tool. Absent hints are not
/// assurances: a missing hint must never be treated as safe.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotations {
    /// The tool does not change state.
    #[serde(
        rename = "readOnlyHint",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub read_only_hint: Option<bool>,
    /// The tool has side effects and needs an explicit `enabled`.
    #[serde(
        rename = "consequentialHint",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub consequential_hint: Option<bool>,
    /// The tool output carries data from external or unverified sources.
    #[serde(
        rename = "untrustedContentHint",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub untrusted_content_hint: Option<bool>,
    /// The tool itself is for DevTools or inspection use. Explicit host
    /// opt-in only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debugging: Option<bool>,
}

/// One tool of a manifest document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Stable tool token (the `registerTool` name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Human readable label; the stable token itself when `id` is omitted.
    pub name: String,
    /// Optional display title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Short capability description.
    pub description: String,
    /// Side-effecting tool. Defaults to false when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consequential: Option<bool>,
    /// Canonical input schema key.
    #[serde(
        rename = "inputSchema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub input_schema: Option<Value>,
    /// Accepted alias of `inputSchema`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Value>,
    /// Accepted alias of `inputSchema`.
    #[serde(
        rename = "input_schema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub input_schema_alias: Option<Value>,
    /// Canonical output schema key.
    #[serde(
        rename = "outputSchema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub output_schema: Option<Value>,
    /// Accepted alias of `outputSchema`.
    #[serde(
        rename = "output_schema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub output_schema_alias: Option<Value>,
    /// Explicit host opt-in. Required when the tool is consequential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Optional molecule name for Atomic Design grouping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// WebMCP annotations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Annotations>,
}

impl Tool {
    /// The stable token: `id` when set, otherwise `name`.
    #[must_use]
    pub fn token(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }

    /// The input schema, whichever of the three keys carries it.
    #[must_use]
    pub fn input_schema(&self) -> Option<&Value> {
        self.input_schema
            .as_ref()
            .or(self.parameters.as_ref())
            .or(self.input_schema_alias.as_ref())
    }

    /// The output schema, whichever of the two keys carries it.
    #[must_use]
    pub fn output_schema(&self) -> Option<&Value> {
        self.output_schema
            .as_ref()
            .or(self.output_schema_alias.as_ref())
    }

    /// True when `consequential` or `consequentialHint` is true.
    #[must_use]
    pub fn is_consequential(&self) -> bool {
        self.consequential == Some(true)
            || self
                .annotations
                .as_ref()
                .is_some_and(|a| a.consequential_hint == Some(true))
    }
}

/// A WebMCP manifest document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Optional `$schema` reference.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Profile name, for example `webpage`.
    pub profile: String,
    /// Manifest content version (a string; quote it in YAML).
    pub version: String,
    /// Optional section anchors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<String>,
    /// Optional free-form notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// The tools.
    pub tools: Vec<Tool>,
}

impl Manifest {
    /// Validate `data` and convert it into the typed model.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with the full report when the manifest has
    /// blocking issues.
    pub fn from_value(data: &Value, extra_profiles: &[&str]) -> Result<Self> {
        let result = validate::validate_data(data, "<memory>", extra_profiles)?;
        Self::from_result(data, result)
    }

    /// Load, validate and convert a JSON or YAML manifest file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the file cannot be read or parsed or
    /// fails validation.
    pub fn load(path: &Path, extra_profiles: &[&str]) -> Result<Self> {
        match validate::load_manifest(path) {
            Err(fatal) => Err(Error::Invalid(fatal)),
            Ok(data) => {
                let result =
                    validate::validate_data(&data, &path.display().to_string(), extra_profiles)?;
                Self::from_result(&data, result)
            }
        }
    }

    fn from_result(data: &Value, result: ValidationResult) -> Result<Self> {
        if !result.ok {
            return Err(Error::Invalid(Box::new(result)));
        }
        Ok(serde_json::from_value(data.clone())?)
    }
}

/// One registrable WebMCP tool as authored by a host.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Stable tool identifier exposed to agents.
    pub id: String,
    /// Human-readable tool name.
    pub name: String,
    /// Short capability description.
    pub description: String,
    /// When true, the tool may have side effects (for example subscribe).
    /// Such a tool always serializes as `enabled: false`.
    pub consequential: bool,
    /// Optional parameter object; used when `input_schema` is empty.
    pub parameters: Map<String, Value>,
    /// Input schema written into the manifest.
    pub input_schema: Map<String, Value>,
    /// Maps to `annotations.readOnlyHint` for non-consequential tools.
    pub read_only: bool,
    /// Marks the tool itself as DevTools/inspection-only. Written only by
    /// [`ToolSpec::to_tool`] with `include_debugging = true`.
    pub debugging: bool,
    /// Optional molecule name for Atomic Design listing.
    pub group: Option<String>,
    /// Tool output carries data from external or unverified sources.
    pub untrusted_content: bool,
    /// JSON Schema of the tool result. `None` omits `outputSchema`; `Some`
    /// of an empty map declares an unconstrained schema.
    pub output_schema: Option<Map<String, Value>>,
}

impl ToolSpec {
    /// A spec with the given identity and all other fields at their defaults.
    #[must_use]
    pub fn new(id: &str, name: &str, description: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            description: description.to_owned(),
            consequential: false,
            parameters: Map::new(),
            input_schema: Map::new(),
            read_only: false,
            debugging: false,
            group: None,
            untrusted_content: false,
            output_schema: None,
        }
    }

    /// Build the manifest tool that satisfies the shared schema.
    ///
    /// Empty parameter specs become an object schema. Consequential tools are
    /// written `enabled: false`: a host has to edit the file to opt in.
    /// `annotations.debugging` is emitted only when the spec is marked
    /// `debugging` **and** `include_debugging` is true.
    #[must_use]
    pub fn to_tool(&self, include_debugging: bool) -> Tool {
        let schema = if !self.input_schema.is_empty() {
            self.input_schema.clone()
        } else if !self.parameters.is_empty() {
            self.parameters.clone()
        } else {
            let mut empty = Map::new();
            empty.insert("type".to_owned(), Value::String("object".to_owned()));
            empty.insert("properties".to_owned(), Value::Object(Map::new()));
            empty
        };
        let mut annotations = if self.consequential {
            Annotations {
                read_only_hint: Some(false),
                consequential_hint: Some(true),
                ..Annotations::default()
            }
        } else {
            Annotations {
                read_only_hint: Some(self.read_only),
                ..Annotations::default()
            }
        };
        if self.untrusted_content {
            annotations.untrusted_content_hint = Some(true);
        }
        if self.debugging && include_debugging {
            annotations.debugging = Some(true);
        }
        Tool {
            id: Some(self.id.clone()),
            name: self.name.clone(),
            title: None,
            description: self.description.clone(),
            consequential: Some(self.consequential),
            input_schema: Some(Value::Object(schema)),
            parameters: None,
            input_schema_alias: None,
            output_schema: self.output_schema.clone().map(Value::Object),
            output_schema_alias: None,
            enabled: self.consequential.then_some(false),
            group: self
                .group
                .as_deref()
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_owned),
            annotations: Some(annotations),
        }
    }
}

/// Host-facing manifest as built by a profile.
#[derive(Debug, Clone, PartialEq)]
pub struct WebmcpManifest {
    /// Profile name.
    pub profile: String,
    /// Manifest content version.
    pub version: String,
    /// Authored tools.
    pub tools: Vec<ToolSpec>,
    /// Section anchors.
    pub anchors: Vec<String>,
    /// Free-form notes.
    pub notes: Vec<String>,
}

impl WebmcpManifest {
    /// Serialize into a typed manifest document.
    #[must_use]
    pub fn to_manifest(&self, include_debugging: bool) -> Manifest {
        Manifest {
            schema: None,
            profile: self.profile.clone(),
            version: self.version.clone(),
            anchors: self.anchors.clone(),
            notes: self.notes.clone(),
            tools: self
                .tools
                .iter()
                .map(|t| t.to_tool(include_debugging))
                .collect(),
        }
    }

    /// Serialize into a JSON value that satisfies the shared schema.
    ///
    /// `include_debugging` is the sole opt-in for `annotations.debugging`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Json`] if a value cannot be represented as JSON.
    pub fn to_value(&self, include_debugging: bool) -> Result<Value> {
        Ok(serde_json::to_value(self.to_manifest(include_debugging))?)
    }
}
