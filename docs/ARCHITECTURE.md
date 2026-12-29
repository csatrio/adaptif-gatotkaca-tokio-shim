# Architecture

Status: upstream `tokio` 1.55.1, `tokio-util` 0.7.20 and `tokio-rustls` 0.26.6 are vendored locally (git-ignored
`vendor/`, recreated by `just vendor-sync`) and the extractor
generated the two shim crates under `tokio-util/` and `tokio-rustls/` (8 and 3 files respectively for
the target features on Linux); these compile, but runtime behavior and the methods/items the extractor cannot
shim yet are not implemented. `core/`, written by hand, works.

Scope: the Cargo workspace at the repository root with crate `adaptif-gatotkaca-tokio-shim` (`core/`), crate
`tokio-util` (`tokio-util/Cargo.toml`, `tokio-util/src/`), crate `tokio-rustls` (`tokio-rustls/Cargo.toml`,
`tokio-rustls/src/`), and the vendored upstream snapshots under `vendor/tokio/`, `vendor/tokio-util/` and
`vendor/tokio-rustls/`. The repository has one language, so this document covers all code in the repository.

What this document holds: how the crates are built as they are now, and nothing of how they got there (that is
`CHANGELOG.md`). Update it in the same change as the code it describes. Design decisions go in `QA.md`; crashes, hangs
and surprises go in `GOTCHAS.md`.

## Purpose

The workspace shims `tokio`, `tokio-rustls` and `tokio-util` for the target dependency feature set in `QA.md` (S1).
`core/` is tokio's API for the package `tokio` that a runtime brings. The other two are drop-in path replacements for their registry crates
through `[patch.crates-io]`, without behavior yet.

## Structure

- `core/`: package `adaptif-gatotkaca-tokio-shim` `0.1.0`, the one with behavior. Its API is tokio 1.55.1's, as far as `gatotkaca-web` and `reqwest` need it.
  - `backend.rs`: what a runtime implements. `HandleImpl` is the root, a handle that is `Clone + Send + Sync`; `RuntimeImpl`, `TimeImpl`, `NetImpl` and `FsImpl` hang on it, and
    the objects are associated types (`TcpStreamImpl`, `UdpSocketImpl`, `JoinHandleImpl`, ...).
  - `bind.rs`: `tokio!` writes the modules `fs`, `io`, `net`, `runtime`, `sync`, `task` and `time` in the crate that calls it: aliases such as
    `type TcpStream = net::TcpStream<Backend>`, and functions that name the backend.
  - `macros/`: `select!`, `join!` and `try_join!`, tokio's files, with what they expand to in `support.rs` and `future/maybe_done.rs`. `task_local!` is in
    `task/task_local.rs`. `#[main]`, `#[test]` and two helpers of `select!` are those of the crate `tokio-macros`. `tokio!` exports them all.
  - `task/coop.rs`: the budget, four functions that `coop!` defines and the linker finds.
  - `io/`, `time/error.rs` and `time/instant.rs`: tokio's files. `time/interval.rs` and `time/timeout.rs`: tokio's, made generic.
  - `sync/`: written here, on std's locks. `net/`, `runtime/`, `task/`, `fs.rs`, `time/sleep.rs`: written here, over the traits.
- `Cargo.toml`: virtual workspace manifest (`members = ["core", "tokio-util", "tokio-rustls"]`) with shared
  `[workspace.package]` metadata and `[workspace.lints]`; no dependencies.
- `tokio-util/`: package `tokio-util` `0.7.20+shim.0`, features `rt` (`default = []`), generated source under
  `tokio-util/src/` (public `sync` and `task` modules) from `vendor/tokio-util/src/`; `tokio-util/src/GENERATED.toml`
  hashes the output; `tokio-util/tests/generated_smoke.rs` checks the exported public paths.
- `tokio-rustls/`: package `tokio-rustls` `0.26.6+shim.0` (library name `tokio_rustls`), feature `ring`
  (`default = []`), generated source under `tokio-rustls/src/` (`client` and `server` modules plus crate-root
  re-exports of `TlsConnector` and `TlsAcceptor`) from `vendor/tokio-rustls/src/`;
  `tokio-rustls/src/GENERATED.toml` hashes the output; `tokio-rustls/tests/generated_smoke.rs` checks the exported
  public paths.
