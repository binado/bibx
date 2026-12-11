# bibx

Terminal tools for the literature loop of a physics paper: find papers on arXiv with `rxv`, keep them in Zotero with `zocl`, and cite them from a clean `.bib` file with `bibx`.

## Installation

```sh
cargo install --path crates/bibx
cargo install --path crates/rxv
cargo install --path crates/rxv --no-default-features   # rxv without the interactive browser
cargo install --path crates/zotero-cli                  # installs zocl
```

## bibx

Inspect, check and edit BibTeX files, and search and fetch papers from arXiv. `bibx search` and `bibx add` are the whole loop: find a paper, then cite it.

### Usage

```sh
bibx                                    # browse the discovered bibliography
bibx -f refs.bib                        # browse a specific file
bibx add arxiv:hep-th/9711200           # fetch from INSPIRE, append to the .bib file, and print the entry
bibx add 2005.12345                     # a bare arXiv id is an eprint
bibx add https://arxiv.org/pdf/hep-th/9711200v2.pdf
bibx add https://inspirehep.net/literature/451647
bibx add doi:10.1103/PhysRevLett.116.061102 --key ligo --dry-run  # preview and report the skipped write on stderr
bibx list --sort year                   # table; --format json for scripts
bibx show Maldacena:1997re              # original entry text, through its closing delimiter
bibx remove Maldacena:1997re            # also eprint:<id>, doi:<doi> and URLs
bibx check -f refs.bib                  # report syntax errors and duplicate keys (case-insensitive), eprints and DOIs
bibx fmt -f refs.bib                    # print with one field per line; `{` entries, quoted values
bibx fmt --inplace                      # rewrite the file instead
bibx fmt --check                        # exit 1 if formatting would change the file
bibx search 'ti:"dark sirens" AND cat:astro-ph.CO'   # arXiv search; --json for scripts
bibx search --feed astro-ph.CO          # a category's latest announcements
bibx search --feed gr-qc -i             # browse the results interactively
bibx get 2005.12345                     # download the PDF to ./2005.12345.pdf and print the path
bibx get hep-th/9711200v2 -t source -o papers/   # source as served (.tar.gz, .gz or .pdf)
bibx get 2005.12345 -t info             # title, authors, dates, abstract; --json for scripts
bibx get 2501.01234v2 -t bib -o references.bib   # the submitted bibliography; --force to overwrite
bibx get 2501.01234v2 -t bib --path tex/refs.bib | less
```

For commands that work with a local bibliography, set the bib file with `-f/--file`, as in `bibx list -f refs.bib`. Without the flag, bibx uses `BIBX_FILE` if set. Leave it unset to discover the only `*.bib` in the current directory. Run `bibx --help` for browser shortcuts and `bibx <command> --help` for command options. The browser, `list`, `show`, `add` and `remove` skip malformed entries and report the count; `bibx check` shows where.

`bibx check` leaves the file untouched and reports findings to stderr with file, line, and column. It exits with code 0 for a clean file, 3 for duplicates alone, 1 for syntax or file errors, and 2 for invalid usage.

### Features

- `add` and `remove` are byte-range splices: the rest of the file stays byte for byte, and line endings (LF or CRLF) are kept
- `fmt` rebuilds each entry and `@string` (one field per line) and copies every other byte
- Identifiers of the form `<kind>:<value>` (key, eprint, doi, inspire), with `arxiv:` as an alias for `eprint:`
- `add`, `show` and `remove` accept an arXiv abstract or PDF URL or an INSPIRE literature record URL, with or without a `url:` prefix; `add` also accepts a bare arXiv id
- `get -t bib` writes the original bibliography bytes to stdout, or atomically to `-o <PATH>` after a successful download, and caches explicitly versioned source bundles in the platform user cache
- `get` saves PDFs and sources byte for byte through a temporary file, and never overwrites without `--force`
- `search -i` opens the arXiv browser described under [rxv](#interactive-browser)
- `add` refuses a duplicate key (case-insensitive), or a paper whose eprint or DOI is already in the file (`--allow-duplicate` overrides the latter); an ambiguous match is refused too, each with its own exit code
- `add` creates a missing file named by `-f` or `BIBX_FILE`; it fetches before reading the file and refuses to write if the file changed or appeared meanwhile
- Lossless parser with spans and per-entry error recovery (`bibx-parser`)

### Caveats

- To edit a bibliography reached through a symbolic link, select the target file directly
- `add` fetches individual entries from INSPIRE
- ADS is not implemented yet; see the [GitHub issues](https://github.com/binado/bibx/issues)
- `list` decodes LaTeX where it can, for the table and for `--sort`; JSON values stay raw (see `bibx list --help`)

## rxv

Fetch papers, sources and metadata from arXiv.

### Usage

```sh
rxv get 2005.12345                      # download the latest PDF to ./2005.12345.pdf and print the path
rxv get hep-th/9711200v2 -t source      # source as served: ./hep-th_9711200v2.tar.gz (or .gz, .pdf)
rxv get arxiv.org/abs/2005.12345 -o papers/   # into a directory; -o FILE also works
rxv get 2005.12345 -o - | zathura -     # stream to stdout
rxv view 2005.12345                     # title, authors, dates, journal, DOI, abstract
rxv view arXiv:2005.12345v2 --json      # stable metadata fields for scripts
rxv view 1602.03837 1706.03762v2 --json  # array in input order
rxv view arxiv.org/html/2005.12345v1    # any arxiv.org paper URL works as the ID
rxv view 2005.12345 --web               # open the abstract page ($BROWSER, else the system default)
rxv search 'cat:cs.LG AND ti:diffusion' # search by category and title
rxv search 'ti:diffusion' --sort-by submitted --sort-order desc
rxv feed cs.LG                         # latest category announcements
rxv feed cs.LG --json                  # announcements as JSON
rxv                                     # interactive browser
rxv feed gr-qc -i                       # browse a feed (also search -i, view -i)
```

IDs are new style (`2005.12345`) or old style (`hep-th/9711200`), optionally versioned (`v2`) or prefixed with `arXiv:`, or arxiv.org URLs (`abs`, `pdf`, `html`, `src`, `e-print` or `format` pages, scheme optional), so a link pasted from the browser works. Unversioned IDs mean the latest version. Run `rxv <command> --help` for options. Exit codes: 0 ok, 1 error, 2 usage.

### Interactive browser

Press `:` to open the full-width command palette. Each row shows the command, its shortcuts, and a description. Type to narrow the list, use `↑`/`↓` to highlight a suggestion (wrapping at the ends), and press `Tab` to complete it. `Enter` runs the typed command and `Esc` closes the palette. `←`/`→` and `Home`/`End` move the cursor in the command or title filter.

| Command | Shortcut | Action |
|---|---|---|
| `search <query>`, `feed <category>`, `view <id>...` | | Load search results, announcements, or specific papers |
| `next-row` / `previous-row` | `j` / `k` | Move the selection, wrapping at the ends |
| `select-down` / `select-up` | `↓` / `↑` | Move the selection |
| `first-row` / `last-row` | `gg` / `G` | Jump to the first or last row |
| `next-tab` | `Tab` | Cycle through Regular, Cross-listings and Replacements in an announcement feed |
| `scroll-down` / `scroll-up` | `Ctrl-d` / `Ctrl-u` | Scroll the abstract |
| `filter` | `/` | Filter titles (`Enter` keeps, `Esc` clears) |
| `download-pdf` | `p` | Download the PDF into the current directory. Run again to show the path. |
| `redownload-pdf` | `P` | Replace an existing file or retry a failed download |
| `copy-id` / `copy-bibtex` | `y` / `b` | Copy the ID or BibTeX entry (OSC 52): INSPIRE's entry, or arXiv's when INSPIRE has no record |
| `open-web` | `w` | Open the abstract page |
| `quit` | `q` / `Ctrl-c` | Quit (asks first while downloads run) |

### Features

- Downloads stream to a temporary file next to the destination and are renamed at the end, so an interrupted download leaves nothing behind
- Existing files are never overwritten without `--force`
- Source is saved byte for byte, with the extension matching its format (gzipped tar bundle, single gzipped file or PDF)
- `view --json` prints a stable set of fields: `id`, `title`, `authors`, `abstract`, `published`, `updated`, `primary_category`, `categories`, `comment`, `journal_ref`, `doi`, `abs_url`, `pdf_url`
- `search` returns up to 50 matches by relevance by default. Set `--limit`, `--sort-by` or `--sort-order` to change the results. Output is an ID and title per row, tab-separated when piped. `--json` has the same fields as `view --json`. Queries use [arXiv query syntax](https://info.arxiv.org/help/api/user-manual.html#51-details-of-query-construction)
- `feed` lists the latest category announcements in arXiv's order, with the versioned ID, title and kind
- `view` fails without printing metadata if any ID is missing. `view --web` takes exactly one ID.
- To cite a paper, use `bibx add arxiv:<id>`: it appends INSPIRE's entry to your `.bib` file

### Local server

The CLI and TUI start a shared metadata server on demand. Background servers exit after 5 idle minutes.

| Command | Action |
| --- | --- |
| `rxv server start` | Ensure a background server is running |
| `rxv server status` | Check server readiness |
| `rxv server stop` | Request graceful shutdown |
| `rxv serve` | Run the server in the foreground without an idle timeout |

Start, status, and foreground serve print the discovery file path when the server is ready. The file holds the loopback address and bearer token.

### Local JSON API

```sh
server=/path/printed/by/rxv/server.json
jq -r '"header = \"Authorization: Bearer \(.token)\""' "$server" |
  curl --config - "http://$(jq -r .address "$server")/v1/feeds/cs.LG"
```

| GET route | Response |
| --- | --- |
| `/v1/papers?ids=1602.03837,hep-th%2F9711200v2` | Paper metadata in requested order |
| `/v1/search?q=cat%3Acs.LG&start=0&limit=50` | One page of papers, with upstream feed and pagination metadata |
| `/v1/feeds/cs.LG` | Latest announcements with feed metadata |

Search also accepts `sort_by` (`relevance`, `submitted`, `updated`) and `sort_order` (`asc` or `desc`), and rejects unknown parameters. All routes require the bearer token. Use `RXV_RUNTIME_DIR` to select a private directory and set it consistently across clients that should share a server.

### MCP

Keep `rxv serve` running in the foreground and configure your MCP client for Streamable HTTP at `http://<address>/mcp` with the header `Authorization: Bearer <token>`. Read both values from the printed `server.json` path. A restarted server has a new token and usually a new address.

If a server is already running, use `rxv server status` to find its discovery file. To switch to foreground mode, run `rxv server stop` and let shutdown finish before running `rxv serve`.

| Tool | Arguments | Result |
| --- | --- | --- |
| `search_papers` | `q`, optional `start`, `limit`, `sort_by`, `sort_order` | A page of search results |
| `get_papers` | `ids` (1 to 100 IDs or URLs) | Paper metadata in request order |
| `list_announcements` | `category` | Latest category announcements |
| `get_paper_pdf` | `id` (ID or URL) | Saved PDF file |
| `get_paper_source` | `id` (ID or URL) | Saved submitted source file |

Downloads are saved byte for byte, up to 20 MiB per file, under `downloads/pdf` and `downloads/src` beside the discovery file (see `RXV_RUNTIME_DIR`). The result is structured content with `path`, `mime_type`, `size_bytes` and `url`; read the file at `path` to use it. Each artifact keeps its own file, so a PDF-only source is distinct from the rendered PDF, and a file already saved for that artifact and ID is returned without downloading again. Source can be a gzipped tar bundle, a gzipped single file, or a PDF. A response in any other format is an error.

Failed calls return the JSON API's `code` and `message`. Errors for an artifact include its direct arXiv URL when the ID is valid.

## zocl

Create items, attach PDFs, search, and look up items in the personal library of Zotero Desktop.

Open Zotero (reads work with the local API; writes need Zotero 10 or newer) and enable “Allow other applications on this computer to communicate with Zotero” in Settings → Advanced.

```sh
zocl items add --help
zocl items add --json < preprint.json
zocl attachments add ITEM_KEY --url https://arxiv.org/pdf/1706.03762 --json
zocl items search "attention" --limit 5 --json
zocl items get ITEM_KEY --json
```

Use the `key` returned by `items add` in the attachment and lookup commands. The CLI reads `ZOTERO_API_URL` (default `http://localhost:23119/api/`) and optional `ZOTERO_API_KEY` from the environment or a local `.env`. Writes prompt for permission in Zotero when a valid local key is unavailable; a key is reused within one command only if you choose to remember the approval. [Zotero local API](https://www.zotero.org/support/dev/web_api/v3/local_api)

## Development

With Rust and [mise](https://mise.jdx.dev/) installed, run `mise install` in your clone to install prek and register the Git pre-commit hook. Prek runs `bibx check` on staged bibliography files outside the test fixture directories. Run `mise run ci` for the full local checks, `mise run snap` to update the insta snapshots, or `mise tasks ls` to list tasks.

`rxv` and `zocl` were developed in separate repositories until December 2026; their history was imported here.

## Acknowledgements

The mdtest harness is copied from [knf](https://github.com/binado/knf); `biblatex` decodes LaTeX for `bibx list` and is the parser's reference in tests, where some of its test files are reused (see `crates/bibx-parser/tests/fixtures/biblatex/ATTRIBUTION`).

## License

MIT, see [LICENSE](LICENSE).
