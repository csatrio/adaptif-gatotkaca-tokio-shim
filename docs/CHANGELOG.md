# CHANGELOG

Every change a tag or release carries, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
with the version as the git tag. An entry is written before the tag is created (`AGENTS.md`, "Rules"), in the same
commit as the change it describes. Because the repository has one crate and flat documents, this file holds both the
crate's history and the project changelog for tags.

## [Unreleased]

### Added

- Repository setup: Rust crate scaffold (`Cargo.toml`, `src/lib.rs`), `Justfile` gate, `rustfmt.toml`,
  `rust-toolchain.toml`, `scripts/format_hook.sh`, root `AGENTS.md` and `CLAUDE.md`, and the flat documents under
  `docs/`.
- The crate package is named `tokio` at `1.55.1+shim.0`, `publish = false`, with Rust edition 2021.
- `scripts/vendor.py` vendors pinned upstream crates verbatim into `vendor/<crate>/` with a `MANIFEST.toml` hash
  manifest; `tokio` 1.55.1 is vendored (386 files) and `just check-vendor` gates it.
- `src/examples/extraction.rs`: method extraction pattern using `&'static dyn Trait` (no per-struct heap allocation)
  and a delegation macro.
- `AGENTS.md`: generated structs and the crate manifest carry no dependency on tokio crates, TLS providers or upstream
  implementation-detail crates; extracted structs and traits replace them.

## Retired decisions

None yet.
