# Architecture

Status: scaffold with the upstream tokio source vendored and the extraction tool in place; generated source is not
wired into the crate yet and shim behavior is not implemented.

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
- `src/lib.rs`: the crate root; it currently holds only crate documentation.
- `src/examples/extraction.rs`: the method-extraction example the generator follows.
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

Not defined yet.

## Data and state

Not defined yet.

## Dependencies

No dependencies are declared yet. The dependency feature set the shim must serve is recorded in `QA.md` (S1).

## Build and run

The commands that build and test the crate, through `just`:

- `just build`
- `just check`
- `just test`
- `just vendor-self-test`
- `just check-extract`
- `just extract-report vendor/tokio/src`
- `just verify`
