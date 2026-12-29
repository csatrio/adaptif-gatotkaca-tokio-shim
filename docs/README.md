# docs/

The index of this repository's documents. How they are kept: `AGENTS.md`, "Docs".

This repository has one language (Rust) and four workspace crates (`core/`, `tokio/`, `tokio-util/`, `tokio-rustls/`), so its
documents are flat directly in `docs/` rather than under `docs/<module>/`.

| Document | Holds |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | the workspace's architecture, as built now |
| [QA.md](QA.md) | the decision log: code and design decisions, with their reasons |
| [GOTCHAS.md](GOTCHAS.md) | errors and surprises, each with the invariant that prevents it |
| [TODO.md](TODO.md) | work pending, one item per line with what it waits on |
| [CHANGELOG.md](CHANGELOG.md) | what changed, newest first, and the retired decisions; also the project changelog for tags |
| [NOTES.md](NOTES.md) | anything that fits none of the other five |
