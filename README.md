# ais-webmcp (Rust)

[![crates.io](https://img.shields.io/crates/v/ais-webmcp.svg)](https://crates.io/crates/ais-webmcp)
[![docs.rs](https://docs.rs/ais-webmcp/badge.svg)](https://docs.rs/ais-webmcp)
[![CI](https://github.com/alpininsight/ais-webmcp-rs/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/alpininsight/ais-webmcp-rs/actions/workflows/ci.yml?query=branch%3Adevelop)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

Rust port of the language-neutral core of
[`ais-webmcp`](https://github.com/alpininsight/ais-webmcp) by Alpin Insight Solutions:
load and validate [WebMCP](https://github.com/webmachinelearning/webmcp) tool manifests
(JSON or YAML) against the shared manifest JSON Schema and the same semantic rules as the
Python validator.

The crate is a **library** (`ais_webmcp`) and a **command line tool** (`ais-webmcp`).
No browser, no live page, no network: the validator never executes tools.

Links: [crates.io](https://crates.io/crates/ais-webmcp) ·
[API docs on docs.rs](https://docs.rs/ais-webmcp) ·
[documentation](https://insight-ui-webmcp.alpininsight.ai/) ·
Python package and CLI: [`ais-webmcp`](https://github.com/alpininsight/ais-webmcp)

## Install

```sh
cargo install ais-webmcp
```

## Command line

```sh
ais-webmcp validate manifest.json manifest.yaml
ais-webmcp validate --format json --allow-profile docs manifest.yaml
ais-webmcp list manifest.json
```

Exit codes (same as the Python CLI): `0` all manifests valid, `1` a manifest is invalid,
`2` a file cannot be read or parsed (or the arguments are wrong).

Reports carry blocking **issues** and advisory **findings** (never fail a manifest):
`missing_output_schema`, `oversized_schema_field` and `hints_not_safety_assurances`.
A missing hint is never a safe default.

## Library

```rust
use ais_webmcp::validate::validate_path;
use std::path::Path;

let result = validate_path(Path::new("manifest.yaml"), &[])?;
if !result.ok {
    for issue in &result.issues {
        eprintln!("{}: {}", issue.path, issue.message);
    }
}
# Ok::<(), ais_webmcp::Error>(())
```

Public API:

- `validate`: `validate_data`, `validate_path`, `load_manifest`, `ValidationResult`,
  `ValidationIssue`, `ValidationFinding`, `exit_code`, `render_text`, `render_json`,
  constants such as `ALLOWED_ANNOTATIONS` and `LIFECYCLE_NOTE`.
- `manifest`: typed `Manifest`, `Tool`, `Annotations` (serde) with `Manifest::load`,
  and the authoring types `ToolSpec` and `WebmcpManifest`.
- `profiles`: the built-in `webpage` profile (`WebpageProfile`, `get_profile`).
- `listing`: read-only tool listing (`list_path`, `list_manifests`).
- `schema`: the embedded manifest JSON Schema (`load_schema`, `builtin_profiles`).

## Scope

Included: manifest schema (embedded, shared with the Python package), validation with the
same semantic rules as `ais_webmcp.validate` (stable ids, schema key aliases, output
schemas, `ALLOWED_ANNOTATIONS`, consequential tools need an explicit `enabled`, hidden and
control characters, soft maxima), the `webpage` profile, `validate` and `list` commands.

Not included yet: the browser runtime (`register.js`, published on npm as
[`@alpininsightsolutions/webmcp`](https://www.npmjs.com/package/@alpininsightsolutions/webmcp)), and the Python commands `init`, `doctor`/`status`,
`diff` and `export`.

Known differences to the Python package: the wording of messages that come from the JSON
Schema library (for example type errors) differs, YAML is parsed by `serde_yaml_ng`
(duplicate keys are an error), and Unicode general categories follow the data of the
`unicode-general-category` crate.

## License

Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
Copyright (c) 2026 Alpin Insight Solutions GmbH & Co. KG.
