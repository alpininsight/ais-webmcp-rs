# Changelog

## 0.0.2 (unreleased)

- Crate version set to `0.0.2`, the GitVersion release version for the next release.

## 0.0.1 (2026-12-08)

- First version: Rust port of the manifest core of the Python package `ais-webmcp`.
- Embedded manifest JSON Schema (draft 2020-12), shared with the Python package.
- `validate` module with the same semantic rules as `ais_webmcp.validate`:
  schema key aliases, output schemas, `ALLOWED_ANNOTATIONS`, explicit `enabled` for
  consequential tools, hidden and control characters, duplicate ids, soft maxima and the
  advisory findings `missing_output_schema`, `oversized_schema_field` and
  `hints_not_safety_assurances`.
- Typed `Manifest`, `Tool` and `Annotations` (serde), authoring types `ToolSpec` and
  `WebmcpManifest`, and the `webpage` profile.
- Command line `ais-webmcp validate` and `ais-webmcp list` for JSON and YAML manifests.
- Not included: browser runtime, `init`, `doctor`, `diff`, `export`.
