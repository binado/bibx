# AGENTS.md (bibx-core)

Data model, identifiers, file discovery, providers and operations, built on `bibx-parser`. No `clap`, no printing: operations return plans (`AddPlan`, `RemovePlan`, `FmtPlan`) and the CLI decides what to write.

- `add` and `remove` are byte-range splices of the original source. `fmt` rebuilds entry and `@string` spans; every other byte is copied.
- Providers live behind cargo features (`inspire`) and are tested against saved responses in `tests/fixtures/`.
