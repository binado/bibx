# AGENTS.md (bibx-server)

The server behind `bibx serve`. No `clap`, no printing: the CLI prints what `serve` reports through its callback.

- End-to-end tests run `bibx serve` against `bibx_arxiv::testing::MockServer` and live in `crates/bibx/tests/serve.rs`.
