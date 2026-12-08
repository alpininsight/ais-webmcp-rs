//! # ais-webmcp
//!
//! Rust port of the language-neutral core of the
//! [`ais-webmcp`](https://github.com/alpininsight/ais-webmcp) Python package by
//! Alpin Insight Solutions: load and validate WebMCP tool manifests (JSON or
//! YAML) against the shared manifest JSON Schema and the same semantic rules
//! as the Python validator.
//!
//! ```
//! use ais_webmcp::validate::validate_data;
//! use serde_json::json;
//!
//! let manifest = json!({
//!     "profile": "webpage",
//!     "version": "1",
//!     "tools": [{
//!         "id": "list_sections",
//!         "name": "List sections",
//!         "description": "List available page section anchors.",
//!         "inputSchema": {"type": "object", "properties": {}},
//!         "outputSchema": {"type": "object"},
//!         "annotations": {"readOnlyHint": true}
//!     }]
//! });
//! let result = validate_data(&manifest, "<memory>", &[]).unwrap();
//! assert!(result.ok);
//! ```
//!
//! ## Modules
//!
//! * [`validate`]: [`validate::validate_data`], [`validate::validate_path`],
//!   result, issue and finding types, text and JSON reports, exit codes.
//! * [`manifest`]: typed [`manifest::Manifest`] / [`manifest::Tool`] and the
//!   authoring types [`manifest::ToolSpec`] / [`manifest::WebmcpManifest`].
//! * [`profiles`]: the built-in `webpage` profile.
//! * [`listing`]: read-only tool listing of a valid manifest.
//! * [`schema`]: the embedded manifest JSON Schema.
//!
//! The browser runtime (`register.js`) and the Python scaffolding, `doctor`,
//! `diff` and `export` commands are not part of this crate yet.

pub mod error;
pub mod listing;
pub mod manifest;
pub mod profiles;
pub mod schema;
pub mod validate;

pub use error::{Error, Result};
