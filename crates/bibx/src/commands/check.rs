use std::path::Path;
use std::process::ExitCode;

use bibx_core::ops::check::{Diagnostic, DiagnosticKind, check};

use super::{FileArgs, load_quiet};

pub(crate) fn run(args: &FileArgs) -> anyhow::Result<ExitCode> {
    let file = load_quiet(&args.target()?)?;
    Ok(report(&file.path, &check(&file)))
}

/// Print diagnostics the way `bibx check` does and return its exit code.
pub(crate) fn report(path: &Path, diagnostics: &[Diagnostic<'_>]) -> ExitCode {
    let shown = path.display();
    let code = if diagnostics
        .iter()
        .any(|d| matches!(d.kind, DiagnosticKind::Syntax(_)))
    {
        1
    } else if diagnostics.is_empty() {
        0
    } else {
        3
    };
    for diagnostic in diagnostics {
        let location = diagnostic.location;
        let message = match &diagnostic.kind {
            DiagnosticKind::Syntax(message) => message.clone(),
            DiagnosticKind::DuplicatePaper {
                id,
                first_key,
                first,
            } => {
                format!(
                    "`{id}` repeats `{first_key}` (first occurrence at {shown}:{}:{})",
                    first.line, first.column
                )
            }
            DiagnosticKind::KeyCaseConflict {
                key,
                first_key,
                first,
            } => {
                format!(
                    "citation key `{key}` differs only in case from `{first_key}` (first occurrence at {shown}:{}:{})",
                    first.line, first.column
                )
            }
            DiagnosticKind::DuplicateKey { key, first } => {
                format!(
                    "duplicate citation key `{key}` (first occurrence at {shown}:{}:{})",
                    first.line, first.column
                )
            }
        };
        eprintln!(
            "{shown}:{}:{}: error: {message}",
            location.line, location.column
        );
    }
    ExitCode::from(code)
}
