use std::fmt::Write as _;
use std::io::ErrorKind;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use bibx_arxiv::{Artifact, Arxiv, Destination, Overwrite, Paper};
use bibx_core::Error;
use bibx_core::arxiv::{ArxivId, parse_id};
use bibx_core::write::{atomic_create, atomic_write};
use clap::{Args, ValueEnum};

use super::{copy_to_stdout, write_stdout};

/// Above this many authors, `-t info` shows the first few and a count.
const MAX_AUTHORS: usize = 10;
const SHOWN_AUTHORS: usize = 3;

/// Download a paper's PDF or source, extract its submitted bibliography, or show its metadata.
///
/// The ID is a new-style (2005.12345) or old-style (hep-th/9711200) arXiv identifier,
/// optionally versioned or prefixed with `arxiv:` or `eprint:`, or an arxiv.org URL.
/// Unversioned IDs refer to the latest version.
///
/// `pdf` and `source` are saved in the current directory, or at `-o`, as arXiv serves
/// them: `<id>.pdf`, or for source `<id>.tar.gz`, `<id>.gz` or `<id>.pdf` depending on
/// the format. In old-style IDs, `/` becomes `_`. Stdout receives the saved path.
///
/// `bib` writes the `.bib` file from the paper's source, byte for byte, to stdout or
/// `-o`. If there are several, their paths are listed on stderr and the command exits
/// with code 4; choose one with `--path`. Explicitly versioned sources are cached in
/// the platform user cache.
///
/// `info` prints the title, authors and abstract, or with `--json` all metadata.
///
/// Downloads go through a temporary file, and an existing file is not overwritten
/// unless `--force` is given.
#[derive(Debug, Args)]
pub struct GetArgs {
    /// arXiv ID or URL, e.g. `2005.12345`, `hep-th/9711200v2` or `https://arxiv.org/abs/2005.12345`.
    #[arg(value_name = "ARXIV_ID", value_parser = parse_id)]
    id: ArxivId,

    /// What to get.
    #[arg(short = 't', long = "type", value_name = "TYPE", value_enum, default_value_t = Kind::Pdf)]
    kind: Kind,

    /// Where to save: a file, an existing directory (pdf and source), or `-` for stdout.
    #[arg(short, long, value_name = "PATH")]
    output: Option<PathBuf>,

    /// Overwrite an existing file.
    #[arg(long)]
    force: bool,

    /// With `-t bib`, select a .bib by its archive-relative path, using / separators.
    #[arg(long, value_name = "MEMBER")]
    path: Option<PathBuf>,

    /// With `-t info`, print the metadata as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    Pdf,
    Source,
    Bib,
    Info,
}

impl GetArgs {
    /// Flags that only make sense for some types, as clap cannot express that.
    fn check(&self) -> Result<(), clap::Error> {
        let misuse = match self.kind {
            Kind::Info if self.output.is_some() || self.force => {
                Some("-o and --force do not apply to -t info")
            }
            kind if kind != Kind::Bib && self.path.is_some() => {
                Some("--path only applies to -t bib")
            }
            kind if kind != Kind::Info && self.json => Some("--json only applies to -t info"),
            _ => None,
        };
        match misuse {
            Some(message) => Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                format!("{message}\n"),
            )),
            None => Ok(()),
        }
    }
}

pub fn run(args: &GetArgs) -> anyhow::Result<()> {
    if let Err(err) = args.check() {
        err.exit();
    }
    match args.kind {
        Kind::Pdf => download(args, Artifact::Pdf),
        Kind::Source => download(args, Artifact::Source),
        Kind::Bib => bibliography(args),
        Kind::Info => info(&args.id, args.json),
    }
}

fn download(args: &GetArgs, artifact: Artifact) -> anyhow::Result<()> {
    let dest = match &args.output {
        Some(path) if path == Path::new("-") => {
            return copy_to_stdout("get", Arxiv::new().download(&args.id, artifact)?);
        }
        Some(path) if path.is_dir() => Destination::Dir(path.clone()),
        Some(path) => Destination::File(path.clone()),
        None => Destination::Dir(PathBuf::new()),
    };
    let overwrite = if args.force {
        Overwrite::Replace
    } else {
        Overwrite::Never
    };
    match Arxiv::new().save(&args.id, artifact, &dest, overwrite, |_| {
        ControlFlow::Continue(())
    }) {
        Ok(path) => write_stdout("get", format!("{}\n", path.display())),
        Err(bibx_arxiv::Error::Exists(path)) => Err(exists(&path)),
        Err(err) => Err(err.into()),
    }
}

fn bibliography(args: &GetArgs) -> anyhow::Result<()> {
    let output = args
        .output
        .as_deref()
        .filter(|path| *path != Path::new("-"));
    if let Some(output) = output.filter(|_| !args.force)
        && output.symlink_metadata().is_ok()
    {
        return Err(exists(output));
    }
    let bytes = bibx_core::arxiv::Arxiv::new().pull(&args.id, args.path.as_deref())?;
    let Some(output) = output else {
        return write_stdout("get", bytes);
    };
    if args.force {
        atomic_write(output, &bytes)?;
    } else {
        atomic_create(output, &bytes).map_err(|err| match err {
            Error::Io { source, .. } if source.kind() == ErrorKind::AlreadyExists => exists(output),
            err => err.into(),
        })?;
    }
    eprintln!("wrote {}", output.display());
    Ok(())
}

fn exists(path: &Path) -> anyhow::Error {
    anyhow::anyhow!(
        "{} already exists; pass --force to overwrite",
        path.display()
    )
}

fn info(id: &ArxivId, json: bool) -> anyhow::Result<()> {
    let papers = Arxiv::new().papers(std::slice::from_ref(id))?;
    let paper = papers.first().expect("one paper per requested id");
    let out = if json {
        serde_json::to_string_pretty(paper)? + "\n"
    } else {
        render(paper)
    };
    write_stdout("get", out)
}

fn render(paper: &Paper) -> String {
    let mut out = format!("{}\n{}\n", paper.title, authors(&paper.authors));
    let _ = write!(out, "arXiv:{}", paper.id.as_str());
    if let Some(category) = &paper.primary_category {
        let _ = write!(out, " [{category}]");
    }
    let (published, updated) = (paper.published.date(), paper.updated.date());
    let _ = write!(out, " {published}");
    if updated != published {
        let _ = write!(out, ", updated {updated}");
    }
    out.push('\n');
    for (label, value) in [
        ("Journal", &paper.journal_ref),
        ("DOI", &paper.doi),
        ("Comments", &paper.comment),
    ] {
        if let Some(value) = value {
            let _ = writeln!(out, "{label}: {value}");
        }
    }
    let _ = writeln!(out, "\n{}", paper.summary);
    out
}

fn authors(authors: &[String]) -> String {
    if authors.len() > MAX_AUTHORS {
        format!(
            "{} et al. ({} authors)",
            authors[..SHOWN_AUTHORS].join(", "),
            authors.len()
        )
    } else {
        authors.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_author_lists_are_abridged() {
        let names: Vec<String> = (1..=11).map(|i| format!("A{i}")).collect();
        assert_eq!(authors(&names[..2]), "A1, A2");
        assert_eq!(authors(&names[..10]).matches(", ").count(), 9);
        assert_eq!(authors(&names), "A1, A2, A3 et al. (11 authors)");
    }
}
