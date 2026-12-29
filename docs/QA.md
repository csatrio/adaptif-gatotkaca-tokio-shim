# QA: the decision log

Each entry is a decision with its reason. An entry is added when the decision is made. A decision that changes gets a new
entry, and the old one is removed from here and listed under "Retired decisions" in `CHANGELOG.md` (ids are never
reused, so a gap is a retired id). Rules in `AGENTS.md` cite entries by id.

Only code and design decisions go here: how the code is built, structured or behaves, and why. Repository organisation
(folder layout, moves, tooling set-up) is not logged here; it is recorded in `AGENTS.md`.

| Id | Date | Decision | Why |
|---|---|---|---|
| S1 | 2026-12-29 | The shim targets `tokio` 1.55 with `io-util`, `net`, `rt-multi-thread`, `time`; `tokio-rustls` 0.26 with `ring`; `tokio-util` 0.7 with `rt` (all `default-features = false`) | User decision, 2026-12-29: this is the dependency feature set the shim must serve |
