//! `ais-webmcp` command line: validate and list WebMCP manifests.
//!
//! Exit codes: 0 when every manifest is valid, 1 when a manifest is invalid,
//! 2 when a file cannot be read or parsed (or the arguments are wrong).

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use ais_webmcp::listing::list_manifests;
use ais_webmcp::validate::{exit_code, render, validate_path, Format};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    /// Human readable text (default).
    Text,
    /// One JSON document.
    Json,
}

impl From<OutputFormat> for Format {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Text => Format::Text,
            OutputFormat::Json => Format::Json,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ais-webmcp",
    version,
    about = "Dev/CI client for WebMCP manifests by Alpin Insight Solutions. No live page, no browser control."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate a WebMCP manifest (JSON or YAML) against the shared schema
    Validate {
        /// Manifest paths (.json, .yaml, or .yml).
        #[arg(required = true)]
        manifests: Vec<PathBuf>,
        /// text (default) or json.
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
        /// Additional profile name to accept (repeatable). Built-ins always allowed.
        #[arg(long = "allow-profile", value_parser = profile_argument)]
        allow_profile: Vec<String>,
    },
    /// Print tools from a manifest (read-only; does not register them)
    List {
        /// Manifest paths (.json, .yaml, or .yml).
        #[arg(required = true)]
        manifests: Vec<PathBuf>,
        /// text (default) or json. enabled is null in JSON when the key is omitted.
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
        /// Additional profile name to accept (repeatable). Built-ins always allowed.
        #[arg(long = "allow-profile", value_parser = profile_argument)]
        allow_profile: Vec<String>,
    },
}

fn profile_argument(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        Err("profile must be a non-empty string".to_owned())
    } else {
        Ok(value.to_owned())
    }
}

fn run(cli: Cli) -> Result<(String, i32), ais_webmcp::Error> {
    match cli.command {
        Command::Validate {
            manifests,
            format,
            allow_profile,
        } => {
            let extra: Vec<&str> = allow_profile.iter().map(String::as_str).collect();
            let results = manifests
                .iter()
                .map(|path| validate_path(path, &extra))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((render(&results, format.into()), exit_code(&results)))
        }
        Command::List {
            manifests,
            format,
            allow_profile,
        } => {
            let extra: Vec<&str> = allow_profile.iter().map(String::as_str).collect();
            list_manifests(&manifests, format.into(), &extra)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok((text, code)) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(text.as_bytes()).is_err() {
                return ExitCode::from(2);
            }
            ExitCode::from(u8::try_from(code).unwrap_or(2))
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}
