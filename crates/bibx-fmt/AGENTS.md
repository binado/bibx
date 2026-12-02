# AGENTS.md (bibx-fmt)

Rebuilds entry and `@string` spans from `bibx-parser`. Depends only on `bibx-parser`. No `clap`.

- Copy `Comment`, `Preamble`, and `Error` spans. Do not fold case, sort, expand macros, rewrite months or pages, or decode LaTeX.
- Inserted newlines come from the caller. Field values are `Field::raw`.
