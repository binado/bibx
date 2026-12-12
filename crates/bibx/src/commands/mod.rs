pub mod add;
pub mod browse;
pub mod check;
pub mod fmt;
pub mod get;
pub mod list;
mod papers;
pub mod remove;
pub mod search;
pub mod serve;
pub mod show;

use std::io::{self, ErrorKind, IsTerminal, Read, Write};
use std::path::PathBuf;

use anyhow::{Context, bail};
use bibx_arxiv::Query;
use bibx_core::{BibFile, Target, resolve_file};
use clap::{Args, FromArgMatches};

#[derive(Debug, Args)]
pub(crate) struct FileArgs {
    /// BibTeX file to use. Falls back to the only *.bib file in the current directory.
    #[arg(short, long, value_name = "FILE", env = "BIBX_FILE")]
    file: Option<PathBuf>,
}

impl FileArgs {
    /// `file`, or else what a command without a flag would get from the environment,
    /// including clap's usage error for an invalid value.
    fn flag_or_env(file: Option<PathBuf>) -> Result<Self, clap::Error> {
        if file.is_some() {
            return Ok(Self { file });
        }
        let command = Self::augment_args(clap::Command::new("bibx"));
        Self::from_arg_matches(&command.try_get_matches_from(["bibx"])?)
    }

    fn target(&self) -> anyhow::Result<Target> {
        let cwd = std::env::current_dir()?;
        Ok(resolve_file(self.file.as_deref(), &cwd)?)
    }
}

/// Load the file, warning on stderr when malformed entries are being ignored.
pub fn load(target: &Target) -> anyhow::Result<BibFile> {
    let file = load_quiet(target)?;
    warn_skipped(&file);
    Ok(file)
}

fn warn_skipped(file: &BibFile) {
    let skipped = file.skipped();
    if skipped > 0 {
        let plural = if skipped == 1 { "entry" } else { "entries" };
        eprintln!(
            "warning: skipped {skipped} malformed {plural} in {}; run `bibx check` for details",
            file.path.display()
        );
    }
}

/// Like [`load`], but a file that does not exist is `None`.
pub fn load_if_exists(target: &Target) -> anyhow::Result<Option<BibFile>> {
    let file = BibFile::load_if_exists(&target.path)?;
    if let Some(file) = &file {
        warn_skipped(file);
    }
    Ok(file)
}

pub fn load_quiet(target: &Target) -> anyhow::Result<BibFile> {
    Ok(BibFile::load(&target.path)?)
}

fn write_stdout(command: &str, out: impl AsRef<[u8]>) -> anyhow::Result<()> {
    copy_to_stdout(command, out.as_ref())
}

/// Copy `input` to stdout. A closed pipe (`bibx ... | head`) is not an error.
fn copy_to_stdout(command: &str, mut input: impl Read) -> anyhow::Result<()> {
    let mut stdout =
        stdout_writer().with_context(|| format!("opening stdout for {command} output"))?;
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = input.read(&mut buf).context("downloading from arXiv")?;
        let written = if n == 0 {
            stdout.flush()
        } else {
            stdout.write_all(&buf[..n])
        };
        match written {
            Err(err) if err.kind() == ErrorKind::BrokenPipe => return Ok(()),
            Err(err) => {
                return Err(err).with_context(|| format!("writing {command} output to stdout"));
            }
            Ok(()) if n == 0 => return Ok(()),
            Ok(()) => {}
        }
    }
}

/// Browse arXiv results in the terminal, which must be interactive.
fn interactive(query: Query) -> anyhow::Result<()> {
    if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        bail!("the interactive browser needs a terminal");
    }
    bibx_tui::search::run(Some(query))
}

#[cfg(unix)]
fn stdout_writer() -> io::Result<impl Write> {
    use std::os::fd::AsFd;

    // Stdout treats EBADF as success. Writing through a duplicate reports that error.
    let fd = io::stdout().as_fd().try_clone_to_owned()?;
    Ok(std::fs::File::from(fd))
}

#[cfg(not(unix))]
fn stdout_writer() -> io::Result<impl Write> {
    Ok(io::stdout().lock())
}

/// ` <prefix> <file>` when the file was auto-discovered, so a wrong guess is visible.
pub fn named(target: &Target, prefix: &str) -> String {
    if target.auto_discovered {
        format!("{prefix} {}", target.path.display())
    } else {
        String::new()
    }
}
