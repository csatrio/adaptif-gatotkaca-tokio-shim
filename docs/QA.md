# QA: the decision log

Each entry is a decision with its reason. An entry is added when the decision is made. A decision that changes gets a new
entry, and the old one is removed from here and listed under "Retired decisions" in `CHANGELOG.md` (ids are never
reused, so a gap is a retired id). Rules in `AGENTS.md` cite entries by id.

Only code and design decisions go here: how the code is built, structured or behaves, and why. Repository organisation
(folder layout, moves, tooling set-up) is not logged here; it is recorded in `AGENTS.md`.

| Id | Date | Decision | Why |
|---|---|---|---|
| S1 | 2026-12-29 | The shim targets `tokio` 1.55 with `io-util`, `net`, `rt-multi-thread`, `time`; `tokio-rustls` 0.26 with `ring`; `tokio-util` 0.7 with `rt` (all `default-features = false`) | User decision, 2026-12-29: this is the dependency feature set the shim must serve |
| S2 | 2026-12-29 | The package is named `tokio` at `1.55.1+shim.0` with `publish = false`, and upstream tokio 1.55.1 is vendored verbatim under `vendor/tokio/` with a hash manifest | User decision, 2026-12-29: one drop-in shim crate replaces registry `tokio` through `[patch.crates-io]`; a pinned verbatim base keeps each upstream update a small merge |
| S3 | 2026-12-29 | Extraction emits a `<Name>Impl: Send + Sync` trait with `&self` receivers and a `<Name>` wrapper holding `&'static dyn <Name>Impl`; wrapper methods keep upstream visibility and signatures and delegate inline; generated code names no forbidden dependency; files with generic items are marked `// @overrideable` and listed in `README.md` | User decision, 2026-12-29: the zero-allocation delegating wrapper is the extraction pattern; object-safe traits need `&self`, and generic items would need new bounds so they stay overrideable or are replaced by the trait shim |
| S5 | 2026-12-29 | The repository is a Cargo workspace of three root member crates (`tokio/`, `tokio-util/`, `tokio-rustls/`); `scripts/extract.py generate` produces each from `vendor/<crate>/src`: public braced non-generic structs become `<Name>Impl` traits plus `&'static dyn` wrappers, preserving module paths and generated re-exports; trees are filtered to the target features plus `sync` (requested by `tokio-util`) on Linux; methods needing ungenerated types or forbidden dependencies are skipped and reported; generated code allows `clippy::{module_inception, mut_from_ref, wrong_self_convention}`; each crate's `src/GENERATED.toml` hashes the output and `just check-generated` gates it | User decision, 2026-12-29: each registry crate is replaced by its own path package through `[patch.crates-io]`; the same extraction pattern produces every compiling shim crate from the extraction tools, light and customizable; `&self` trait receivers need the structural clippy allows, and skipped methods are explicit rather than leaking upstream dependencies |
