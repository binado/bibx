use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::commands::FileArgs;
use crate::commands::add::AddArgs;
use crate::commands::fmt::FmtArgs;
use crate::commands::get::GetArgs;
use crate::commands::list::ListArgs;
use crate::commands::remove::RemoveArgs;
use crate::commands::search::SearchArgs;
use crate::commands::show::ShowArgs;

/// Manage BibTeX files, and search and fetch papers from arXiv.
///
/// With no subcommand, browse the bibliography in an interactive terminal.
/// Move with Up/Down or j/k, jump with gg or G, and press / to filter by title,
/// author, or key. Press s to choose a sort field, and d in the sort menu to
/// toggle ascending or descending. Enter applies a filter or sort and Esc cancels it.
///
/// In the list, y copies the citation key, Y copies the full BibTeX entry, and
/// Enter copies the key and exits. Press a to open arXiv, i to open INSPIRE, or
/// q to quit. For an entry with an arXiv id but no INSPIRE record URL, i looks up the
/// record in the background. If that fails, it opens a search and shows the reason.
/// Ctrl+C exits from any mode. Clipboard support on Linux uses
/// wl-copy (wl-clipboard) on Wayland or xclip on X11.
///
/// Commands that use a local bibliography choose the file from `-f/--file`, then the
/// `BIBX_FILE` environment variable, then the only `*.bib` file in the current directory.
/// Edits are applied in place as small diffs.
///
/// Data goes to stdout and messages to stderr. Exit codes: 0 ok, 1 error, 2 usage,
/// 3 duplicate (key, eprint or DOI), 4 ambiguous match.
#[derive(Debug, Parser)]
#[command(name = "bibx", version, about, args_conflicts_with_subcommands = true)]
pub struct Cli {
    /// BibTeX file to browse. Defaults to `BIBX_FILE` or the only *.bib in the current directory.
    #[arg(short, long, value_name = "FILE")]
    pub file: Option<PathBuf>,

    #[command(subcommand)]
    pub cmd: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Fetch an entry from a provider and append it to the bib file.
    ///
    /// The identifier is `<kind>:<value>` with kind `eprint` (also `arxiv`), `doi` or
    /// `inspire` (a record id or a texkey). A bare arXiv id is an eprint, and arXiv abstract
    /// or PDF links and INSPIRE literature links are recognized, with or without `url:`.
    /// Examples are `2005.12345`, `https://arxiv.org/abs/2005.12345` and
    /// `https://inspirehep.net/literature/451647`.
    ///
    /// The entry is appended as received, with an optional citation key override via
    /// `--key`. A missing file named by `-f` or `BIBX_FILE` is created. If the key already
    /// exists in the file (ignoring case), or an entry there has the same eprint or DOI,
    /// nothing is written and the command exits with code 3; `--allow-duplicate` adds a
    /// repeated paper anyway.
    Add(AddArgs),
    /// Delete one entry from the bib file.
    Remove(RemoveArgs),
    /// List the entries of the bib file.
    List(ListArgs),
    /// Print one entry as stored in the bib file.
    Show(ShowArgs),
    /// Check the bib file for syntax errors and duplicate citation keys, eprints and DOIs.
    ///
    /// Keys that differ only in case count as duplicates. Reports all findings on stderr
    /// without editing the file. Exits with code 0 for a clean file, 3 for duplicates alone,
    /// 1 for syntax or file errors, and 2 for invalid usage.
    Check(FileArgs),
    /// Print the file with each entry and `@string` on one field per line.
    ///
    /// Field order and spelling stay as they are. Entries use `{`, and text values
    /// use quotes. Comments, preambles and the rest of the file are copied. Nothing is
    /// written unless `--inplace` is given. `--check` prints nothing and exits 1 if the
    /// file would change. A syntax error prints diagnostics, exits 1 and leaves the
    /// file untouched.
    Fmt(FmtArgs),
    Search(SearchArgs),
    Get(GetArgs),
    /// Serve arXiv over an authenticated local JSON API and MCP.
    ///
    /// The server listens on a new loopback address and publishes it with a new bearer
    /// token in a user-private server.json, whose path is printed on stderr. Set
    /// `BIBX_RUNTIME_DIR` to choose its directory. Only one server runs at a time.
    ///
    /// MCP clients use Streamable HTTP at /mcp with the same bearer token as the JSON API
    /// at /v1. Requests with an Origin header, as browsers send, are refused. MCP downloads
    /// are saved in a downloads directory beside server.json.
    ///
    /// An interrupt, termination or hangup signal stops the server once open connections
    /// finish. A second one stops it without waiting.
    Serve,
}
