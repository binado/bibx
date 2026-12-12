# AGENTS.md (bibx-tui)

The terminal UI: events, drawing, clipboard and browser handoff. Bibliography operations live in `bibx-core` and arXiv requests in `bibx-arxiv`. No `clap`.

The arXiv browser in `src/search/`, split Elm style:

- `input::on_key` maps a key to an `Action`, and `update::update` turns a `Msg` into state changes and a list of `Effect`s. Both are pure and unit-tested.
- `view::view` draws an `App` and nothing else. Layouts are tested with insta snapshots of a `TestBackend` (`mise run snap` to update them).
- `effect` carries out effects (network, threads, clipboard, browser) and sends replies back as `Msg`s. No state lives there.
