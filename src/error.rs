//! Error type for fallible operations of this crate.

use crate::validate::ValidationResult;

/// Errors returned by the typed loading and profile APIs.
///
/// Validation problems in a manifest are *not* errors of the validator itself:
/// [`crate::validate::validate_data`] reports them in a
/// [`ValidationResult`]. This type covers misuse and failures to load a
/// manifest into the typed model.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An extra profile name given to the validator was empty.
    #[error("allow-profile values must be non-empty strings")]
    EmptyProfileName,
    /// A profile name is not registered in this crate.
    #[error("Unknown WebMCP profile {name:?}. Known: {known}")]
    UnknownProfile {
        /// The requested name.
        name: String,
        /// Comma separated list of known profile names.
        known: String,
    },
    /// The manifest failed validation (or could not be read). The full report
    /// is attached.
    #[error("manifest is not valid: {}", .0.source)]
    Invalid(Box<ValidationResult>),
    /// The embedded manifest schema is broken. This indicates a bug.
    #[error("embedded manifest schema is invalid: {0}")]
    Schema(String),
    /// A typed (de)serialization step failed.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
