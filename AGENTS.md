# AGENTS.md

Repo-wide guidance for AI agents. Crate-specific rules live in `crates/<crate>/AGENTS.md`.

- Commits must follow Conventional Commits.
- Keep `README.md` examples and tables in sync with CLI changes. Keep the README and comments concise: detail belongs in `--help`, rustdoc and tests.
- Don't use code comments to enforce invariance or patterns. Those should be manifested in the code design.
- Never re-serialize the user's `.bib` file (`fmt` rebuilds entry and `@string` spans only): other edits are byte-range splices.
- Downloads are saved byte for byte as arXiv serves them, through a temporary file, and never overwrite without `--force`.
- Each CLI is thin: logic lives in a library crate with no `clap`. Data goes to stdout, messages to stderr.

## Commands

MSRV is Rust 1.88.

```bash
mise run ci                                # format-check + lint + test + build + doc
mise run bless                             # rewrite expected output in bibx Markdown fixtures (MDTEST_UPDATE=1)
mise run snap                              # rewrite rxv, rxv-tui and zocl snapshots (INSTA_UPDATE=always)
cargo test -p bibx-parser                  # parity, recovery and round-trip tests
cargo test --workspace --all-features -- --ignored   # live INSPIRE and arXiv tests (network)
```

## Crates

- `crates/bibx-parser/`: Lossless BibTeX parser with spans. No runtime dependencies.
- `crates/bibx-fmt/`: Rebuilds entry and `@string` spans. Depends only on `bibx-parser`.
- `crates/bibx-core/`: Model, identifiers, file discovery, providers, operations. No `clap`.
- `crates/bibx-tui/`: The interactive browser launched by `bibx` without a subcommand. No `clap`.
- `crates/bibx/`: The bibx CLI. Thin.
- `crates/rxv-core/`: arXiv identifiers, metadata, downloads and the request scheduler; shared by rxv and `bibx search`/`get`. No `clap`.
- `crates/rxv-server/`: The local JSON API and MCP server behind `bibx serve`. No `clap`.
- `crates/rxv-tui/`: The interactive arXiv browser behind plain `rxv` and `-i` (the `tui` feature of `rxv`).
- `crates/rxv/`: The rxv CLI. Thin.
- `crates/zotero-client/`: Zotero Desktop local API requests, types and errors.
- `crates/zotero-cli/`: The zocl CLI (binary `zocl`). Thin.
- `crates/mdtest/`: Markdown fixture harness (`bibx-mdtest`, dev-only, not published).
