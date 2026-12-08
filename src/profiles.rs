//! Built-in WebMCP host profiles (port of `ais_webmcp.profiles`).

use serde_json::{json, Map, Value};

use crate::error::{Error, Result};
use crate::manifest::{ToolSpec, WebmcpManifest};

/// Section anchors used on Insight UI company and marketing one-pagers.
pub const WEBPAGE_ANCHORS: [&str; 9] = [
    "problem",
    "integration",
    "semantics",
    "trust",
    "platform",
    "products",
    "open-source",
    "architecture",
    "contact",
];

/// Upper bound for `list_products` results; hosts must cap their output.
pub const MAX_PRODUCTS: usize = 12;

/// Host profile that describes tools and optional section anchors.
pub trait Profile {
    /// The profile name as used in the manifest `profile` field.
    fn name(&self) -> &'static str;
    /// The tools this profile exposes.
    fn describe_tools(&self) -> Vec<ToolSpec>;
    /// Optional page section anchors (webpage-style hosts).
    fn describe_anchors(&self) -> Vec<String>;
    /// Build a host-facing manifest.
    fn build_manifest(&self, version: &str) -> WebmcpManifest;
}

/// Profile for webpage-style hosts (marketing and company sites).
#[derive(Debug, Clone, Copy, Default)]
pub struct WebpageProfile;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl Profile for WebpageProfile {
    fn name(&self) -> &'static str {
        "webpage"
    }

    fn describe_anchors(&self) -> Vec<String> {
        WEBPAGE_ANCHORS.iter().map(|a| (*a).to_owned()).collect()
    }

    fn describe_tools(&self) -> Vec<ToolSpec> {
        let section_param = object(json!({
            "type": "object",
            "properties": {
                "section": {
                    "type": "string",
                    "description": "Section anchor id",
                    "enum": WEBPAGE_ANCHORS,
                }
            },
            "required": ["section"],
        }));
        let grouped = |id: &str, group: &str, name: &str, description: &str, read_only: bool| {
            let mut spec = ToolSpec::new(id, name, description);
            spec.group = Some(group.to_owned());
            spec.read_only = read_only;
            spec
        };
        let mut go_to = grouped(
            "go_to_section",
            "navigation",
            "Go to section",
            "Scroll or navigate the page to a named section anchor.",
            false,
        );
        go_to.input_schema = section_param.clone();
        let mut get_section = grouped(
            "get_section",
            "content",
            "Get section",
            "Return the text content of a named section.",
            true,
        );
        get_section.input_schema = section_param;
        let mut subscribe = grouped(
            "subscribe_newsletter",
            "consequential",
            "Subscribe newsletter",
            "Subscribe an email address to the host newsletter.",
            false,
        );
        subscribe.consequential = true;
        subscribe.input_schema = object(json!({
            "type": "object",
            "properties": {
                "email": {
                    "type": "string",
                    "format": "email",
                    "description": "Subscriber email address",
                }
            },
            "required": ["email"],
        }));
        vec![
            grouped(
                "list_sections",
                "navigation",
                "List sections",
                "List available page section anchors on this host.",
                true,
            ),
            go_to,
            get_section,
            grouped(
                "get_company_pitch",
                "content",
                "Get company pitch",
                "Return a short company / product pitch summary.",
                true,
            ),
            grouped(
                "list_products",
                "content",
                "List products",
                &format!(
                    "List the published product cards of this page with name, title, status (for example Private Beta) and a short description. Returns at most {MAX_PRODUCTS} entries; no side effects."
                ),
                true,
            ),
            grouped(
                "get_contact",
                "legal_contact",
                "Get contact",
                "Return public contact details for this host.",
                true,
            ),
            grouped(
                "open_legal",
                "legal_contact",
                "Open legal",
                "Open imprint, privacy, or other legal pages.",
                false,
            ),
            subscribe,
            grouped(
                "start_conversation",
                "legal_contact",
                "Start conversation",
                "Start an assisted conversation about this host's content.",
                false,
            ),
        ]
    }

    fn build_manifest(&self, version: &str) -> WebmcpManifest {
        WebmcpManifest {
            profile: self.name().to_owned(),
            version: version.to_owned(),
            tools: self.describe_tools(),
            anchors: self.describe_anchors(),
            notes: vec![
                "Hosts should commit webmcp.manifest.json next to the site root or document its deploy path.".to_owned(),
                "Include {% load webmcp_tags %}{% webmcp_assets %} in base.html.".to_owned(),
                "subscribe_newsletter is consequential and ships enabled false; do not opt in by default.".to_owned(),
            ],
        }
    }
}

/// Names of the profiles built into this crate, sorted.
#[must_use]
pub fn list_profiles() -> Vec<&'static str> {
    vec!["webpage"]
}

/// Look up a built-in profile by name.
///
/// # Errors
///
/// Returns [`Error::UnknownProfile`] for an unknown name.
pub fn get_profile(name: &str) -> Result<Box<dyn Profile>> {
    match name {
        "webpage" => Ok(Box::new(WebpageProfile)),
        other => Err(Error::UnknownProfile {
            name: other.to_owned(),
            known: list_profiles().join(", "),
        }),
    }
}
