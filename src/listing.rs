//! Read-only tool listing for a manifest (port of `ais_webmcp.listing`).
//!
//! Prints name, description, enabled and an annotations summary. It does not
//! register tools and does not read a live page. Invalid manifests are not
//! listed; the caller gets the same exit codes as `validate`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::error::Result;
use crate::manifest::Manifest;
use crate::validate::{
    self, exit_code, load_manifest, validate_data, Format, ValidationFinding, ValidationResult,
};

/// One tool row. `enabled` is `None` when the manifest omits the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTool {
    /// Stable id, when set.
    pub id: Option<String>,
    /// Tool name.
    pub name: String,
    /// Tool description.
    pub description: String,
    /// Explicit enable flag, `None` when omitted.
    pub enabled: Option<bool>,
    /// Boolean annotations that are set, in canonical order.
    pub annotations: Vec<(String, bool)>,
}

impl ListedTool {
    fn to_value(&self) -> Value {
        let annotations: serde_json::Map<String, Value> = self
            .annotations
            .iter()
            .map(|(k, v)| (k.clone(), Value::Bool(*v)))
            .collect();
        json!({
            "id": self.id,
            "name": self.name,
            "description": self.description,
            "enabled": self.enabled,
            "annotations": annotations,
        })
    }
}

/// Tools from one valid manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestListing {
    /// File path.
    pub source: String,
    /// Profile name.
    pub profile: String,
    /// Manifest version.
    pub version: String,
    /// Tool rows.
    pub tools: Vec<ListedTool>,
    /// Advisory findings of the validation.
    pub findings: Vec<ValidationFinding>,
}

impl ManifestListing {
    fn to_value(&self) -> Value {
        json!({
            "path": self.source,
            "profile": self.profile,
            "version": self.version,
            "tools": self.tools.iter().map(ListedTool::to_value).collect::<Vec<_>>(),
        })
    }
}

/// Result of listing one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListOutcome {
    /// The manifest is valid; here are its tools.
    Listing(ManifestListing),
    /// Validation failed (or the file could not be read).
    Failed(ValidationResult),
}

/// Build the listing of an already typed manifest.
#[must_use]
pub fn listing_of(
    manifest: &Manifest,
    source: &str,
    findings: Vec<ValidationFinding>,
) -> ManifestListing {
    let tools = manifest
        .tools
        .iter()
        .map(|tool| {
            let mut annotations = Vec::new();
            if let Some(a) = &tool.annotations {
                for (key, value) in [
                    ("readOnlyHint", a.read_only_hint),
                    ("consequentialHint", a.consequential_hint),
                    ("untrustedContentHint", a.untrusted_content_hint),
                    ("debugging", a.debugging),
                ] {
                    if let Some(v) = value {
                        annotations.push((key.to_owned(), v));
                    }
                }
            }
            ListedTool {
                id: tool.id.clone(),
                name: tool.name.clone(),
                description: tool.description.clone(),
                enabled: tool.enabled,
                annotations,
            }
        })
        .collect();
    ManifestListing {
        source: source.to_owned(),
        profile: manifest.profile.clone(),
        version: manifest.version.clone(),
        tools,
        findings,
    }
}

/// List the tools in `path`, or return a failed validation result.
///
/// # Errors
///
/// Returns an error for a blank extra profile name or a broken embedded
/// schema.
pub fn list_path(path: &Path, extra_profiles: &[&str]) -> Result<ListOutcome> {
    let data = match load_manifest(path) {
        Err(fatal) => return Ok(ListOutcome::Failed(*fatal)),
        Ok(data) => data,
    };
    let source = path.display().to_string();
    let checked = validate_data(&data, &source, extra_profiles)?;
    if !checked.ok {
        return Ok(ListOutcome::Failed(checked));
    }
    let manifest: Manifest = serde_json::from_value(data)?;
    Ok(ListOutcome::Listing(listing_of(
        &manifest,
        &source,
        checked.findings,
    )))
}

fn enabled_text(enabled: Option<bool>) -> &'static str {
    match enabled {
        None => "(omitted)",
        Some(true) => "true",
        Some(false) => "false",
    }
}

fn annotations_text(annotations: &[(String, bool)]) -> String {
    if annotations.is_empty() {
        return "(none)".to_owned();
    }
    annotations
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Human readable tool list. One block per manifest.
#[must_use]
pub fn render_text(listings: &[ManifestListing]) -> String {
    let blocks: Vec<String> = listings
        .iter()
        .map(|listing| {
            let mut lines = vec![format!(
                "{}  profile={}  version={}  tools={}",
                listing.source,
                listing.profile,
                listing.version,
                listing.tools.len()
            )];
            for tool in &listing.tools {
                let heading = match (&tool.id, tool.name.as_str()) {
                    (Some(id), _) if !id.is_empty() => id.as_str(),
                    (_, "") => "(unnamed)",
                    (_, name) => name,
                };
                lines.push(heading.to_owned());
                lines.push(format!("  name: {}", tool.name));
                lines.push(format!("  description: {}", tool.description));
                lines.push(format!("  enabled: {}", enabled_text(tool.enabled)));
                lines.push(format!(
                    "  annotations: {}",
                    annotations_text(&tool.annotations)
                ));
            }
            lines.join("\n")
        })
        .collect();
    let mut text = blocks.join("\n\n");
    if !blocks.is_empty() {
        text.push('\n');
    }
    text
}

/// Machine readable tool list: one JSON document, or an array of them.
#[must_use]
pub fn render_json(listings: &[ManifestListing]) -> String {
    let payload = if let [only] = listings {
        only.to_value()
    } else {
        Value::Array(listings.iter().map(ManifestListing::to_value).collect())
    };
    let mut text = serde_json::to_string_pretty(&payload).unwrap_or_default();
    text.push('\n');
    text
}

/// List every path. On any failure the validation report is rendered
/// instead and nothing is listed.
///
/// Returns the rendered output and the exit code (0, 1 or 2).
///
/// # Errors
///
/// Returns an error for a blank extra profile name or a broken embedded
/// schema.
pub fn list_manifests(
    paths: &[PathBuf],
    format: Format,
    extra_profiles: &[&str],
) -> Result<(String, i32)> {
    let outcomes = paths
        .iter()
        .map(|p| list_path(p, extra_profiles))
        .collect::<Result<Vec<_>>>()?;
    if outcomes.iter().any(|o| matches!(o, ListOutcome::Failed(_))) {
        let results: Vec<ValidationResult> = outcomes
            .into_iter()
            .map(|o| match o {
                ListOutcome::Failed(result) => result,
                ListOutcome::Listing(listing) => ValidationResult {
                    ok: true,
                    source: listing.source,
                    issues: Vec::new(),
                    notes: vec![
                        validate::LIFECYCLE_NOTE.to_owned(),
                        validate::HINTS_NOTE.to_owned(),
                    ],
                    fatal: false,
                    findings: listing.findings,
                },
            })
            .collect();
        return Ok((validate::render(&results, format), exit_code(&results)));
    }
    let listings: Vec<ManifestListing> = outcomes
        .into_iter()
        .filter_map(|o| match o {
            ListOutcome::Listing(l) => Some(l),
            ListOutcome::Failed(_) => None,
        })
        .collect();
    let text = match format {
        Format::Text => render_text(&listings),
        Format::Json => render_json(&listings),
    };
    Ok((text, 0))
}
