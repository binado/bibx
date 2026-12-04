# bibx-fmt

Rebuilds BibTeX entries and `@string` blocks from [`bibx-parser`](https://crates.io/crates/bibx-parser) spans: one field per line, `{` around every entry, quotes around text values. `@comment`, `@preamble`, and text outside entries stay byte for byte; `%` comments inside an entry are kept on their own indented lines.

The API is not stable: it exists to serve bibx and may change in any release, so depend on it only with an exact version (`=x.y.z`).

MSRV is Rust 1.88. Licensed under MIT.
