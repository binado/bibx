# bibx-tui

The bibliography browser opens when you run [`bibx`](https://crates.io/crates/bibx) without a subcommand. Keys and clipboard requirements are listed in `bibx --help`.

Run `bibx search -i` for the arXiv browser with a paper list, a detail panel, and a Vim-style command palette. See the [bibx README](https://github.com/binado/bibx#arxiv-browser) for commands and shortcuts.

The API is not stable: it exists to serve the CLI and may change in any release, so depend on it only with an exact version (`=x.y.z`).

MSRV is Rust 1.88. Licensed under MIT.