- Generated files contain `<Name>Impl` traits, `<Name>` wrappers holding `&'static dyn <Name>Impl`, `construct`
  constructors and `#[inline]` delegating methods; they preserve `pub use` re-exports that target generated structs
  (`pub(crate) use` re-exports stay available for internal module path resolution but are not emitted at a generated
  crate root). `tokio-rustls` uses the extractor's advanced mode (`docs/QA.md`, S7): generic and tuple structs,
  generic methods, trait impls and top-level functions are shimmed with erased dispatch (`ErasedValue`, callback
  adapters, `dyn Any`/`PhantomData`) and local placeholder types/traits replace unresolved upstream signature types;
  `tokio-rustls/src/client.rs`-style files keep wrapper/trait-impl/function signatures matching upstream. `tokio-util`
  uses legacy mode: files with generic items carry `// @overrideable` and are listed in `README.md`,
  "Overrideable files".
- `vendor/<crate>/`: verbatim snapshots of upstream `tokio` 1.55.1, `tokio-util` 0.7.20 and `tokio-rustls` 0.26.6
  (`src/`, `Cargo.toml.orig`, `LICENSE`) and each crate's `MANIFEST.toml` with every file's status and sha256. The
  `vendor/` tree is git-ignored and untracked; the extractor reports a missing source directory rather than
  generating from an empty tree.
- `scripts/vendor.py`: syncs a pinned upstream crate (or all of them) into `vendor/<crate>/`, creating `vendor/` when
  missing, writes and checks the manifest.
- `scripts/extract.py`: parses vendored files, extracts supported inherent instance methods into `<Name>Impl: Send +
  Sync` traits with `&self` receivers, emits `<Name>` wrappers, and generates both crate source trees into their
  member `src/` directories, filtering each to its target features and Linux. Advanced mode (tokio-rustls) also handles
  generic/tuple structs, generic methods, trait impls, top-level functions and placeholder external types/traits;
  legacy mode (tokio-util) keeps non-generic extraction and `@overrideable` markers.
- `scripts/extraction_example.rs`: the hand-written example of method extraction that the generator follows. No crate has it.
- `scripts/format_hook.sh`: formats one non-vendored `.rs` file with `rustfmt.toml`.
- `Justfile`: build, format, lint, test, vendor and gate recipes for the workspace.

## Interfaces

The interface of `core/` is `backend` and the macro `tokio!` (see "Structure"). In the generated crates the extracted public structs are
modules under each crate's upstream paths (`tokio_util::sync::CancellationToken`,
`tokio_util::task::TaskTracker`, `tokio_rustls::TlsConnector`, `tokio_rustls::TlsAcceptor`, ...), with the extracted
`pub use` re-exports. Each struct's instance methods live in `<Name>Impl`; the implementor supplies a
`&'static dyn <Name>Impl` through `<Name>::construct`. The generator skips methods whose signatures need types or
upstream dependencies it does not generate and lists them in its report (`just extract-report <paths>`,
`python3 -I scripts/extract.py generate --report`).

## Data and state

Each generated wrapper holds only `implementation: &'static dyn <Name>Impl`; all other state belongs to the
implementor's type. Generated traits and wrappers are `Send + Sync`; trait methods take `&self` while wrapper methods
keep upstream receivers.

## Dependencies

`core/` depends on `bytes`, `pin-project-lite` (`QA.md`, S10) and `tokio-macros` (S14), each by feature; the generated crates on nothing. The dependency feature set the shim must serve is
recorded in `QA.md` (S1); `core/` declares `fs`, `io-util`, `macros`, `net`, `rt`, `rt-multi-thread`, `sync`, `time`; `tokio-util`
declares `rt` and `tokio-rustls` `ring` (both empty, `default = []`).

## Build and run

The commands that build and test the workspace, through `just`:

- `just build`
- `just check`
- `just test`
- `just vendor-sync`
- `just vendor-self-test`
- `just check-extract`
- `just generate`
- `just check-generated`
- `just extract-report vendor/tokio-util/src vendor/tokio-rustls/src`
- `just verify`
