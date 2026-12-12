# AGENTS.md (rxv-server)

The server behind `bibx serve`. No `clap`, no printing: the CLI prints what `serve` reports through its callback.

- End-to-end tests run `bibx serve` against `rxv_core::testing::MockServer` and live in `crates/bibx/tests/serve.rs`.
