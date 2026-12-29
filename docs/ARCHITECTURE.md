# Architecture

Status: upstream tokio 1.55.1 is vendored and the extractor generated the crate source under `src/` (50 files for the
target features on Linux); the crate compiles, but runtime behavior and the methods/items the extractor cannot shim
yet are not implemented.

Scope: the entire single crate `tokio` (the package name for `adaptif-gatotkaca-tokio-shim`; `Cargo.toml`, `src/`),
and the vendored upstream snapshot under `vendor/tokio/`. The repository has one language and one crate, so this
document covers all code in the repository.

What this document holds: how the crate is built as it is now, and nothing of how it got there (that is
`CHANGELOG.md`). Update it in the same change as the code it describes. Design decisions go in `QA.md`; crashes, hangs
and surprises go in `GOTCHAS.md`.

## Purpose

`tokio` (package `adaptif-gatotkaca-tokio-shim`) shims `tokio`, `tokio-rustls` and `tokio-util` for the target
dependency feature set in `QA.md` (S1). No shim API is implemented yet.

## Structure

- `Cargo.toml`: the package manifest named `tokio`, the `[lib]` entry and the `[lints]` table.
- `src/`: generated crate source mirroring the vendored tokio module tree for the target dependency features
  (`io-util`, `net`, `rt-multi-thread`, `time`, and `sync` requested transitively by `tokio-util`) on Linux.
  `src/lib.rs` and the module files are generated; `src/GENERATED.toml` records each generated file's hash.
  Generated files contain `<Name>Impl` traits, `<Name>` wrappers holding `&'static dyn <Name>Impl`, `construct`
  constructors and `#[inline]` delegating methods; they preserve `pub use` re-exports that target generated structs.
- `src/examples/extraction.rs`: the hand-written method-extraction example the generator follows.
- `tests/generated_smoke.rs`: checks the core public type paths are exported by the generated crate.
- `vendor/tokio/`: verbatim snapshot of upstream tokio 1.55.1 (`src/`, `Cargo.toml.orig`, `LICENSE`) and
  `MANIFEST.toml` with every file's status and sha256.
- `scripts/vendor.py`: syncs the pinned upstream crate into `vendor/<crate>/`, writes and checks the manifest.
- `scripts/extract.py`: parses vendored files, extracts supported inherent instance methods into a
  `<Name>Impl: Send + Sync` trait with `&self` receivers, and emits a `<Name>` wrapper holding
  `&'static dyn <Name>Impl` with `construct` and delegating methods that preserve upstream visibility and signatures.
  Files with generic items are marked `// @overrideable` and listed in `README.md`, "Overrideable files".
- `scripts/format_hook.sh`: formats one non-vendored `.rs` file with `rustfmt.toml`.
- `Justfile`: build, format, lint, test, vendor and gate recipes.

## Interfaces

The extracted public structs are modules under `tokio`'s upstream paths (`tokio::net::TcpStream`,
`tokio::time::Instant`, `tokio::runtime::Builder`, ...), with the extracted `pub use` re-exports. Each struct's
instance methods live in `<Name>Impl`; the implementor supplies a `&'static dyn <Name>Impl` through
`<Name>::construct`. The generator skips methods whose signatures need types or upstream dependencies it does not
generate and lists them in its report (`just extract-report`, `python3 -I scripts/extract.py generate --report`).

## Data and state

Each generated wrapper holds only `implementation: &'static dyn <Name>Impl`; all other state belongs to the
implementor's type. Generated traits and wrappers are `Send + Sync`; trait methods take `&self` while wrapper methods
keep upstream receivers.

## Dependencies

No dependencies are declared in `Cargo.toml`. The dependency feature set the shim must serve is recorded in `QA.md`
(S1); the crate declares the features `io-util`, `net`, `rt`, `rt-multi-thread`, `sync` and `time` (all empty).

## Build and run

The commands that build and test the crate, through `just`:

- `just build`
- `just check`
- `just test`
- `just vendor-self-test`
- `just check-extract`
- `just generate`
- `just check-generated`
- `just extract-report vendor/tokio/src`
- `just verify`
