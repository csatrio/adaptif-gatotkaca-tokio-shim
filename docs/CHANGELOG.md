# CHANGELOG

Every change a tag or release carries, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
with the version as the git tag. An entry is written before the tag is created (`AGENTS.md`, "Rules"), in the same
commit as the change it describes. Because the repository is one Cargo workspace with flat documents, this file holds
both the workspace's history and the project changelog for tags.

## [Unreleased]

## [v2.1.0] - 2026-12-30

Of a bug hunt. A runtime that was written for v2.0.0 compiles unchanged.

### Added

- `NetImpl::listen_tcp_nodelay`, which a runtime may have. `TcpSocket::listen` calls it after `set_nodelay(true)`; the option was dropped without a word.

### Fixed

- `core/`: `mpsc::Sender::send` returned `Ok` for a value that nobody would receive, if the receiver was dropped after there was room again and before the sender ran. So did
  `Semaphore::acquire` of a semaphore that was closed in between.
- `core/`: `UdpSocket::try_io` said `WouldBlock` for ever if nobody awaited the socket, also to a loop that tried again and again. It now runs the operation, at the price of a system call.
- `core/`: `blocking_lock` and the like waited for ever in a task whose budget was used up.

### Changed

- `core/`: calls that tokio refuses with a panic are refused here, too: `spawn_local` on a runtime that is not a `LocalRuntime`, or from another thread than the one that made it, whose task
  panicked later and elsewhere; and `block_in_place` in the `block_on` of a runtime of one thread.

## [v2.0.0] - 2026-12-30

### Added

- `core/`: tokio's macros `select!`, `join!`, `try_join!`, `#[main]` and `#[test]` by the new feature `macros`, and `task_local!` with `task::LocalKey` and `task::futures` by `rt`
  (`docs/QA.md`, S14). `tokio!` exports them if the crate that calls it declares `macros`.
- `core/`: `runtime::LocalOptions` and `Builder::build_local`, which `flavor = "local"` calls.
- `just check-core` fails if the workspace has another `syn` than 3.
- `tokio-util/` and `tokio-rustls/` work: upstream's code, on whichever package is named `tokio` (`docs/QA.md`, S15). They declare all features of upstream's.
- `tokio-rustls/`: the traits of `source`, with which another TLS library than rustls serves the streams (S16); `TlsConnector::with_config` and `TlsAcceptor::with_config`.
- `core/`, all as tokio's: `sync::{Mutex, RwLock, OnceCell, broadcast}`, the whole of `watch`, `SemaphorePermit` with `merge` and `split`; `fs` for writing, folders and
  `OpenOptions`; `task::{JoinSet, coop::cooperative}`; `Handle::block_on`; `bind` of `TcpListener`, `UnixListener` and `UdpSocket`, `poll_accept`, `UdpSocket::{poll_recv_from,
  poll_send_to}`, `TcpListener::{ttl, set_ttl}`; `TcpSocket::set_nodelay`, and `connect` of a new `TcpSocket`; `AsFd` and `AsSocket` of the sockets; `len`, `is_empty`,
  `is_closed`, `capacity` and `max_capacity` of `mpsc`; `is_empty` and `is_terminated` of `oneshot`; `Builder::{enable_io, enable_time}`.

### Changed

- `core/`: the feature `rt` depends on `pin-project-lite`.
- **Breaking** for a runtime: `CoopImpl::may_block`, `HandleImpl::{block_on, spawn_mandatory_blocking}`, `NetImpl::open_tcp`, `poll_accept` of both listeners, `ttl` and `set_ttl` of `TcpListenerImpl` and
  `UdpSocketImpl::poll_writable` are new and required, and sockets have to be `AsFd` or `AsSocket`. `FsImpl` is gone (S17).
- `scripts/copies.py` was `scripts/core.py`, and checks all three crates (`just check-copies`).

### Fixed

- `core/`: a task without a budget lost its place in the queue of a `Semaphore`, and with it that of a lock.
- `core/`: the future of `TcpStream::connect` and the like borrowed the address, and was not `Send` for one that is not `Sync`.

