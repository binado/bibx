use std::io::{self, Write};
use std::process::ExitCode;

use bibx_core::ops::fmt::fmt;
use bibx_core::write::atomic_write_if_unchanged;
use clap::Args;

use super::check::report;
use super::{FileArgs, load_quiet, write_stdout};

#[derive(Debug, Args)]
pub struct FmtArgs {
    /// Exit 1 if the file would change, and print nothing.
    #[arg(long, conflicts_with = "inplace")]
    check: bool,

    /// Rewrite the file instead of printing to stdout.
    #[arg(short, long)]
    inplace: bool,

    #[command(flatten)]
    file: FileArgs,
}

pub(crate) fn run(args: &FmtArgs) -> anyhow::Result<ExitCode> {
    let file = load_quiet(&args.file.target()?)?;
    let plan = match fmt(&file) {
        Ok(plan) => plan,
        Err(diagnostics) => return Ok(report(&file.path, &diagnostics)),
    };
    if plan.mixed_line_endings {
        eprintln!(
            "{}: mixed line endings; rebuilt entries use the first one found",
            file.path.display()
        );
    }
    if !args.check && !args.inplace {
        write_stdout("fmt", plan.new_src)?;
        return Ok(ExitCode::SUCCESS);
    }
    if !plan.changed {
        return Ok(ExitCode::SUCCESS);
    }
    if args.check {
        eprintln!("{} would be reformatted", file.path.display());
        return Ok(ExitCode::from(1));
    }
    atomic_write_if_unchanged(&file.path, &file.src, plan.new_src.as_bytes())?;
    let _ = writeln!(io::stderr(), "formatted {}", file.path.display());
    Ok(ExitCode::SUCCESS)
}
