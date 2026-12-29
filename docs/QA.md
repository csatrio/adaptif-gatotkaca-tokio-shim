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
| S6 | 2026-12-29 | `vendor/` is git-ignored and untracked; `scripts/vendor.py sync` creates `vendor/` when missing and reconstructs the pinned crates from the versions and features in the script; `just vendor-sync` without a crate syncs all three; the extractor and vendor check report a missing vendored source instead of generating from an empty tree | User decision, 2026-12-29: keep the repository small by not tracking upstream snapshots; the pinned table in `scripts/vendor.py` is the source of truth |
| S7 | 2026-12-29 | Generation runs in advanced mode for `tokio-rustls` and legacy mode for `tokio` and `tokio-util`: advanced mode shims public generic and tuple structs, generic inherent methods, trait impls and top-level functions, emitting non-generic `<Name>Impl` traits with erased method/struct type parameters (`ErasedValue`, callback adapters, `dyn Any` downcasts), `PhantomData` on generic wrappers, compiling trait-impl stubs on wrappers, and local placeholder types/traits for unresolved upstream signature types; wrapper/trait-impl/free-function signatures match upstream; legacy crates keep non-generic extraction and `// @overrideable` files; `tokio-rustls/src/client.rs` extracts all 32 upstream functions (15 inherent methods, 16 trait-impl methods and 1 free function) | User decision, 2026-12-29: generics are shimmed too and every method of the original `client.rs` must appear in the extraction with matching signatures; object-safe trait objects cannot hold generic methods, so erasure and placeholders keep the crate dependency-free while preserving the wrapper API |
| S8 | 2026-12-29 | Methods reported skipped by the extractor are handled manually in the shim crates rather than by extending the extractor for individual cases; the extractor report is the working list | User decision, 2026-12-29: skipped methods are done manually and the workflow is recorded in `README.md` |