### Removed

- The generated skeletons in `tokio-util/` and `tokio-rustls/`, with `just generate`, `check-generated` and `overrideable-list`.
- The generator itself: `scripts/extract.py` with its example, `just check-extract` and `just extract-report`. Nothing here is generated any more (S15).
- The generated package `tokio` (`tokio/`), a skeleton without behavior: a runtime brings the package of that name, on `core/` (`docs/QA.md`, S13). Whoever patched `tokio` to this repository patches it to the runtime's crate.

## [v1.1.0] - 2026-12-29

### Added

- `core/`, the package `adaptif-gatotkaca-tokio-shim`: tokio's API without a runtime, with the traits a runtime implements and the macro `tokio!` that writes tokio's
  modules on it (`docs/QA.md`, S9 to S12). `io`, `sync` and the rest come from the shim of adaptif-gatotkaca-snap, which implements these traits now.
- `scripts/core.py` and `just check-core`, in `just check`: tokio's files in `core/` are those of `vendor/tokio`, and every feature alone is free of warnings.

### Changed

- `just test` runs with all features.

## [v1.0.0] - 2026-12-29

### Added

- License and copyright: the workspace is licensed under MIT OR Apache-2.0 (`LICENSE-APACHE`, `LICENSE-MIT`), with the
  copyright notice `Copyright © 2026 PT Adaptif Sinergi Dinamis (<https://adaptif.co.id/>)`, upstream notices in
  `NOTICE`, and author/license/homepage metadata in the workspace and member manifests; `README.md` has a License
  section.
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
- `scripts/extract.py`: extracts supported inherent instance methods from vendored structs into `<Name>Impl` traits
  and zero-allocation `&'static dyn` delegating wrappers, reports unsupported methods, guards generated code against
  forbidden dependencies, and marks files with generic items `@overrideable`; `just check-extract` runs its rustc
  compile-and-run self-test in the gate.
- `README.md`: "Overrideable files" list generated by `just overrideable-list` (166 tokio files with generic items).
- `scripts/extract.py generate` produces the `tokio` crate source under `src/` (50 files): public non-generic structs
  become `<Name>Impl` traits and zero-allocation `&'static dyn` wrappers, with module tree, generated re-exports,
  auto std imports, rustfmt formatting and `src/GENERATED.toml`; filtered to `io-util`, `net`, `rt-multi-thread`,
  `time` plus `sync` on Linux. 352 methods reported skipped; `just generate` and `just check-generated` added, and
  `just check-generated` is in `just check`.
- `tests/generated_smoke.rs`: verifies the generated crate exports its core public types.
- `Cargo.toml`: declares empty features `io-util`, `net`, `rt`, `rt-multi-thread`, `sync`, `time`.
- `.gitignore`: ignores Python caches and environments.
- Cargo workspace at the repository root with three member crates: `tokio/` (the existing crate moved from the root
  `Cargo.toml`, `src/` and `tests/`), `tokio-util/` (`0.7.20+shim.0`) and `tokio-rustls/` (`0.26.6+shim.0`), sharing
  `[workspace.package]` and `[workspace.lints]`.
- Upstream `tokio-util` 0.7.20 and `tokio-rustls` 0.26.6 vendored verbatim under `vendor/tokio-util/` and
  `vendor/tokio-rustls/` (`scripts/vendor.py` `CRATES` entries, `just check-vendor` covers all three).
- `scripts/extract.py` generates all three crates into their member directories for the target features on Linux:
  `tokio-util/src/lib.rs`, `sync/`, `task/` (8 files; 37 methods skipped) and `tokio-rustls/src/lib.rs`, `client.rs`,
  `server.rs` (3 files; 8 methods skipped), with crate-root public re-exports preserved (`tokio_rustls::TlsConnector`,
  `tokio_rustls::TlsAcceptor`). `just generate` and `just check-generated` cover all three crates.
- `tokio-util/tests/generated_smoke.rs` and `tokio-rustls/tests/generated_smoke.rs` check the new crates' public type
  paths.
