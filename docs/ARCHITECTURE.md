# Architecture

Status: scaffold; the shim is not implemented yet.

Scope: the entire single crate `adaptif-gatotkaca-tokio-shim` (`Cargo.toml`, `src/`). The repository has one language
and one crate, so this document covers all code in the repository.

What this document holds: how the crate is built as it is now, and nothing of how it got there (that is
`CHANGELOG.md`). Update it in the same change as the code it describes. Design decisions go in `QA.md`; crashes, hangs
and surprises go in `GOTCHAS.md`.

## Purpose

`adaptif-gatotkaca-tokio-shim` shims `tokio`, `tokio-rustls` and `tokio-util` for the target dependency feature set in
`QA.md` (S1). No shim API is implemented yet.

## Structure

- `Cargo.toml`: the package manifest, the `[lib]` entry and the `[lints]` table.
- `src/lib.rs`: the crate root; it currently holds only crate documentation.
- `docs/`: the flat repository documents.
- `scripts/format_hook.sh`: formats one `.rs` file with `rustfmt.toml`.
- `Justfile`: build, format, lint, test and gate recipes.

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
- `just verify`
