mod cli;
mod commands;

use std::process::ExitCode;

use bibx_core::Error;
use bibx_core::arxiv::PullError;
use clap::Parser;

use cli::{Cli, Command};

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.cmd {
        None => commands::browse::run(cli.file),
        Some(Command::Add(args)) => commands::add::run(&args),
        Some(Command::Remove(args)) => commands::remove::run(&args),
        Some(Command::List(args)) => commands::list::run(args),
        Some(Command::Show(args)) => commands::show::run(&args),
        Some(Command::Check(args)) => return commands::check::run(&args),
        Some(Command::Fmt(args)) => return commands::fmt::run(&args),
        Some(Command::Search(args)) => commands::search::run(args),
        Some(Command::Get(args)) => commands::get::run(&args),
        Some(Command::Serve) => commands::serve::run(),
    }?;
    Ok(ExitCode::SUCCESS)
}

fn exit_code(err: &anyhow::Error) -> u8 {
    if let Some(error) = err.downcast_ref::<PullError>() {
        return match error {
            PullError::InvalidMember => 2,
            PullError::Ambiguous(_) => 4,
            _ => 1,
        };
    }
    match err.downcast_ref::<Error>() {
        Some(Error::DuplicateKey(_) | Error::DuplicatePaper { .. }) => 3,
        Some(Error::Ambiguous { .. } | Error::AmbiguousInspire(_)) => 4,
        _ => 1,
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(exit_code(&err))
        }
    }
}