- `README.md` patch table shows the three path packages; the Overrideable files list now covers generated files of all
  three crates (26 files) and only files the extractor actually emits.

### Changed

- `README.md` documents each shim crate's Cargo features and generated surface, Git/path patching and why crates.io
  cannot provide drop-in transitive replacement, implementing the `<Name>Impl` traits with examples, the
  `tokio-rustls` erasure/placeholder/stub details, skipped methods and current limitations.
- `README.md` and `docs/TODO.md` record that methods reported skipped by the extractor are handled manually rather than
  by extending the extractor (`docs/QA.md`, S8).
- `scripts/extract.py` advanced extraction mode for `tokio-rustls`: public generic and tuple structs, generic
  inherent methods, trait impls and top-level functions are parsed; generic methods use erased dispatch
  (`ErasedValue`, erased callback adapters) and struct type parameters use `dyn Any`/`PhantomData`; unresolved
  upstream signature types and traits get local placeholder definitions. `tokio-rustls/src/client.rs` now contains all
  32 upstream functions (15 inherent methods, 16 trait-impl methods, 1 free function; previously only `early_data` was
  extracted), with wrapper, trait-impl and free-function signatures matching the original; `server.rs` extracts 29 of
  32 (`new`, `from_parts` associated functions and `ClientHello` inline rustls path remain skipped). The extractor
  self-test also checks advanced generic shimming.
- `tokio/src/examples/extraction.rs` remains the hand-written `&'static dyn` reference; `tokio` and `tokio-util`
  generated sources are unchanged by the advanced mode.
- `vendor/` is git-ignored and no longer tracked (458 files removed from git); `scripts/vendor.py sync` creates the
  `vendor/` directory when missing, `just vendor-sync` without a crate syncs all three pinned crates, and the
  extractor reports a missing vendored source instead of generating from an empty tree.
- The repository root is a virtual workspace manifest; the `tokio` package manifest is at `tokio/Cargo.toml` and the
  package features unchanged (`default = []`; `io-util`, `net`, `rt`, `rt-multi-thread`, `sync`, `time`). The new
  crates declare `default = []` and only their target feature (`rt`, `ring`), with no dependencies.
- `scripts/vendor.py` and `scripts/extract.py` know crate names `tokio`, `tokio-util` and `tokio-rustls`; the
  extractor's forbidden-dependency guard also blocks the upstream utility crates (`bytes`, `futures-*`, `slab`,
  `hashbrown`, `rustls_pki_types`, `tower_service`).
- Crate-root re-exports emitted in generated `lib.rs` come only from upstream `pub use`; `pub(crate) use` stays an
  internal re-export for module path resolution.

## Retired decisions

- S1 (2026-12-29): the shim targets a fixed set of features — retired because the two crates have all of upstream's (S15).
- S7 (2026-12-29): `tokio-rustls` and `tokio-util` are generated as wrappers over `&'static dyn` traits — retired because they are upstream's working code now (S15, S16).
- S8 (2026-12-29): methods that the extractor skips are written by hand — retired with S7.
- S2 (2026-12-29): the package is named `tokio` at `1.55.1+shim.0` — retired because the user decided to remove the generated `tokio/`; replaced by S13.
- S4 (2026-12-29): `scripts/extract.py generate` produces the single `tokio` crate source under root `src/` — retired because one generated tree is not enough for three patched packages; replaced by S5, which generates one member crate per upstream crate in the workspace.
- S3 (2026-12-29): extraction emits one `<Name>Impl` trait per struct and leaves generic items `@overrideable` — retired because the user decided generic items are shimmed too and every method of `tokio-rustls/src/client.rs` must be extracted with matching signatures; replaced by S7, which shims generic structs/methods and trait impls in advanced mode.
- S5 (2026-12-29): `scripts/extract.py generate` produces each member crate from public braced non-generic structs and leaves generic items overrideable — retired because S7 adds generic/tuple structs, generic methods, trait impls and placeholder types for `tokio-rustls` while keeping legacy extraction for `tokio` and `tokio-util`.
